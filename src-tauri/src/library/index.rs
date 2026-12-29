//! Passage chunking, 8-bit vector quantization, cosine top-k search, reciprocal-rank
//! merging, per-library generation counters, and the `Embedder` / `Reranker` traits
//! (0.6.5 C1.5c).
//!
//! Privacy: zero logging of passage text or queries.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;

/// Target passage length in characters.
pub const TARGET_CHARS: usize = 1_200;
/// Earliest character boundary where paragraph/sentence splitting is preferred.
pub const MIN_CUT_CHARS: usize = 800;
/// Hard ceiling for one passage in characters.
pub const MAX_CUT_CHARS: usize = 1_600;
/// Overlap carried into the next passage (except across Markdown headings).
pub const CARRY_CHARS: usize = 200;
/// RRF smoothing constant (k = 60).
pub const RRF_K: f64 = 60.0;

/// One passage extracted from a document before embedding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub ordinal: u32,
    pub page: Option<u32>,
    pub text: String,
}

/// Active embedding model metadata exposed to the queue and search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedModelInfo {
    pub id: String,
    pub dims: u32,
    pub query_prefix: String,
    pub passage_prefix: String,
    pub max_tokens: u32,
}

/// Error returned by [`Embedder::embed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbedCallError {
    NoModel,
    InputTooLong,
    /// The engine was stopped (an update, a restore, a removed model or the app's quit). It
    /// says nothing about the texts.
    Stopped,
    /// The engine could not start (its runtime is missing, or there is not enough memory). It
    /// says nothing about the texts either.
    CannotStart(String),
    Failed(String),
}

/// Abstraction over the local embedding engine so queue and search can be unit-tested with fakes.
#[async_trait]
pub trait Embedder: Send + Sync {
    async fn model_info(&self) -> Option<EmbedModelInfo>;
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedCallError>;
}

/// Abstraction over the optional local reranker engine.
#[async_trait]
pub trait Reranker: Send + Sync {
    async fn is_available(&self) -> bool;
    async fn rerank(&self, query: &str, documents: &[String]) -> Result<Vec<(usize, f32)>, String>;
}

/// Per-library monotonic change counter so search reloads vectors only when passages changed.
#[derive(Default)]
pub struct Generations {
    by_library: Mutex<HashMap<i64, u64>>,
    global: AtomicU64,
}

impl Generations {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bumps the counter for `library_id`.
    pub fn bump(&self, library_id: i64) -> u64 {
        let next = self.global.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut map) = self.by_library.lock() {
            map.insert(library_id, next);
        }
        next
    }

    /// Bumps every library (e.g. after `delete_library_index`).
    pub fn bump_all(&self) -> u64 {
        let next = self.global.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut map) = self.by_library.lock() {
            for val in map.values_mut() {
                *val = next;
            }
        }
        next
    }

    /// Current generation for `library_id` (0 if never bumped).
    pub fn current(&self, library_id: i64) -> u64 {
        let specific = self
            .by_library
            .lock()
            .ok()
            .and_then(|map| map.get(&library_id).copied())
            .unwrap_or(0);
        // If `bump_all` ran before this library was inserted into the map, `global` is higher.
        specific.max(self.global.load(Ordering::Acquire))
    }
}

/// Formats a passage with the model's passage prefix and the file's base name.
pub fn format_passage_for_embed(passage_prefix: &str, file_name: &str, passage: &str) -> String {
    format!("{passage_prefix}{file_name}\n\n{passage}")
}

/// Formats a query with the model's query prefix.
pub fn format_query_for_embed(query_prefix: &str, query: &str) -> String {
    format!("{query_prefix}{query}")
}

/// Splits document text into passages (~1,200 chars, cutting at paragraph break in 800..=1,600,
/// else sentence end in 800..=1,600, else hard cut at 1,600; 200-char carry except before a
/// Markdown heading; page numbers tracked from PDF form feeds when `paginated` is true).
pub fn chunk_document(raw_text: &str, paginated: bool, is_markdown: bool) -> Vec<Passage> {
    // Normalize CRLF -> LF while tracking optional page breaks (`\x0c`).
    let normalized = raw_text.replace("\r\n", "\n").replace('\r', "\n");
    let has_ff = paginated && normalized.contains('\x0c');

    // Build flat clean string + list of (byte_offset, page_number) markers.
    let mut text = String::with_capacity(normalized.len());
    let mut page_starts: Vec<(usize, u32)> = Vec::new();
    if has_ff {
        page_starts.push((0, 1));
        for (page, part) in (1u32..).zip(normalized.split('\x0c')) {
            // Also after a page with no text (a cover), so the next pages keep their numbers.
            if page > 1 {
                text.push_str("\n\n");
                page_starts.push((text.len(), page));
            }
            text.push_str(part);
        }
    } else {
        text.push_str(&normalized.replace('\x0c', "\n\n"));
    }

    let page_at = |byte_pos: usize| -> Option<u32> {
        if !has_ff {
            return None;
        }
        let idx = page_starts.partition_point(|&(off, _)| off <= byte_pos);
        page_starts
            .get(idx.saturating_sub(1))
            .map(|&(_, p)| p)
            .or(Some(1))
    };

    // For Markdown, split into heading-delimited sections first so every heading starts a
    // brand new passage with zero carry from the previous section.
    let sections: Vec<(usize, usize)> = if is_markdown {
        split_markdown_sections(&text)
    } else {
        vec![(0, text.len())]
    };

    let mut out = Vec::new();
    let mut ordinal = 0u32;

    for (sec_start, sec_end) in sections {
        let slice = &text[sec_start..sec_end];
        if slice.trim().is_empty() {
            continue;
        }
        let char_offsets: Vec<usize> = slice.char_indices().map(|(b, _)| b).collect();
        let total_chars = char_offsets.len();
        let mut pos_char = 0usize;

        while pos_char < total_chars {
            // Skip leading blank space on a fresh chunk so we find the real page it starts on.
            while pos_char < total_chars {
                let b = char_offsets[pos_char];
                let ch = slice[b..].chars().next().unwrap_or(' ');
                if ch.is_whitespace() {
                    pos_char += 1;
                } else {
                    break;
                }
            }
            if pos_char >= total_chars {
                break;
            }
            let remaining = total_chars - pos_char;
            let end_char = if remaining <= MAX_CUT_CHARS {
                total_chars
            } else {
                choose_cut(slice, &char_offsets, pos_char)
            };

            let b_start = char_offsets[pos_char];
            let b_end = if end_char < total_chars {
                char_offsets[end_char]
            } else {
                slice.len()
            };
            let piece = slice[b_start..b_end].trim();
            if !piece.is_empty() {
                out.push(Passage {
                    ordinal,
                    page: page_at(sec_start + b_start),
                    text: piece.to_owned(),
                });
                ordinal += 1;
            }

            if end_char >= total_chars {
                break;
            }
            let next_pos = end_char.saturating_sub(CARRY_CHARS);
            pos_char = if next_pos <= pos_char {
                end_char
            } else {
                next_pos
            };
        }
    }

    out
}

fn is_md_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ')
}

fn split_markdown_sections(text: &str) -> Vec<(usize, usize)> {
    let mut starts = vec![0usize];
    let mut offset = 0usize;
    let mut in_fence = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence && offset > 0 && is_md_heading(line) {
            starts.push(offset);
        }
        offset += line.len();
    }
    let mut ranges = Vec::with_capacity(starts.len());
    for (i, &s) in starts.iter().enumerate() {
        let e = starts.get(i + 1).copied().unwrap_or(text.len());
        ranges.push((s, e));
    }
    ranges
}

/// Picks the cut point (in char indices) for a chunk starting at `start_char` when more than
/// `MAX_CUT_CHARS` remain:
/// 1. Last paragraph break (`\n\n`) inside `[start + 800, start + 1600]` (preferring near 1,200).
/// 2. Last sentence break (`. `, `! `, `? `, or followed by `\n`) inside `[start + 800, start + 1600]`.
/// 3. Fallback: `start + 1600`.
fn choose_cut(slice: &str, char_offsets: &[usize], start_char: usize) -> usize {
    let total = char_offsets.len();
    let min_c = (start_char + MIN_CUT_CHARS).min(total);
    let max_c = (start_char + MAX_CUT_CHARS).min(total);
    let target_c = (start_char + TARGET_CHARS).min(total);

    let b_min = char_offsets[min_c];
    let b_max = if max_c < total {
        char_offsets[max_c]
    } else {
        slice.len()
    };
    let window = &slice[b_min..b_max];

    // 1. Paragraph break (`\n\n`). Prefer the last one at or before target, else the last in window.
    let mut best_para: Option<usize> = None;
    for (rel, _) in window.match_indices("\n\n") {
        let abs_b = b_min + rel + 2;
        let c_idx = char_offsets.partition_point(|&b| b < abs_b).min(max_c);
        if c_idx > start_char
            && (best_para.is_none()
                || c_idx <= target_c
                || best_para.is_some_and(|p| p < target_c && c_idx <= max_c))
        {
            best_para = Some(c_idx);
        }
    }
    if let Some(c) = best_para {
        return c;
    }

    // 2. Sentence break.
    let mut best_sent: Option<usize> = None;
    let bytes = window.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        let punct = matches!(bytes[i], b'.' | b'!' | b'?');
        let space = matches!(bytes[i + 1], b' ' | b'\n' | b'\t');
        if punct && space {
            let abs_b = b_min + i + 1;
            let c_idx = char_offsets.partition_point(|&b| b < abs_b).min(max_c);
            if c_idx > start_char {
                best_sent = Some(c_idx);
            }
        }
    }
    if let Some(c) = best_sent {
        return c;
    }

    max_c
}

/// Quantises a unit-norm `f32` embedding into signed 8-bit integers followed by a 4-byte
/// little-endian `f32` scale (`scale = max_abs / 127.0`).
pub fn quantize_i8(vec: &[f32]) -> Vec<u8> {
    let max_abs = vec.iter().map(|v| v.abs()).fold(0.0_f32, f32::max);
    let scale = if max_abs > 0.0 && max_abs.is_finite() {
        max_abs / 127.0
    } else {
        1.0
    };
    let inv = 1.0 / scale;
    let mut out = Vec::with_capacity(vec.len() + 4);
    for &v in vec {
        let q = (v * inv).round().clamp(-127.0, 127.0) as i8;
        out.push(q as u8);
    }
    out.extend_from_slice(&scale.to_le_bytes());
    out
}

/// Cosine similarity (dot product) between unit-norm `query` and a quantised 8-bit blob.
#[allow(dead_code)]
#[inline]
pub fn dot_quantized(query: &[f32], blob: &[u8]) -> Option<f32> {
    if blob.len() != query.len() + 4 {
        return None;
    }
    let scale = f32::from_le_bytes(blob[query.len()..].try_into().ok()?);
    if !scale.is_finite() {
        return None;
    }
    let mut acc = 0.0_f32;
    for (&q, &b) in query.iter().zip(&blob[..query.len()]) {
        acc += q * (b as i8 as f32);
    }
    Some(acc * scale)
}

/// In-memory packed 8-bit vector table for one library.
/// Packs all vectors contiguously so scanning 100,000 passages stays cache-friendly and finishes
/// well under a second.
#[derive(Debug, Clone)]
pub struct VectorSet {
    pub dims: usize,
    pub chunk_ids: Vec<i64>,
    pub bytes: Vec<i8>,
    pub scales: Vec<f32>,
}

impl VectorSet {
    /// Builds a packed [`VectorSet`] from `(chunk_id, quantised_blob)` rows.
    /// Rows whose width does not match `expected_dims` are skipped safely.
    pub fn from_blobs(rows: Vec<(i64, Vec<u8>)>, expected_dims: Option<usize>) -> Self {
        let dims = expected_dims.unwrap_or_else(|| {
            rows.first()
                .and_then(|(_, b)| b.len().checked_sub(4))
                .unwrap_or(0)
        });
        if dims == 0 {
            return Self {
                dims: 0,
                chunk_ids: Vec::new(),
                bytes: Vec::new(),
                scales: Vec::new(),
            };
        }
        let expected_len = dims + 4;
        let count = rows.iter().filter(|(_, b)| b.len() == expected_len).count();
        let mut chunk_ids = Vec::with_capacity(count);
        let mut bytes = Vec::with_capacity(count * dims);
        let mut scales = Vec::with_capacity(count);
        for (id, blob) in rows {
            if blob.len() != expected_len {
                continue;
            }
            let Ok(scale_bytes): Result<[u8; 4], _> = blob[dims..].try_into() else {
                continue;
            };
            let scale = f32::from_le_bytes(scale_bytes);
            if !scale.is_finite() {
                continue;
            }
            chunk_ids.push(id);
            bytes.extend(blob[..dims].iter().map(|&b| b as i8));
            scales.push(scale);
        }
        Self {
            dims,
            chunk_ids,
            bytes,
            scales,
        }
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.chunk_ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunk_ids.is_empty()
    }

    /// Returns the `k` nearest `(chunk_id, cosine_score)` sorted highest score first.
    pub fn top_k(&self, query: &[f32], k: usize) -> Vec<(i64, f32)> {
        if self.dims == 0 || query.len() != self.dims || k == 0 || self.chunk_ids.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(i64, f32)> = Vec::with_capacity(self.chunk_ids.len());
        let dims = self.dims;
        for (idx, (&chunk_id, &scale)) in self.chunk_ids.iter().zip(&self.scales).enumerate() {
            let row = &self.bytes[idx * dims..(idx + 1) * dims];
            let mut acc = 0.0_f32;
            for (&q, &v) in query.iter().zip(row) {
                acc += q * (v as f32);
            }
            let score = acc * scale;
            if score.is_finite() {
                scored.push((chunk_id, score));
            }
        }
        if scored.len() > k {
            scored
                .select_nth_unstable_by(k, |a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            scored.truncate(k);
        }
        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        scored
    }
}

/// Merges vector-ranked and FTS-ranked chunk ids using Reciprocal Rank Fusion (`k = 60`),
/// capping hits to at most `max_per_doc` passages from any one document.
pub fn rrf_merge(
    vec_ranked: &[i64],
    fts_ranked: &[i64],
    doc_of_chunk: &HashMap<i64, i64>,
    max_per_doc: usize,
    limit: usize,
) -> Vec<i64> {
    let mut scores: HashMap<i64, f64> = HashMap::new();
    for (rank, &chunk_id) in vec_ranked.iter().enumerate() {
        *scores.entry(chunk_id).or_insert(0.0) += 1.0 / (RRF_K + (rank as f64) + 1.0);
    }
    for (rank, &chunk_id) in fts_ranked.iter().enumerate() {
        *scores.entry(chunk_id).or_insert(0.0) += 1.0 / (RRF_K + (rank as f64) + 1.0);
    }
    let mut ordered: Vec<(i64, f64)> = scores.into_iter().collect();
    ordered.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut per_doc: HashMap<i64, usize> = HashMap::new();
    let mut out = Vec::with_capacity(limit);
    for (chunk_id, _) in ordered {
        if out.len() >= limit {
            break;
        }
        if let Some(&doc_id) = doc_of_chunk.get(&chunk_id) {
            let count = per_doc.entry(doc_id).or_insert(0);
            if *count >= max_per_doc {
                continue;
            }
            *count += 1;
        }
        out.push(chunk_id);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunking_splits_at_paragraphs_with_carry_and_resets_on_md_headings() {
        let para_a = "Alpha sentence. ".repeat(60); // 960 chars
        let para_b = "Beta sentence. ".repeat(60); // 960 chars
        let text = format!("{para_a}\n\n{para_b}");
        let chunks = chunk_document(&text, false, false);
        assert!(chunks.len() >= 2, "got {}", chunks.len());
        assert!(chunks[0].text.chars().count() <= MAX_CUT_CHARS);
        // Carry from chunk 0 appears at start of chunk 1.
        let tail: String = chunks[0]
            .text
            .chars()
            .rev()
            .take(40)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        assert!(
            chunks[1].text.contains(tail.trim()),
            "expected carry overlap in chunk 1"
        );

        // Markdown heading starts a new passage with no carry.
        let md = format!("# First\n{}\n# Second\nSecond body.", "word ".repeat(30));
        let md_chunks = chunk_document(&md, false, true);
        assert_eq!(md_chunks.len(), 2);
        assert!(md_chunks[0].text.starts_with("# First"));
        assert!(md_chunks[1].text.starts_with("# Second"));
        assert!(!md_chunks[1].text.contains("word "));
    }

    #[test]
    fn chunking_tracks_pdf_pages_from_form_feeds() {
        let pdf = "Page one text.\x0cPage two text.\x0cPage three text.";
        let chunks = chunk_document(pdf, true, false);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].page, Some(1));

        let long_p1 = "One ".repeat(450); // 1800 chars -> forces split
        let pdf2 = format!("{long_p1}\x0cPage two starts here.");
        let chunks2 = chunk_document(&pdf2, true, false);
        assert!(chunks2.len() >= 2);
        assert_eq!(chunks2[0].page, Some(1));
        assert!(
            chunks2
                .iter()
                .any(|c| c.page == Some(2) || c.text.contains("Page two"))
        );
    }

    #[test]
    fn blank_pages_at_the_start_count() {
        for (text, page) in [
            ("\x0cPage two text", 2),
            ("\x0c \x0cPage three text", 3),
            ("Page one text\x0c\x0c", 1),
        ] {
            let chunks = chunk_document(text, true, false);
            assert_eq!(chunks.len(), 1);
            assert_eq!(chunks[0].page, Some(page), "{text:?}");
        }
    }

    #[test]
    fn quantize_i8_preserves_cosine_ranking() {
        let mut a = vec![0.0_f32; 64];
        a[0] = 1.0;
        let mut b = vec![0.0_f32; 64];
        b[0] = 0.6;
        b[1] = 0.8;
        let mut c = vec![0.0_f32; 64];
        c[1] = 1.0;

        let set = VectorSet::from_blobs(
            vec![
                (10, quantize_i8(&c)),
                (20, quantize_i8(&b)),
                (30, quantize_i8(&a)),
            ],
            Some(64),
        );
        let top = set.top_k(&a, 3);
        assert_eq!(
            top.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![30, 20, 10]
        );
        assert!((top[0].1 - 1.0).abs() < 0.02);
        assert!((top[1].1 - 0.6).abs() < 0.02);
        assert!(top[2].1.abs() < 0.02);
    }

    #[test]
    fn rrf_merge_respects_max_two_per_doc() {
        let docs = HashMap::from([(1, 100), (2, 100), (3, 100), (4, 200)]);
        let merged = rrf_merge(&[1, 2, 3, 4], &[1, 3, 2, 4], &docs, 2, 10);
        assert_eq!(merged.len(), 3);
        let from_100 = merged.iter().filter(|id| docs[id] == 100).count();
        assert_eq!(from_100, 2);
        assert!(merged.contains(&4));
    }
}
