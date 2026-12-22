//! Long documents read aloud / Audiobooks (0.7.0 C21).
//!
//! Imports EPUB, PDF, TXT, or Markdown documents into chapters via `tools::chapters`, lets the
//! user pick chapters, titles, model, voice, and a "Say it this way" pronunciation dictionary
//! (whole-word, case-insensitive, longest-first, <= 500 rules), and synthesizes one book at a
//! time in the background into resumable part WAVs and assembled chapter WAVs under
//! `<Voice folder>/books/<book_id>/`.
//!
//! - Survives pause/resume and app restarts (`repair` pauses interrupted books on startup so
//!   completed parts are never redone).
//! - Streams chapter assembly onto disk via `voice::wav::WavWriter` so multi-hour chapters never
//!   load whole audio files into RAM.
//! - Sends `Notice::Audiobook` when a book completes while the window is in the background.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use runtime::llama::tts::TtsRequest;
use store::{
    BookState, ChapterState, PartState, PronunciationRule, Store, VoiceBookChapterRow,
    VoiceBookFull, VoiceBookPartRow, VoiceBookRow,
};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

use super::book_export::{ExportChapter, export_chapters_to_folder};
use super::clips::{Speaker, SpokenIn, voice_of};
use super::dto::{
    VoiceBook, VoiceBookChapter, VoiceBookChapterState, VoiceBookPronunciation, VoiceBookState,
    VoiceBookUpdatePatch, VoiceChoice,
};
use super::engine::RunKind;
use super::errors;
use super::prefs;
use crate::error::{AppError, AppResult};

/// The event that carries an audiobook's updated state to the main window.
pub const BOOK_EVENT: &str = "voice-book";

/// Maximum pronunciation rules allowed per document.
pub const MAX_PRONUNCIATIONS: usize = 500;
/// Maximum characters per spoken part inside a chapter.
pub const MAX_PART_CHARS: usize = 2_000;
/// Minimum free disk space required before starting a book (256 MiB safety margin).
const MIN_FREE_DISK_BYTES: u64 = 256 * 1024 * 1024;
/// Subfolder under the Voice folder holding audiobook part and chapter WAVs.
const BOOKS_FOLDER: &str = "books";

/// Sink for audiobook progress updates and completion notices.
pub trait BookSink: Send + Sync {
    fn book(&self, book: &VoiceBook);
    fn finished(&self);
}

/// App sink sending [`BOOK_EVENT`] to the main window and [`crate::attention::Notice::Audiobook`].
pub struct AppBookSink(pub AppHandle);

impl BookSink for AppBookSink {
    fn book(&self, book: &VoiceBook) {
        let _ = self.0.emit_to(crate::MAIN_WINDOW, BOOK_EVENT, book.clone());
    }

    fn finished(&self) {
        crate::attention::notify(&self.0, crate::attention::Notice::Audiobook);
    }
}

/// Dependencies of [`Books`].
pub struct BookDeps {
    pub store: Store,
    pub speaker: Arc<dyn Speaker>,
    pub sink: Arc<dyn BookSink>,
    pub default_folder: PathBuf,
    pub app_exe: PathBuf,
}

#[derive(Default)]
struct ActiveBook {
    running: Option<(String, CancellationToken)>,
}

/// Manages audiobook projects: one book synthesizes at a time, pause/resume preserves finished
/// parts, and startup repair marks any interrupted book paused.
pub struct Books {
    deps: Arc<BookDeps>,
    active: StdMutex<ActiveBook>,
}

impl Books {
    pub fn new(deps: BookDeps) -> Arc<Self> {
        Arc::new(Self {
            deps: Arc::new(deps),
            active: StdMutex::new(ActiveBook::default()),
        })
    }

    /// At startup: marks any book left `working` after a crash/quit as `paused` so the user can
    /// resume from the next unfinished part.
    pub async fn repair(&self) -> AppResult<u64> {
        let now = jiff::Timestamp::now().to_string();
        Ok(self.deps.store.pause_interrupted_voice_books(now).await?)
    }

    async fn folder(&self) -> PathBuf {
        super::clips::voice_folder(&self.deps.store, &self.deps.default_folder).await
    }

    /// Opens an EPUB, PDF, TXT, or MD document at `path` (refusing app folders), extracts
    /// chapters, and saves a draft book row.
    pub async fn open(&self, path: &Path, forbidden: &[PathBuf]) -> AppResult<VoiceBook> {
        if !path.is_absolute() {
            return Err(AppError::bad_request("Choose a document on this computer."));
        }
        let canonical = dunce::canonicalize(path)
            .map_err(|_| AppError::bad_request("That file could not be opened."))?;
        for f in forbidden {
            if let Ok(fc) = dunce::canonicalize(f)
                && canonical.starts_with(&fc)
            {
                return Err(AppError::bad_request(
                    "Files inside the app's own folders cannot be opened here.",
                ));
            }
        }
        let chapters =
            tools::chapters::read_document(&self.deps.app_exe, &canonical, Duration::from_secs(60))
                .await
                .map_err(|e| AppError::bad_request(e.to_string()))?;

        let source_name = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Document")
            .to_owned();
        let title = canonical
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Untitled document")
            .to_owned();

        let prefs = prefs::load(&self.deps.store).await;
        let (model_id, model_name, voice_label, voice_ids_json) =
            resolve_default_model_voice(&self.deps.store, &prefs).await;

        let now = jiff::Timestamp::now().to_string();
        let book_id = uuid::Uuid::new_v4().to_string();
        let book_row = VoiceBookRow {
            id: book_id.clone(),
            title,
            source_name,
            model_id,
            model_name,
            voice_label,
            voice_ids_json,
            pronunciations_json: "[]".to_owned(),
            state: BookState::Draft,
            rate: 0,
            error_json: None,
            created_at: now.clone(),
            updated_at: now,
        };
        let chapter_rows: Vec<VoiceBookChapterRow> = chapters
            .into_iter()
            .enumerate()
            .map(|(i, ch)| VoiceBookChapterRow {
                id: uuid::Uuid::new_v4().to_string(),
                book_id: book_id.clone(),
                idx: i as u32,
                title: ch.title,
                text: ch.text,
                skipped: false,
                state: ChapterState::Pending,
                file: None,
                seconds: 0.0,
            })
            .collect();
        self.deps
            .store
            .create_voice_book(book_row, chapter_rows)
            .await?;
        let full = self
            .deps
            .store
            .get_voice_book(book_id)
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        let dto = book_dto(&full);
        self.deps.sink.book(&dto);
        Ok(dto)
    }

    /// Lists all saved audiobook projects with their chapters and progress.
    pub async fn list(&self) -> AppResult<Vec<VoiceBook>> {
        let rows = self.deps.store.list_voice_books().await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            if let Some(full) = self.deps.store.get_voice_book(row.id).await? {
                out.push(book_dto(&full));
            }
        }
        Ok(out)
    }

    /// Updates a book's editable fields (title, model/voice, chapter toggles/titles, and
    /// pronunciation dictionary).
    pub async fn update(&self, id: &str, patch: VoiceBookUpdatePatch) -> AppResult<VoiceBook> {
        let full = self
            .deps
            .store
            .get_voice_book(id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        if full.book.state == BookState::Working {
            return Err(AppError::bad_request(
                "Pause reading before changing chapters or settings.",
            ));
        }
        let now = jiff::Timestamp::now().to_string();

        if let Some(rules) = patch.pronunciations {
            let cleaned = clean_pronunciations(rules)?;
            let json = serde_json::to_string(&cleaned).map_err(AppError::internal)?;
            self.deps
                .store
                .update_voice_book_pronunciations(id.to_owned(), json, now.clone())
                .await?;
        }

        if let Some(ch_patches) = patch.chapters {
            for cp in ch_patches {
                if let Some(existing) = full.chapters.iter().find(|c| c.id == cp.id) {
                    let title = cp.title.unwrap_or_else(|| existing.title.clone());
                    let text = cp.text.unwrap_or_else(|| existing.text.clone());
                    let skipped = cp.skipped.unwrap_or(existing.skipped);
                    self.deps
                        .store
                        .update_voice_book_chapter_edit(cp.id, title, text, skipped)
                        .await?;
                }
            }
        }

        if patch.title.is_some() || patch.model_id.is_some() || patch.voice.is_some() {
            let title = patch
                .title
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| full.book.title.clone());
            let (model_id, model_name, voice_label, voice_ids_json) =
                if patch.model_id.is_some() || patch.voice.is_some() {
                    let target_model_id = patch
                        .model_id
                        .or_else(|| full.book.model_id.clone())
                        .ok_or_else(errors::no_model)?;
                    let model = self
                        .deps
                        .store
                        .voice_model(&target_model_id)
                        .await?
                        .ok_or_else(errors::no_model)?;
                    let choice = patch.voice.unwrap_or(VoiceChoice::Default);
                    let spoken = voice_of(&self.deps.store, &model, &choice).await?;
                    let (vlabel, vids) = spoken_meta(&spoken, &model);
                    (Some(model.id), model.name, vlabel, vids)
                } else {
                    (
                        full.book.model_id.clone(),
                        full.book.model_name.clone(),
                        full.book.voice_label.clone(),
                        full.book.voice_ids_json.clone(),
                    )
                };
            self.deps
                .store
                .update_voice_book_config(
                    id.to_owned(),
                    title,
                    model_id,
                    model_name,
                    voice_label,
                    voice_ids_json,
                    now,
                )
                .await?;
        }

        let updated = self
            .deps
            .store
            .get_voice_book(id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        let dto = book_dto(&updated);
        self.deps.sink.book(&dto);
        Ok(dto)
    }

    /// Starts (or resumes) synthesizing book `id` in the background. Only one book runs at a time.
    pub async fn start(self: &Arc<Self>, id: &str) -> AppResult<VoiceBook> {
        let full = self
            .deps
            .store
            .get_voice_book(id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        let model_id = full.book.model_id.clone().ok_or_else(errors::no_model)?;
        let model = self
            .deps
            .store
            .voice_model(&model_id)
            .await?
            .ok_or_else(errors::no_model)?;
        if !full.chapters.iter().any(|c| !c.skipped) {
            return Err(AppError::bad_request(
                "Pick at least one chapter to read aloud.",
            ));
        }
        let folder = self.folder().await;
        if let Some(free) = reverse::diskspace::free_bytes(&folder)
            && free < MIN_FREE_DISK_BYTES
        {
            return Err(AppError::bad_request(
                "Free up some disk space before reading a long document aloud.",
            ));
        }

        let token = {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((running_id, _)) = &active.running {
                if running_id == id {
                    return Ok(book_dto(&full));
                }
                return Err(AppError::bad_request(
                    "Another document is already being read aloud. Pause it first.",
                ));
            }
            let token = CancellationToken::new();
            active.running = Some((id.to_owned(), token.clone()));
            token
        };

        let now = jiff::Timestamp::now().to_string();
        self.deps
            .store
            .update_voice_book_state(id.to_owned(), BookState::Working, None, Some(None), now)
            .await?;

        let started = self
            .deps
            .store
            .get_voice_book(id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        let dto = book_dto(&started);
        self.deps.sink.book(&dto);

        let me = Arc::clone(self);
        let book_id = id.to_owned();
        tokio::spawn(async move {
            me.run_book(book_id, model, token).await;
        });
        Ok(dto)
    }

    /// Pauses book `id` if it is running, keeping all completed parts on disk for resume.
    pub async fn pause(&self, id: &str) -> AppResult<VoiceBook> {
        {
            let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((running_id, token)) = &active.running
                && running_id == id
            {
                token.cancel();
            }
        }
        let now = jiff::Timestamp::now().to_string();
        self.deps
            .store
            .update_voice_book_state(id.to_owned(), BookState::Paused, None, None, now)
            .await?;
        let full = self
            .deps
            .store
            .get_voice_book(id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        let dto = book_dto(&full);
        self.deps.sink.book(&dto);
        Ok(dto)
    }

    /// Deletes book `id`, cancelling synthesis if running and removing its folder under
    /// `<Voice folder>/books/<id>/`.
    pub async fn delete(&self, id: &str) -> AppResult<()> {
        {
            let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((running_id, token)) = &active.running
                && running_id == id
            {
                token.cancel();
            }
        }
        self.deps.store.delete_voice_book(id.to_owned()).await?;
        let book_dir = self.folder().await.join(BOOKS_FOLDER).join(id);
        let _ = tokio::task::spawn_blocking(move || {
            if book_dir.is_dir() {
                let _ = std::fs::remove_dir_all(&book_dir);
            }
        })
        .await;
        Ok(())
    }

    /// Exports all finished chapters of book `id` to `dest_dir` as `NN - <title>.wav`.
    pub async fn export(
        &self,
        id: &str,
        dest_dir: &Path,
        forbidden: &[PathBuf],
    ) -> AppResult<usize> {
        let full = self
            .deps
            .store
            .get_voice_book(id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        let folder = self.folder().await;
        let mut forbidden = forbidden.to_vec();
        forbidden.push(folder.clone());
        let chapters: Vec<ExportChapter> = full
            .chapters
            .iter()
            .filter(|c| !c.skipped && c.state == ChapterState::Done)
            .enumerate()
            .filter_map(|(n, c)| {
                let rel = c.file.as_ref()?;
                Some(ExportChapter {
                    number: n + 1,
                    title: c.title.clone(),
                    source_wav: folder.join(rel),
                })
            })
            .collect();
        let dest = dest_dir.to_path_buf();
        tokio::task::spawn_blocking(move || export_chapters_to_folder(&chapters, &dest, &forbidden))
            .await
            .map_err(AppError::internal)?
    }

    async fn run_book(
        self: Arc<Self>,
        book_id: String,
        model: store::VoiceModelRow,
        cancel: CancellationToken,
    ) {
        let outcome = self.synthesize_book(&book_id, &model, &cancel).await;
        {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if active
                .running
                .as_ref()
                .is_some_and(|(rid, _)| rid == &book_id)
            {
                active.running = None;
            }
        }
        let now = jiff::Timestamp::now().to_string();
        match outcome {
            Ok(true) => {
                let _ = self
                    .deps
                    .store
                    .update_voice_book_state(
                        book_id.clone(),
                        BookState::Done,
                        None,
                        Some(None),
                        now,
                    )
                    .await;
                self.deps.sink.finished();
            }
            Ok(false) => {
                // Cancelled/paused cleanly.
                let _ = self
                    .deps
                    .store
                    .update_voice_book_state(book_id.clone(), BookState::Paused, None, None, now)
                    .await;
            }
            Err(err) => {
                let err_json = serde_json::to_string(&err).ok();
                let _ = self
                    .deps
                    .store
                    .update_voice_book_state(
                        book_id.clone(),
                        BookState::Failed,
                        None,
                        Some(err_json),
                        now,
                    )
                    .await;
            }
        }
        if let Ok(Some(full)) = self.deps.store.get_voice_book(book_id).await {
            self.deps.sink.book(&book_dto(&full));
        }
    }

    async fn synthesize_book(
        &self,
        book_id: &str,
        model: &store::VoiceModelRow,
        cancel: &CancellationToken,
    ) -> AppResult<bool> {
        let folder = self.folder().await;
        let book_dir = folder.join(BOOKS_FOLDER).join(book_id);
        tokio::fs::create_dir_all(&book_dir)
            .await
            .map_err(|e| AppError::internal(e.to_string()))?;

        let full = self
            .deps
            .store
            .get_voice_book(book_id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))?;
        let rules: Vec<PronunciationRule> =
            serde_json::from_str(&full.book.pronunciations_json).unwrap_or_default();
        let choice = parse_stored_voice(&full.book);
        let spoken = voice_of(&self.deps.store, model, &choice).await?;
        let held = self.deps.speaker.hold(&model.id, RunKind::Clip).await?;
        let mut book_rate = full.book.rate;

        for ch in &full.chapters {
            if cancel.is_cancelled() {
                drop(held);
                return Ok(false);
            }
            if ch.skipped || ch.state == ChapterState::Done {
                continue;
            }
            self.deps
                .store
                .update_voice_book_chapter_state(
                    ch.id.clone(),
                    ChapterState::Working,
                    None,
                    ch.seconds,
                )
                .await?;
            self.emit_latest(book_id).await;

            // Load existing parts for this chapter (for resume) or split freshly.
            let mut parts: Vec<VoiceBookPartRow> = full
                .parts
                .iter()
                .filter(|p| p.chapter_id == ch.id)
                .cloned()
                .collect();
            if parts.is_empty() {
                let prepared = apply_pronunciations(&ch.text, &rules);
                let pieces = split_chapter_parts(&prepared);
                parts = pieces
                    .into_iter()
                    .enumerate()
                    .map(|(idx, text)| VoiceBookPartRow {
                        id: uuid::Uuid::new_v4().to_string(),
                        chapter_id: ch.id.clone(),
                        idx: idx as u32,
                        text,
                        state: PartState::Pending,
                        file: None,
                        seconds: 0.0,
                    })
                    .collect();
                self.deps
                    .store
                    .replace_voice_book_parts(ch.id.clone(), parts.clone())
                    .await?;
                self.emit_latest(book_id).await;
            }

            let parts_dir = book_dir.join("parts").join(&ch.id);
            tokio::fs::create_dir_all(&parts_dir)
                .await
                .map_err(|e| AppError::internal(e.to_string()))?;

            let mut chapter_seconds = 0.0_f64;
            let mut part_files: Vec<PathBuf> = Vec::with_capacity(parts.len());

            for part in &mut parts {
                if cancel.is_cancelled() {
                    drop(held);
                    return Ok(false);
                }
                if part.state == PartState::Done
                    && let Some(rel) = &part.file
                    && folder.join(rel).is_file()
                {
                    chapter_seconds += part.seconds;
                    part_files.push(folder.join(rel));
                    continue;
                }
                let req = build_tts_request(&part.text, &spoken, model, &folder).await?;
                let wav_bytes = match self.deps.speaker.speak(model, req, cancel.clone()).await {
                    Ok(bytes) => bytes,
                    Err(e) if cancel.is_cancelled() || e.code == errors::CANCELLED => {
                        drop(held);
                        return Ok(false);
                    }
                    Err(e) => {
                        let _ = self
                            .deps
                            .store
                            .update_voice_book_part_state(
                                part.id.clone(),
                                PartState::Failed,
                                None,
                                0.0,
                            )
                            .await;
                        let _ = self
                            .deps
                            .store
                            .update_voice_book_chapter_state(
                                ch.id.clone(),
                                ChapterState::Failed,
                                None,
                                chapter_seconds,
                            )
                            .await;
                        drop(held);
                        return Err(e);
                    }
                };
                let pcm = voice::wav::parse(&wav_bytes)
                    .map_err(|e| errors::speech_not_finished(e.to_string()))?;
                if book_rate == 0 {
                    book_rate = pcm.rate;
                    let _ = self
                        .deps
                        .store
                        .update_voice_book_state(
                            book_id.to_owned(),
                            BookState::Working,
                            Some(book_rate),
                            None,
                            jiff::Timestamp::now().to_string(),
                        )
                        .await;
                }
                let secs = pcm.samples.len() as f64 / f64::from(pcm.rate);
                let labeled = voice::wav::write(&pcm);
                let rel = format!(
                    "{BOOKS_FOLDER}/{book_id}/parts/{}/{:04}.wav",
                    ch.id, part.idx
                );
                let abs = folder.join(&rel);
                tokio::fs::write(&abs, &labeled)
                    .await
                    .map_err(|e| AppError::internal(e.to_string()))?;
                part.state = PartState::Done;
                part.file = Some(rel.clone());
                part.seconds = secs;
                chapter_seconds += secs;
                part_files.push(abs);
                self.deps
                    .store
                    .update_voice_book_part_state(part.id.clone(), PartState::Done, Some(rel), secs)
                    .await?;
                self.emit_latest(book_id).await;
            }

            // Stream-assemble the chapter WAV onto disk without holding the full chapter in RAM.
            let ch_rel = format!("{BOOKS_FOLDER}/{book_id}/chapter-{:03}.wav", ch.idx + 1);
            let ch_abs = folder.join(&ch_rel);
            let ch_tmp = folder.join(format!("{ch_rel}.partial"));
            let rate = book_rate.max(24_000);
            let assemble_files = part_files.clone();
            tokio::task::spawn_blocking(move || -> AppResult<()> {
                let file = std::fs::File::create(&ch_tmp)
                    .map_err(|e| AppError::internal(e.to_string()))?;
                let mut writer = voice::wav::WavWriter::new(file, rate)
                    .map_err(|e| AppError::internal(e.to_string()))?;
                for (i, p) in assemble_files.iter().enumerate() {
                    if i > 0 {
                        writer
                            .write_silence(voice::wav::PARAGRAPH_GAP)
                            .map_err(|e| AppError::internal(e.to_string()))?;
                    }
                    writer
                        .append_wav_file(p)
                        .map_err(|e| AppError::internal(e.to_string()))?;
                }
                writer
                    .finish()
                    .map_err(|e| AppError::internal(e.to_string()))?;
                std::fs::rename(&ch_tmp, &ch_abs).map_err(|e| AppError::internal(e.to_string()))?;
                Ok(())
            })
            .await
            .map_err(AppError::internal)??;

            self.deps
                .store
                .update_voice_book_chapter_state(
                    ch.id.clone(),
                    ChapterState::Done,
                    Some(ch_rel),
                    chapter_seconds,
                )
                .await?;
            self.emit_latest(book_id).await;
        }
        drop(held);
        Ok(true)
    }

    async fn emit_latest(&self, book_id: &str) {
        if let Ok(Some(full)) = self.deps.store.get_voice_book(book_id.to_owned()).await {
            self.deps.sink.book(&book_dto(&full));
        }
    }
}

/// Applies pronunciation dictionary rules (whole-word, case-insensitive, longest `from` first).
pub fn apply_pronunciations(text: &str, rules: &[PronunciationRule]) -> String {
    let mut active: Vec<(&str, &str)> = rules
        .iter()
        .map(|r| (r.from.trim(), r.to.trim()))
        .filter(|(from, to)| !from.is_empty() && !to.is_empty())
        .collect();
    if active.is_empty() {
        return text.to_owned();
    }
    // Longest-first so multi-word or longer names win over substrings.
    active.sort_by_key(|a| std::cmp::Reverse(a.0.chars().count()));
    let mut current = text.to_owned();
    for (from, to) in active {
        current = replace_whole_word_ci(&current, from, to);
    }
    current
}

fn replace_whole_word_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let escaped = regex::escape(needle);
    let pattern = format!(r"(?i)\b{escaped}\b");
    let Ok(re) = regex::Regex::new(&pattern) else {
        return haystack.to_owned();
    };
    re.replace_all(haystack, replacement).into_owned()
}

fn clean_pronunciations(rules: Vec<VoiceBookPronunciation>) -> AppResult<Vec<PronunciationRule>> {
    if rules.len() > MAX_PRONUNCIATIONS {
        return Err(AppError::bad_request(
            "A pronunciation list can hold at most 500 entries.",
        ));
    }
    Ok(rules
        .into_iter()
        .map(|r| PronunciationRule {
            from: r.from.trim().to_owned(),
            to: r.to.trim().to_owned(),
        })
        .filter(|r| !r.from.is_empty() && !r.to.is_empty())
        .collect())
}

/// Splits a chapter body into <= [`MAX_PART_CHARS`] chunks on sentence/paragraph boundaries.
pub fn split_chapter_parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut cur_chars = 0usize;
    for piece in voice::text::split(text, &[]).pieces {
        let p = piece.text.trim();
        if p.is_empty() {
            continue;
        }
        let plen = p.chars().count();
        if !cur.is_empty() && cur_chars + plen + 2 > MAX_PART_CHARS {
            parts.push(std::mem::take(&mut cur));
            cur_chars = 0;
        }
        if !cur.is_empty() {
            cur.push_str(if piece.ends_paragraph { "\n\n" } else { " " });
            cur_chars += 2;
        }
        cur.push_str(p);
        cur_chars += plen;
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

async fn resolve_default_model_voice(
    store: &Store,
    prefs: &prefs::VoicePrefs,
) -> (Option<String>, String, String, String) {
    let model = match &prefs.default_model_id {
        Some(id) => store.voice_model(id).await.ok().flatten(),
        None => store
            .voice_models()
            .await
            .ok()
            .and_then(|mut v| v.drain(..).next()),
    };
    let Some(model) = model else {
        return (
            None,
            String::new(),
            "Default voice".to_owned(),
            "[]".to_owned(),
        );
    };
    let choice = prefs.default_voice.clone();
    let (vlabel, vids) = match voice_of(store, &model, &choice).await {
        Ok(spoken) => spoken_meta(&spoken, &model),
        Err(_) => (
            model
                .default_voice
                .clone()
                .unwrap_or_else(|| "Default voice".to_owned()),
            "[]".to_owned(),
        ),
    };
    (Some(model.id), model.name, vlabel, vids)
}

fn spoken_meta(spoken: &SpokenIn, model: &store::VoiceModelRow) -> (String, String) {
    match spoken {
        SpokenIn::Own { id, name, .. } => (
            name.clone(),
            serde_json::to_string(&vec![id.clone()]).unwrap_or_else(|_| "[]".to_owned()),
        ),
        SpokenIn::BuiltIn(name) => (name.clone(), "[]".to_owned()),
        SpokenIn::Default => (
            model
                .default_voice
                .clone()
                .unwrap_or_else(|| "Default voice".to_owned()),
            "[]".to_owned(),
        ),
    }
}

fn parse_stored_voice(book: &VoiceBookRow) -> VoiceChoice {
    let ids: Vec<String> = serde_json::from_str(&book.voice_ids_json).unwrap_or_default();
    if let Some(id) = ids.into_iter().next() {
        return VoiceChoice::Own { voice_id: id };
    }
    if !book.voice_label.is_empty() && book.voice_label != "Default voice" {
        return VoiceChoice::BuiltIn {
            name: book.voice_label.clone(),
        };
    }
    VoiceChoice::Default
}

async fn build_tts_request(
    text: &str,
    spoken: &SpokenIn,
    model: &store::VoiceModelRow,
    voice_folder: &Path,
) -> AppResult<TtsRequest> {
    let mut req = TtsRequest {
        input: text.to_owned(),
        voice: None,
        speaker_ref_wav: None,
        speaker_ref_text: None,
        lang: None,
        seed: None,
        n_predict: None,
    };
    match spoken {
        SpokenIn::Own { id, language, .. } => {
            let ref_path = voice_folder.join("voices").join(id).join("reference.wav");
            let bytes = tokio::fs::read(&ref_path)
                .await
                .map_err(|_| errors::reference_missing())?;
            req.speaker_ref_wav = Some(bytes);
            if let Some(lang) = language
                && model.languages.iter().any(|l| l.eq_ignore_ascii_case(lang))
            {
                req.lang = Some(lang.clone());
            }
        }
        SpokenIn::BuiltIn(name) => {
            if model.voices.as_ref().is_some_and(|v| v.contains(name)) {
                req.voice = Some(name.clone());
            }
        }
        SpokenIn::Default => {}
    }
    Ok(req)
}

fn book_dto(full: &VoiceBookFull) -> VoiceBook {
    let pronunciations: Vec<VoiceBookPronunciation> =
        serde_json::from_str::<Vec<PronunciationRule>>(&full.book.pronunciations_json)
            .unwrap_or_default()
            .into_iter()
            .map(|r| VoiceBookPronunciation {
                from: r.from,
                to: r.to,
            })
            .collect();
    let error = full
        .book
        .error_json
        .as_deref()
        .and_then(|s| serde_json::from_str::<AppError>(s).ok());
    let mut parts_total = 0u32;
    let mut parts_done = 0u32;
    let chapters: Vec<VoiceBookChapter> = full
        .chapters
        .iter()
        .map(|c| {
            let ch_parts: Vec<&VoiceBookPartRow> =
                full.parts.iter().filter(|p| p.chapter_id == c.id).collect();
            let ch_total = ch_parts.len() as u32;
            let ch_done = ch_parts
                .iter()
                .filter(|p| p.state == PartState::Done)
                .count() as u32;
            if !c.skipped {
                parts_total += ch_total;
                parts_done += ch_done;
            }
            VoiceBookChapter {
                id: c.id.clone(),
                idx: c.idx,
                title: c.title.clone(),
                chars: c.text.chars().count() as u32,
                skipped: c.skipped,
                state: match c.state {
                    ChapterState::Pending => VoiceBookChapterState::Pending,
                    ChapterState::Working => VoiceBookChapterState::Working,
                    ChapterState::Done => VoiceBookChapterState::Done,
                    ChapterState::Failed => VoiceBookChapterState::Failed,
                },
                parts_done: ch_done,
                parts_total: ch_total,
                seconds: c.seconds,
            }
        })
        .collect();
    let total_seconds: f64 = chapters.iter().map(|c| c.seconds).sum();
    VoiceBook {
        id: full.book.id.clone(),
        title: full.book.title.clone(),
        source_name: full.book.source_name.clone(),
        model_id: full.book.model_id.clone(),
        model_name: full.book.model_name.clone(),
        voice_label: full.book.voice_label.clone(),
        state: match full.book.state {
            BookState::Draft => VoiceBookState::Draft,
            BookState::Working => VoiceBookState::Working,
            BookState::Paused => VoiceBookState::Paused,
            BookState::Done => VoiceBookState::Done,
            BookState::Stopped => VoiceBookState::Stopped,
            BookState::Failed => VoiceBookState::Failed,
        },
        pronunciations,
        chapters,
        parts_done,
        parts_total,
        total_seconds,
        error,
        created_at: full.book.created_at.clone(),
        updated_at: full.book.updated_at.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pronunciation_dict_is_whole_word_case_insensitive_longest_first() {
        let rules = vec![
            PronunciationRule {
                from: "SQL".into(),
                to: "sequel".into(),
            },
            PronunciationRule {
                from: "SQLite".into(),
                to: "ess queue light".into(),
            },
            PronunciationRule {
                from: "Dr. Chen".into(),
                to: "Doctor Chen".into(),
            },
        ];
        let out = apply_pronunciations("dr. chen uses sql and SQLite, not MySQL or sqls.", &rules);
        assert_eq!(
            out,
            "Doctor Chen uses sequel and ess queue light, not MySQL or sqls."
        );
    }

    #[test]
    fn split_chapter_parts_respects_2000_char_bound() {
        let text = "Hello world. ".repeat(300); // ~3,900 chars
        let parts = split_chapter_parts(&text);
        assert!(parts.len() >= 2);
        for part in &parts {
            assert!(part.chars().count() <= MAX_PART_CHARS);
        }
    }
}
