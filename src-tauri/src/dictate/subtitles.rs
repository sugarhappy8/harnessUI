//! Transcript formatting for *Transcribe a recording* (0.7.0 C12): plain text (`.txt`),
//! SubRip subtitles (`.srt`), and WebVTT subtitles (`.vtt`).
//!
//! Subtitle cues wrap at 42 characters per line with at most 2 lines per cue, splitting longer
//! segments evenly across their time range so every cue stays readable on screen.

use serde::{Deserialize, Serialize};

/// One transcribed segment with start/end times in seconds from the start of the recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimedText {
    pub start_s: f64,
    pub end_s: f64,
    pub text: String,
}

/// Output format for `dictate_save_transcript`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranscriptFormat {
    Txt,
    Srt,
    Vtt,
}

impl TranscriptFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Srt => "srt",
            Self::Vtt => "vtt",
        }
    }
}

const MAX_LINE_CHARS: usize = 42;
const MAX_LINES_PER_CUE: usize = 2;

/// Joins all timed segments into plain text paragraphs.
pub fn to_txt(segments: &[TimedText]) -> String {
    segments
        .iter()
        .map(|s| s.text.trim())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Formats timed segments as SubRip (`.srt`) with 42-char wrapping, max 2 lines per cue.
pub fn to_srt(segments: &[TimedText]) -> String {
    let cues = expand_cues(segments);
    let mut out = String::new();
    for (idx, (start, end, lines)) in cues.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            idx + 1,
            fmt_ts(*start, ','),
            fmt_ts(*end, ','),
            lines.join("\n")
        ));
    }
    out
}

/// Formats timed segments as WebVTT (`.vtt`) with 42-char wrapping, max 2 lines per cue.
pub fn to_vtt(segments: &[TimedText]) -> String {
    let cues = expand_cues(segments);
    let mut out = String::from("WEBVTT\n\n");
    for (idx, (start, end, lines)) in cues.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{} --> {}\n{}\n",
            fmt_ts(*start, '.'),
            fmt_ts(*end, '.'),
            lines.join("\n")
        ));
    }
    out
}

/// Formats `segments` in the requested [`TranscriptFormat`].
pub fn format_transcript(segments: &[TimedText], format: TranscriptFormat) -> String {
    match format {
        TranscriptFormat::Txt => to_txt(segments),
        TranscriptFormat::Srt => to_srt(segments),
        TranscriptFormat::Vtt => to_vtt(segments),
    }
}

fn expand_cues(segments: &[TimedText]) -> Vec<(f64, f64, Vec<String>)> {
    let mut out = Vec::new();
    for seg in segments {
        let cleaned = seg.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if cleaned.is_empty() {
            continue;
        }
        let lines = wrap_lines(&cleaned, MAX_LINE_CHARS);
        let groups: Vec<&[String]> = lines.chunks(MAX_LINES_PER_CUE).collect();
        let count = groups.len().max(1);
        let start = seg.start_s.max(0.0);
        let end = seg.end_s.max(start);
        let span = end - start;
        for (i, group) in groups.into_iter().enumerate() {
            let cue_start = start + span * (i as f64 / count as f64);
            let cue_end = start + span * ((i + 1) as f64 / count as f64);
            out.push((cue_start, cue_end, group.to_vec()));
        }
    }
    out
}

/// Where a line of a text written without spaces is best broken: after one of these.
const BREAK_AFTER: &[&str] = &[
    "。", "、", "，", "！", "？", "；", "：", "…", "｡", "､", "」", "』", "）", ",", ";", "/", "-",
];

/// The parts of `word`, each of at most `max_chars` characters: Chinese, Japanese and Thai put no
/// spaces between words, so a whole passage is one. A part ends after the last mark that is in
/// its second half, else where it is full, never inside what is read as one character.
fn cut_word(word: &str, max_chars: usize) -> Vec<&str> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut parts = Vec::new();
    let mut rest = word;
    while rest.chars().count() > max_chars {
        let mut len = 0usize;
        let (mut full, mut after_mark) = (0usize, None);
        let mut graphemes = rest.grapheme_indices(true).peekable();
        while let Some((at, grapheme)) = graphemes.next() {
            len += grapheme.chars().count();
            if len > max_chars && full > 0 {
                break;
            }
            full = at + grapheme.len();
            // Marks in a row stay together ("。」").
            if BREAK_AFTER.contains(&grapheme)
                && len * 2 > max_chars
                && graphemes
                    .peek()
                    .is_none_or(|(_, next)| !BREAK_AFTER.contains(next))
            {
                after_mark = Some(full);
            }
        }
        let (part, left) = rest.split_at(after_mark.unwrap_or(full));
        parts.push(part);
        rest = left;
    }
    if !rest.is_empty() {
        parts.push(rest);
    }
    parts
}

fn wrap_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    // Each part of a long word but its first starts a line: no space belongs between them.
    let words = text.split_whitespace().flat_map(|word| {
        let parts = cut_word(word, max_chars).into_iter().enumerate();
        parts.map(|(index, part)| (index > 0, part))
    });
    for (goes_on, word) in words {
        let wlen = word.chars().count();
        if cur_len > 0 && (goes_on || cur_len + 1 + wlen > max_chars) {
            lines.push(std::mem::take(&mut cur));
            cur_len = 0;
        }
        if cur_len > 0 {
            cur.push(' ');
            cur_len += 1;
        }
        cur.push_str(word);
        cur_len += wlen;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

fn fmt_ts(seconds: f64, sep: char) -> String {
    let total_ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02}{sep}{ms:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_txt_srt_and_vtt_with_wrapping_and_even_time_splits() {
        let segs = vec![
            TimedText {
                start_s: 0.0,
                end_s: 6.0,
                text: "One two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen".into(),
            },
            TimedText {
                start_s: 6.0,
                end_s: 9.5,
                text: "Short closing line.".into(),
            },
        ];
        let txt = to_txt(&segs);
        assert!(txt.contains("\n\nShort closing line."));

        let srt = to_srt(&segs);
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:03,000\n"));
        assert!(srt.contains("2\n00:00:03,000 --> 00:00:06,000\n"));
        assert!(srt.contains("3\n00:00:06,000 --> 00:00:09,500\nShort closing line.\n"));
        for line in srt.lines() {
            if !line.contains("-->") && !line.chars().all(|c| c.is_ascii_digit()) {
                assert!(
                    line.chars().count() <= MAX_LINE_CHARS,
                    "line too long: {line}"
                );
            }
        }

        let vtt = to_vtt(&segs);
        assert!(vtt.starts_with("WEBVTT\n\n00:00:00.000 --> 00:00:03.000\n"));
        assert!(vtt.contains("00:00:06.000 --> 00:00:09.500\nShort closing line.\n"));
    }

    /// Chinese, Japanese and Thai have no spaces to wrap at.
    #[test]
    fn a_text_without_spaces_is_wrapped_and_its_time_shared_out() {
        let sentence = "今日はとても天気がいいので、公園まで散歩に行って本を読みました。";
        for text in [
            sentence.repeat(5),
            "字".repeat(170),
            "ที่นี่มีน้ำ".repeat(16),
            format!("Qwen3 {}", "字".repeat(100)),
        ] {
            let cues = expand_cues(&[TimedText {
                start_s: 0.0,
                end_s: 30.0,
                text: text.clone(),
            }]);
            assert!(cues.len() > 1, "{cues:?}");
            assert_eq!(cues.last().unwrap().1, 30.0);
            let lines: Vec<&String> = cues.iter().flat_map(|(_, _, lines)| lines).collect();
            assert!(lines.iter().all(|l| l.chars().count() <= MAX_LINE_CHARS));
            assert!(cues.iter().all(|(_, _, l)| l.len() <= MAX_LINES_PER_CUE));
            // Nothing is lost, and nothing put in the middle of it.
            let said: String = lines.into_iter().map(String::as_str).collect();
            assert_eq!(said.replace(' ', ""), text.replace(' ', ""));
        }
        // A line ends with its sentence when it can.
        assert_eq!(
            wrap_lines(&sentence.repeat(3), MAX_LINE_CHARS),
            [sentence; 3]
        );
    }

    #[test]
    fn a_short_last_part_of_a_long_word_takes_the_next_word_beside_it() {
        assert_eq!(wrap_lines("abcdefghijkl mn", 10), ["abcdefghij", "kl mn"]);
    }
}
