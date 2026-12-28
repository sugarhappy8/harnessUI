//! Hybrid library search with 10-minute vector caching, safe FTS5 querying, RRF merging,
//! word-only fallback, and optional reranking (0.6.5 C1.5e, C1.10).
//!
//! Privacy: errors from `library_fts_hits` are logged by kind only — never their SQLite error
//! text, which can quote the query.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use store::LibraryChunkDetail;

use super::index::{Embedder, Generations, Reranker, VectorSet, format_query_for_embed, rrf_merge};

/// How long loaded vectors stay cached in memory after last search on that library.
pub const VECTOR_CACHE_TTL: Duration = Duration::from_secs(10 * 60);
/// Minimum interval between vector reloads while indexing is actively bumping generations.
pub const VECTOR_RELOAD_COOLDOWN: Duration = Duration::from_secs(30);
/// Candidates pulled from each half (vector & FTS5) before RRF merge.
const HALF_CANDIDATES: usize = 50;
/// Candidates handed to the optional reranker before taking the top `max`.
const RERANK_CANDIDATES: usize = 30;
/// Maximum passages kept from any single document in one search result.
const MAX_PER_FILE: usize = 2;

/// One hit returned by [`LibrarySearch::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub chunk_id: i64,
    pub doc_id: i64,
    pub ordinal: u32,
    pub page: Option<u32>,
    pub text: String,
    pub file_name: String,
    pub folder_name: String,
}

/// Result of [`LibrarySearch::search`].
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    /// True when meaning (vector) search could not run and FTS5 words answered alone.
    pub words_only: bool,
}

struct CachedVectors {
    generation: u64,
    loaded_at: Instant,
    last_used: Instant,
    model_id: Option<String>,
    vectors: VectorSet,
}

/// Hybrid vector + FTS5 library searcher with per-library vector cache.
pub struct LibrarySearch {
    store: store::Store,
    embedder: Arc<dyn Embedder>,
    reranker: Option<Arc<dyn Reranker>>,
    generations: Arc<Generations>,
    cache: Mutex<HashMap<i64, CachedVectors>>,
}

impl LibrarySearch {
    pub fn new(
        store: store::Store,
        embedder: Arc<dyn Embedder>,
        reranker: Option<Arc<dyn Reranker>>,
        generations: Arc<Generations>,
    ) -> Self {
        Self {
            store,
            embedder,
            reranker,
            generations,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Drops cached vectors for one library immediately (e.g. when deleted).
    pub fn evict(&self, library_id: i64) {
        if let Ok(mut map) = self.cache.lock() {
            map.remove(&library_id);
        }
    }

    /// Drops all cached vectors (e.g. after `delete_library_index`).
    pub fn evict_all(&self) {
        if let Ok(mut map) = self.cache.lock() {
            map.clear();
        }
    }

    /// Searches `library_id` for `query`, returning at most `max_results` (1..=10) hits.
    /// Never waits for `BusyCounter` (the active chat turn itself holds `BusyCounter`).
    pub async fn search(&self, library_id: i64, query: &str, max_results: usize) -> SearchResult {
        let limit = max_results.clamp(1, 10);
        let clean_query = one_line(query, 500);
        if clean_query.is_empty() {
            return SearchResult {
                hits: Vec::new(),
                words_only: false,
            };
        }

        // 1. Word half (FTS5). The store cuts the text into words and quotes each (at most 32),
        // so no operator syntax in `query` can execute (T11).
        let fts_ranked: Vec<i64> = match self
            .store
            .library_fts_hits(library_id, clean_query.clone(), HALF_CANDIDATES as u32)
            .await
        {
            Ok(hits) => hits.into_iter().map(|h| h.chunk_id).collect(),
            Err(_) => {
                // Privacy: log error kind only, never SQLite text which can quote the search text.
                tracing::warn!(library_id, "library full-text search failed");
                Vec::new()
            }
        };

        // 2. Meaning half (vectors), refusing vectors built by a different model.
        let (vec_ranked, words_only) = self.vector_search(library_id, &clean_query).await;

        if vec_ranked.is_empty() && fts_ranked.is_empty() {
            return SearchResult {
                hits: Vec::new(),
                words_only,
            };
        }

        // Fetch chunk details for candidate set so we know `doc_id` for <=2/file capping.
        let mut details: HashMap<i64, LibraryChunkDetail> = HashMap::new();
        for &cid in vec_ranked.iter().chain(&fts_ranked) {
            if details.contains_key(&cid) {
                continue;
            }
            if let Ok(Some(d)) = self.store.get_library_chunk(cid).await
                && d.library_id == library_id
            {
                details.insert(cid, d);
            }
        }
        let doc_of_chunk: HashMap<i64, i64> =
            details.iter().map(|(&cid, d)| (cid, d.doc_id)).collect();

        // Filter ranked lists to existing chunks in this library.
        let vec_valid: Vec<i64> = vec_ranked
            .into_iter()
            .filter(|id| details.contains_key(id))
            .collect();
        let fts_valid: Vec<i64> = fts_ranked
            .into_iter()
            .filter(|id| details.contains_key(id))
            .collect();

        let rerank_enabled = match &self.reranker {
            Some(r) => r.is_available().await,
            None => false,
        };
        let merge_limit = if rerank_enabled {
            RERANK_CANDIDATES.max(limit)
        } else {
            limit
        };
        let mut merged = rrf_merge(
            &vec_valid,
            &fts_valid,
            &doc_of_chunk,
            MAX_PER_FILE,
            merge_limit,
        );

        // 3. Optional reranking (C1.10): falls back to merged RRF order on any error.
        if rerank_enabled
            && merged.len() > 1
            && let Some(reranker) = &self.reranker
        {
            let docs: Vec<String> = merged
                .iter()
                .filter_map(|id| details.get(id).map(|d| d.text.clone()))
                .collect();
            if docs.len() == merged.len()
                && let Ok(ranked) = reranker.rerank(&clean_query, &docs).await
                && !ranked.is_empty()
            {
                let mut reordered = Vec::with_capacity(limit);
                let mut seen = std::collections::HashSet::new();
                for (idx, _score) in ranked {
                    if let Some(&cid) = merged.get(idx)
                        && seen.insert(cid)
                    {
                        reordered.push(cid);
                        if reordered.len() >= limit {
                            break;
                        }
                    }
                }
                if !reordered.is_empty() {
                    merged = reordered;
                }
            }
        }
        merged.truncate(limit);

        let hits = merged
            .into_iter()
            .filter_map(|id| details.remove(&id))
            .map(chunk_to_hit)
            .collect();

        SearchResult { hits, words_only }
    }

    async fn vector_search(&self, library_id: i64, clean_query: &str) -> (Vec<i64>, bool) {
        let Some(model) = self.embedder.model_info().await else {
            return (Vec::new(), true);
        };
        let Ok(Some(lib)) = self.store.get_library(library_id).await else {
            return (Vec::new(), true);
        };
        // Refuse vectors made by a different model (T20).
        if lib.model_id.as_deref() != Some(model.id.as_str()) {
            return (Vec::new(), true);
        }

        let formatted = vec![format_query_for_embed(&model.query_prefix, clean_query)];
        let Ok(mut vecs) = self.embedder.embed(&formatted).await else {
            return (Vec::new(), true);
        };
        let Some(query_vec) = vecs.pop() else {
            return (Vec::new(), true);
        };
        if query_vec.is_empty() {
            return (Vec::new(), true);
        }

        let vectors = self
            .load_vectors(
                library_id,
                lib.model_id.clone(),
                lib.dims.map(|d| d as usize),
            )
            .await;
        if vectors.is_empty() || vectors.dims != query_vec.len() {
            return (Vec::new(), true);
        }
        let top = vectors.top_k(&query_vec, HALF_CANDIDATES);
        (top.into_iter().map(|(id, _)| id).collect(), false)
    }

    async fn load_vectors(
        &self,
        library_id: i64,
        model_id: Option<String>,
        expected_dims: Option<usize>,
    ) -> VectorSet {
        let generation = self.generations.current(library_id);
        let now = Instant::now();

        // Evict stale entries (>10 min unused) and check cache hit.
        if let Ok(mut map) = self.cache.lock() {
            map.retain(|_, entry| now.duration_since(entry.last_used) < VECTOR_CACHE_TTL);
            if let Some(entry) = map.get_mut(&library_id) {
                let model_matches = entry.model_id == model_id;
                let fresh = entry.generation == generation
                    || now.duration_since(entry.loaded_at) < VECTOR_RELOAD_COOLDOWN;
                if model_matches && fresh {
                    entry.last_used = now;
                    return entry.vectors.clone();
                }
            }
        }

        let rows = self
            .store
            .library_chunk_vectors(library_id)
            .await
            .unwrap_or_default();
        let set = VectorSet::from_blobs(rows, expected_dims);
        if let Ok(mut map) = self.cache.lock() {
            map.insert(
                library_id,
                CachedVectors {
                    generation,
                    loaded_at: now,
                    last_used: now,
                    model_id,
                    vectors: set.clone(),
                },
            );
        }
        set
    }
}

fn chunk_to_hit(d: LibraryChunkDetail) -> SearchHit {
    let file_name = Path::new(&d.rel_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| d.rel_path.clone());
    let folder_name = Path::new(&d.folder_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| d.folder_path.clone());
    SearchHit {
        chunk_id: d.id,
        doc_id: d.doc_id,
        ordinal: d.ordinal,
        page: d.page,
        text: d.text,
        file_name,
        folder_name,
    }
}

/// Normalises a query to one line, capped at `max_chars`.
pub fn one_line(s: &str, max_chars: usize) -> String {
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::super::index::{EmbedCallError, EmbedModelInfo, quantize_i8};
    use super::*;
    use async_trait::async_trait;
    use store::{DEFAULT_LIBRARY_ID, LibraryDocKind, NewLibraryChunk};

    struct FixedEmbedder {
        id: String,
        vec: Vec<f32>,
    }

    #[async_trait]
    impl Embedder for FixedEmbedder {
        async fn model_info(&self) -> Option<EmbedModelInfo> {
            Some(EmbedModelInfo {
                id: self.id.clone(),
                dims: self.vec.len() as u32,
                query_prefix: String::new(),
                passage_prefix: String::new(),
                max_tokens: 512,
            })
        }
        async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedCallError> {
            Ok(vec![self.vec.clone(); texts.len()])
        }
    }

    /// Finds by words only: the embedder has no model.
    struct NoModel;

    #[async_trait]
    impl Embedder for NoModel {
        async fn model_info(&self) -> Option<EmbedModelInfo> {
            None
        }
        async fn embed(&self, _texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedCallError> {
            Err(EmbedCallError::NoModel)
        }
    }

    #[tokio::test]
    async fn fts_query_with_quotes_and_operators_is_safe() {
        let store = store::Store::open_in_memory().unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/work/docs".into())
            .await
            .unwrap();
        let texts = [
            ("lease.txt", "The notice period is thirty days."),
            ("menu.txt", "Tea or coffee, and not much near it."),
        ];
        for (name, text) in texts {
            let (doc_id, _) = store
                .upsert_library_doc(f.id, name.into(), LibraryDocKind::Txt, 1, 1, false)
                .await
                .unwrap();
            let chunk = NewLibraryChunk {
                ordinal: 0,
                page: None,
                text: text.into(),
                vector: quantize_i8(&[1.0_f32; 32]),
            };
            store
                .replace_library_chunks(doc_id, vec![chunk], 1, 1)
                .await
                .unwrap();
        }
        let search =
            LibrarySearch::new(store, Arc::new(NoModel), None, Arc::new(Generations::new()));
        let found = async |query: &str| -> Vec<String> {
            let res = search.search(DEFAULT_LIBRARY_ID, query, 6).await;
            res.hits.into_iter().map(|h| h.file_name).collect()
        };

        // Only the words of the question are looked for, not the operator that joins them.
        assert_eq!(found("notice period").await, ["lease.txt"]);
        assert!(found("quarterly dividends").await.is_empty());
        // An operator in the question is a word like any other.
        assert_eq!(found("dividends OR (foo* bar:baz)").await, ["menu.txt"]);
        assert_eq!(
            found("contract \"notice\" (foo* bar:baz) ^x/3 +term -\"").await,
            ["lease.txt"]
        );
        // The first 32 words count.
        let after = |n: usize| format!("{} notice", vec!["zzz"; n].join(" "));
        assert_eq!(found(&after(31)).await, ["lease.txt"]);
        assert!(found(&after(32)).await.is_empty());
    }

    #[tokio::test]
    async fn vectors_of_another_model_are_not_used() {
        let store = store::Store::open_in_memory().unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/work/docs".into())
            .await
            .unwrap();
        let (doc_id, _) = store
            .upsert_library_doc(
                f.id,
                "contract.pdf".into(),
                LibraryDocKind::Pdf,
                100,
                1,
                false,
            )
            .await
            .unwrap();
        store
            .set_library_model(DEFAULT_LIBRARY_ID, Some("model-A".into()), Some(32))
            .await
            .unwrap();
        let mut v = vec![0.0_f32; 32];
        v[0] = 1.0;
        store
            .replace_library_chunks(
                doc_id,
                vec![NewLibraryChunk {
                    ordinal: 0,
                    page: Some(2),
                    text: "The notice period is thirty days.".into(),
                    vector: quantize_i8(&v),
                }],
                100,
                1,
            )
            .await
            .unwrap();

        // Active embedder is model-B -> refuses model-A vectors and falls back to FTS5 words only.
        let search = LibrarySearch::new(
            store,
            Arc::new(FixedEmbedder {
                id: "model-B".into(),
                vec: v,
            }),
            None,
            Arc::new(Generations::new()),
        );
        let res = search.search(DEFAULT_LIBRARY_ID, "notice period", 6).await;
        assert!(res.words_only);
        assert_eq!(res.hits.len(), 1);
        assert_eq!(res.hits[0].file_name, "contract.pdf");
        assert_eq!(res.hits[0].page, Some(2));
    }

    #[tokio::test]
    async fn a_search_during_a_reply_does_not_wait_for_the_busy_counter() {
        let store = store::Store::open_in_memory().unwrap();
        let busy = Arc::new(crate::state::BusyCounter::default());
        let _guard = busy.hold(crate::state::BusyKind::ChatTurn);
        assert!(busy.is_busy());

        let mut v = vec![0.0_f32; 32];
        v[0] = 1.0;
        let search = LibrarySearch::new(
            store,
            Arc::new(FixedEmbedder {
                id: "m1".into(),
                vec: v,
            }),
            None,
            Arc::new(Generations::new()),
        );
        // Must complete immediately even while BusyCounter is held.
        let res = tokio::time::timeout(
            Duration::from_secs(2),
            search.search(DEFAULT_LIBRARY_ID, "hello", 6),
        )
        .await
        .expect("must not block on BusyCounter");
        assert!(res.hits.is_empty());
    }

    #[test]
    #[ignore = "owner speed benchmark: 100k passages vector scan under 1 second"]
    fn a_search_of_100k_passages_takes_under_a_second() {
        let dims = 384usize;
        let mut q = vec![0.0_f32; dims];
        q[0] = 1.0;
        let mut rows = Vec::with_capacity(100_000);
        let blob = quantize_i8(&q);
        for i in 0..100_000_i64 {
            rows.push((i + 1, blob.clone()));
        }
        let set = VectorSet::from_blobs(rows, Some(dims));
        let start = Instant::now();
        let top = set.top_k(&q, 50);
        let elapsed = start.elapsed();
        assert_eq!(top.len(), 50);
        assert!(
            elapsed < Duration::from_secs(1),
            "100k scan took {elapsed:?}"
        );
    }
}
