//! Long documents read aloud / Audiobooks (0.7.0 C21).
//!
//! Imports EPUB, PDF, TXT, or Markdown documents into chapters via `tools::chapters`, lets the
//! user pick chapters, titles, model, voice, and a "Say it this way" pronunciation dictionary
//! (whole-word, case-insensitive, longest-first, <= 500 rules), and synthesizes one book at a
//! time in the background into resumable part WAVs and assembled chapter WAVs under
//! `<Voice folder>/books/<book_id>/`.
//!
//! - Speaks a part piece by piece, as clips do (`clips::request`, `clips::speak_piece`): the
//!   engine cuts a longer request short without notice. Every piece has the book's own seed.
//! - Survives pause/resume and app restarts (`repair` pauses interrupted books on startup so
//!   completed parts are never redone).
//! - Streams chapter assembly onto disk via `voice::wav::WavWriter` so multi-hour chapters never
//!   load whole audio files into RAM.
//! - Sends `Notice::Audiobook` when a book completes while the window is in the background.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use store::{
    BookState, ChapterState, FinishedVoiceBookChapter, PartState, PronunciationRule, Store,
    VoiceBookChapterRow, VoiceBookFull, VoiceBookPartRow, VoiceBookRow,
};
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use voice::wav::{PARAGRAPH_GAP, SENTENCE_GAP, StreamWavError};

use super::book_export::{ExportChapter, export_chapters_to_folder};
use super::clips::{
    Speaker, SpokenIn, ended_at_limit, joined_wav, make_below, read_reference_of, ready_root,
    request, sound_of, speak_piece, voice_of,
};
use super::dto::{
    VoiceBook, VoiceBookChapter, VoiceBookChapterState, VoiceBookPronunciation, VoiceBookState,
    VoiceBookUpdatePatch, VoiceChoice,
};
use super::engine::RunKind;
use super::errors;
use super::prefs;
use super::voices::is_voice_id;
use crate::error::{AppError, AppResult};

/// The event that carries an audiobook's updated state to the main window.
pub const BOOK_EVENT: &str = "voice-book";

/// Maximum pronunciation rules allowed per document.
pub const MAX_PRONUNCIATIONS: usize = 500;
/// Maximum characters per spoken part inside a chapter.
pub const MAX_PART_CHARS: usize = 2_000;
/// What stands between two paragraphs in a part, and at the end of a part that ends one.
const PARAGRAPH_END: &str = "\n\n";
/// The sample rate of a chapter with nothing to say.
const DEFAULT_RATE: u32 = 24_000;
/// The frames the pinned engine ends a request at that names no limit (`clips::FRAME_RATES`).
const ENGINE_FRAMES: i32 = 512;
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

/// The run that reads a book aloud.
struct Run {
    /// Tells this run from an earlier or a later one of the same book.
    number: u64,
    book_id: String,
    cancel: CancellationToken,
    /// Closed once the run has ended and let go of its place.
    ended: watch::Receiver<()>,
}

#[derive(Default)]
struct ActiveBook {
    runs: u64,
    running: Option<Run>,
}

/// The one place for a run. Dropping it, however the run or its start ended, lets the next one
/// have it and wakes who waits for that.
struct RunPlace {
    books: Arc<Books>,
    number: u64,
    cancel: CancellationToken,
    /// Dropped after `drop` cleared the place: what `Run::ended` waits for.
    _ended: watch::Sender<()>,
}

impl Drop for RunPlace {
    fn drop(&mut self) {
        let mut active = self.books.active();
        if active
            .running
            .as_ref()
            .is_some_and(|run| run.number == self.number)
        {
            active.running = None;
        }
    }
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

    /// After start-up, off the start (the Voice folder's disk may be slow): a finished chapter
    /// whose file is not in the Voice folder, as after restoring a backup on another computer,
    /// is to be read again and its book is paused. A Voice folder the person chose that is not
    /// there says nothing about its files. One that was lost and is there again is finished
    /// ([`Self::find_lost_chapters`]).
    pub async fn drop_lost_chapters(&self) -> AppResult<usize> {
        self.find_lost_chapters().await?;
        let finished = self.deps.store.finished_voice_book_chapters().await?;
        self.drop_lost(finished).await
    }

    /// [`Self::drop_lost_chapters`] of the finished chapters `finished`.
    async fn drop_lost(&self, finished: Vec<FinishedVoiceBookChapter>) -> AppResult<usize> {
        if finished.is_empty() {
            return Ok(0);
        }
        let folder = self.folder().await;
        let is_default = folder == self.deps.default_folder;
        let lost = tokio::task::spawn_blocking(move || {
            if !is_default && !folder.is_dir() {
                return Vec::new();
            }
            let is_gone = |file: &str| {
                own_file(&folder, file).is_none_or(|path| {
                    std::fs::metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                })
            };
            finished.into_iter().filter(|c| is_gone(&c.file)).collect()
        })
        .await
        .map_err(AppError::internal)?;
        let mut dropped = 0;
        for chapter in lost {
            let book_id = chapter.book_id.clone();
            // One being read now took its chapters as they were; the next start sees to it.
            let running = self.is_running(&book_id);
            let now = jiff::Timestamp::now().to_string();
            if !running
                && self
                    .deps
                    .store
                    .lose_voice_book_chapter_file(chapter, now)
                    .await?
            {
                dropped += 1;
                self.emit_latest(&book_id).await;
            }
        }
        Ok(dropped)
    }

    /// At start-up and when the Voice folder changes: a chapter whose file was not in the Voice
    /// folder set then, and is in the one set now, is finished again, and so is its book.
    pub async fn find_lost_chapters(&self) -> AppResult<usize> {
        let lost = self.deps.store.lost_voice_book_chapters().await?;
        if lost.is_empty() {
            return Ok(0);
        }
        let folder = self.folder().await;
        let there = tokio::task::spawn_blocking(move || {
            let is_there = |file: &str| own_file(&folder, file).is_some_and(|path| path.is_file());
            lost.into_iter()
                .filter(|c| is_there(&c.file))
                .collect::<Vec<_>>()
        })
        .await
        .map_err(AppError::internal)?;
        let mut found = 0;
        for chapter in there {
            let book_id = chapter.book_id.clone();
            // The run of a book sees for itself what is there.
            let running = self.is_running(&book_id);
            let now = jiff::Timestamp::now().to_string();
            if !running
                && self
                    .deps
                    .store
                    .find_voice_book_chapter_file(chapter, now)
                    .await?
            {
                found += 1;
                self.emit_latest(&book_id).await;
            }
        }
        Ok(found)
    }

    async fn folder(&self) -> PathBuf {
        super::clips::voice_folder(&self.deps.store, &self.deps.default_folder).await
    }

    /// The Voice folder, once it can be written in: one the person chose that is not there, most
    /// often on a drive that is not connected, is refused and never made again elsewhere.
    async fn ready_folder(&self) -> AppResult<PathBuf> {
        let folder = self.folder().await;
        let (at, default) = (folder.clone(), self.deps.default_folder.clone());
        tokio::task::spawn_blocking(move || ready_root(&at, &default, AppError::internal))
            .await
            .map_err(AppError::internal)??;
        Ok(folder)
    }

    fn active(&self) -> std::sync::MutexGuard<'_, ActiveBook> {
        self.active.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_running(&self, id: &str) -> bool {
        let active = self.active();
        active.running.as_ref().is_some_and(|run| run.book_id == id)
    }

    /// Takes the place for a run of book `id`, once a run that was told to stop has ended.
    /// `None` when `id` is being read already.
    async fn take_place(self: &Arc<Self>, id: &str) -> AppResult<Option<RunPlace>> {
        loop {
            let mut ending = {
                let mut active = self.active();
                match &active.running {
                    None => {
                        let (ended_tx, ended) = watch::channel(());
                        let cancel = CancellationToken::new();
                        active.runs += 1;
                        let number = active.runs;
                        active.running = Some(Run {
                            number,
                            book_id: id.to_owned(),
                            cancel: cancel.clone(),
                            ended,
                        });
                        return Ok(Some(RunPlace {
                            books: Arc::clone(self),
                            number,
                            cancel,
                            _ended: ended_tx,
                        }));
                    }
                    Some(run) if run.cancel.is_cancelled() => run.ended.clone(),
                    Some(run) if run.book_id == id => return Ok(None),
                    Some(_) => {
                        return Err(AppError::bad_request(
                            "Another document is already being read aloud. Pause it first.",
                        ));
                    }
                }
            };
            // Nothing is ever sent: this returns when the run let go of its place.
            let _ = ending.changed().await;
        }
    }

    /// Stops the run of book `id`, if there is one, and returns once it has ended.
    async fn stop_run(&self, id: &str) {
        let ending = {
            let active = self.active();
            active
                .running
                .as_ref()
                .filter(|run| run.book_id == id)
                .map(|run| {
                    run.cancel.cancel();
                    run.ended.clone()
                })
        };
        if let Some(mut ending) = ending {
            let _ = ending.changed().await;
        }
    }

    async fn full(&self, id: &str) -> AppResult<VoiceBookFull> {
        self.deps
            .store
            .get_voice_book(id.to_owned())
            .await?
            .ok_or_else(|| AppError::not_found("book"))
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

        // Everything that can be refused is checked before anything is changed.
        let rules = patch.pronunciations.map(clean_pronunciations).transpose()?;
        let revoice = if patch.model_id.is_some() || patch.voice.is_some() {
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
            Some((Some(model.id), model.name, vlabel, vids))
        } else {
            None
        };
        let revoiced = revoice.as_ref().is_some_and(|(model_id, _, label, ids)| {
            *model_id != full.book.model_id
                || *label != full.book.voice_label
                || *ids != full.book.voice_ids_json
        });
        let texts: HashMap<String, String> = patch
            .chapters
            .iter()
            .flatten()
            .filter_map(|cp| Some((cp.id.clone(), cp.text.clone()?)))
            .collect();
        // Before the new settings are kept: stopped halfway, a chapter is only read again.
        self.unmake_changed(&full, rules.clone(), texts, revoiced)
            .await?;

        if let Some(rules) = rules {
            let json = serde_json::to_string(&rules).map_err(AppError::internal)?;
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

        if patch.title.is_some() || revoice.is_some() {
            let title = patch
                .title
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| full.book.title.clone());
            let (model_id, model_name, voice_label, voice_ids_json) =
                revoice.unwrap_or_else(|| {
                    (
                        full.book.model_id.clone(),
                        full.book.model_name.clone(),
                        full.book.voice_label.clone(),
                        full.book.voice_ids_json.clone(),
                    )
                });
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

    /// Puts back what a change of the rules, a chapter's text or the voice makes out of date, so
    /// the next run reads it again:
    ///
    /// - A chapter whose spoken words change is unread again, a finished one too. Its spoken
    ///   parts whose words stay the same are kept.
    /// - Another voice or model: a chapter not finished starts again, so no chapter is in two
    ///   voices (nor at two sample rates). A finished one keeps its sound, but not its parts;
    ///   one whose file is in another Voice folder still names it.
    async fn unmake_changed(
        &self,
        full: &VoiceBookFull,
        rules: Option<Vec<PronunciationRule>>,
        texts: HashMap<String, String>,
        revoiced: bool,
    ) -> AppResult<()> {
        let old_rules: Vec<PronunciationRule> =
            serde_json::from_str(&full.book.pronunciations_json).unwrap_or_default();
        let rules = rules.unwrap_or_else(|| old_rules.clone());
        let mut stored: HashMap<String, Vec<VoiceBookPartRow>> = HashMap::new();
        for part in &full.parts {
            stored
                .entry(part.chapter_id.clone())
                .or_default()
                .push(part.clone());
        }
        let started: Vec<VoiceBookChapterRow> = full
            .chapters
            .iter()
            .filter(|c| {
                c.state == ChapterState::Done || c.file.is_some() || stored.contains_key(&c.id)
            })
            .cloned()
            .collect();
        if started.is_empty() || (rules == old_rules && texts.is_empty() && !revoiced) {
            return Ok(());
        }
        // A long book and many rules take a while.
        let changed = tokio::task::spawn_blocking(move || {
            let (old, new) = (Pronouncer::new(&old_rules), Pronouncer::new(&rules));
            let mut changed = Vec::new();
            for ch in started {
                let text = texts.get(&ch.id).unwrap_or(&ch.text);
                let words = chapter_parts(text, &new);
                let new_words = words != chapter_parts(&ch.text, &old);
                if !new_words && !revoiced {
                    continue;
                }
                let spoken = stored.remove(&ch.id).unwrap_or_default();
                let parts = if revoiced || spoken.is_empty() {
                    Vec::new()
                } else {
                    let mut parts = part_rows(&ch.id, words);
                    // By place too: a part's file is named by its place in the chapter.
                    for part in &mut parts {
                        if let Some(same) = spoken.iter().find(|s| {
                            s.idx == part.idx && s.text == part.text && s.state == PartState::Done
                        }) {
                            *part = same.clone();
                        }
                    }
                    parts
                };
                let unread = if new_words {
                    Some((None, 0.0))
                } else if ch.state != ChapterState::Done {
                    let seconds = if ch.file.is_some() { ch.seconds } else { 0.0 };
                    Some((ch.file, seconds))
                } else {
                    None
                };
                changed.push((ch.id, parts, unread));
            }
            changed
        })
        .await
        .map_err(AppError::internal)?;
        for (chapter_id, parts, unread) in changed {
            self.deps
                .store
                .replace_voice_book_parts(chapter_id.clone(), parts)
                .await?;
            if let Some((file, seconds)) = unread {
                self.deps
                    .store
                    .update_voice_book_chapter_state(
                        chapter_id,
                        ChapterState::Pending,
                        file,
                        seconds,
                    )
                    .await?;
            }
        }
        Ok(())
    }

    /// Starts (or resumes) synthesizing book `id` in the background. Only one book runs at a
    /// time; one that was just paused is waited for.
    pub async fn start(self: &Arc<Self>, id: &str) -> AppResult<VoiceBook> {
        // Any error from here on gives the place back.
        let Some(place) = self.take_place(id).await? else {
            return Ok(book_dto(&self.full(id).await?));
        };
        let full = self.full(id).await?;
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
        let folder = self.ready_folder().await?;
        if let Some(free) = reverse::diskspace::free_bytes(&folder)
            && free < MIN_FREE_DISK_BYTES
        {
            return Err(AppError::bad_request(
                "Free up some disk space before reading a long document aloud.",
            ));
        }

        let now = jiff::Timestamp::now().to_string();
        self.deps
            .store
            .update_voice_book_state(id.to_owned(), BookState::Working, None, Some(None), now)
            .await?;

        let dto = book_dto(&self.full(id).await?);
        self.deps.sink.book(&dto);

        let me = Arc::clone(self);
        let book_id = id.to_owned();
        tokio::spawn(async move {
            me.run_book(book_id, model, place).await;
        });
        Ok(dto)
    }

    /// Pauses book `id` if it is running, keeping all completed parts on disk for resume.
    /// Returns once its run has ended, so what comes next never meets it.
    pub async fn pause(&self, id: &str) -> AppResult<VoiceBook> {
        self.stop_run(id).await;
        let mut full = self.full(id).await?;
        // The run wrote how it ended (it may have finished just then). Still `working` is one
        // that could not, unless a Resume that waited for the same end reads it already.
        if full.book.state == BookState::Working && !self.is_running(id) {
            let now = jiff::Timestamp::now().to_string();
            self.deps
                .store
                .update_voice_book_state(id.to_owned(), BookState::Paused, None, None, now)
                .await?;
            full = self.full(id).await?;
        }
        let dto = book_dto(&full);
        self.deps.sink.book(&dto);
        Ok(dto)
    }

    /// Deletes book `id`, cancelling synthesis if running and removing its folder under
    /// `<Voice folder>/books/<id>/`.
    pub async fn delete(&self, id: &str) -> AppResult<()> {
        // Waited for, so it writes nothing after its folder is gone.
        self.stop_run(id).await;
        if self
            .deps
            .store
            .delete_voice_book(id.to_owned())
            .await?
            .is_none()
        {
            // No book of the app's has that id, so no folder of it is the app's to remove.
            return Ok(());
        }
        if !is_voice_id(id) {
            // Never the app's: a database restored by an earlier version was not checked for
            // ids that lead out of `books/`.
            return Ok(());
        }
        let book_dir = self.folder().await.join(BOOKS_FOLDER).join(id);
        let _ = tokio::task::spawn_blocking(move || {
            if book_dir.is_dir() {
                let _ = std::fs::remove_dir_all(&book_dir);
            }
        })
        .await;
        Ok(())
    }

    /// Exports all finished chapters of book `id` to `dest_dir` as `NN - <title>.wav`. One whose
    /// file is gone is refused, and is to be read again: the page then offers *Resume*.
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
        if folder != self.deps.default_folder && !folder.is_dir() {
            return Err(errors::folder_missing());
        }
        let mut forbidden = forbidden.to_vec();
        forbidden.push(folder.clone());
        let finished = || {
            full.chapters
                .iter()
                .filter(|c| !c.skipped && c.state == ChapterState::Done)
        };
        let chapters: Vec<ExportChapter> = finished()
            .enumerate()
            .filter_map(|(n, c)| {
                let rel = c.file.as_ref()?;
                Some(ExportChapter {
                    number: n + 1,
                    title: c.title.clone(),
                    // None of the app's own is no file, which the export refuses.
                    source_wav: own_file(&folder, rel).unwrap_or_default(),
                })
            })
            .collect();
        let named = finished()
            .filter_map(|c| {
                Some(FinishedVoiceBookChapter {
                    book_id: c.book_id.clone(),
                    id: c.id.clone(),
                    file: c.file.clone()?,
                })
            })
            .collect();
        self.drop_lost(named).await?;
        let dest = dest_dir.to_path_buf();
        tokio::task::spawn_blocking(move || export_chapters_to_folder(&chapters, &dest, &forbidden))
            .await
            .map_err(AppError::internal)?
    }

    async fn run_book(
        self: Arc<Self>,
        book_id: String,
        model: store::VoiceModelRow,
        place: RunPlace,
    ) {
        let outcome = self.synthesize_book(&book_id, &model, &place.cancel).await;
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
        // Only now: a run that starts next must not have its state written over by this one.
        drop(place);
        self.emit_latest(&book_id).await;
    }

    async fn synthesize_book(
        &self,
        book_id: &str,
        model: &store::VoiceModelRow,
        cancel: &CancellationToken,
    ) -> AppResult<bool> {
        let folder = self.ready_folder().await?;
        let book_dir = folder.join(BOOKS_FOLDER).join(book_id);

        let full = self.full(book_id).await?;
        let rules: Vec<PronunciationRule> =
            serde_json::from_str(&full.book.pronunciations_json).unwrap_or_default();
        let rules = Pronouncer::new(&rules);
        let choice = parse_stored_voice(&full.book);
        let spoken = voice_of(&self.deps.store, model, &choice).await?;
        // The recording of the person's voice it is spoken in, read once.
        let reference = match &spoken {
            SpokenIn::Own { id, .. } => {
                Some(read_reference_of(&self.deps.store, &folder, id).await?)
            }
            _ => None,
        };
        let seed = book_seed(book_id);
        let held = tokio::select! {
            biased;
            () = cancel.cancelled() => return Ok(false),
            held = self.deps.speaker.hold(&model.id, RunKind::Clip) => held,
        };
        let held = match held {
            Ok(held) => held,
            Err(e) if paused_by(&e, cancel) => return Ok(false),
            Err(e) => return Err(e),
        };
        let mut book_rate = full.book.rate;

        for ch in &full.chapters {
            if cancel.is_cancelled() {
                drop(held);
                return Ok(false);
            }
            let whole = || {
                let mut parts = full.parts.iter().filter(|p| p.chapter_id == ch.id);
                !parts.any(|part| cut_by_the_engine(part, &model.family))
            };
            // Its file may have been deleted since.
            let is_there = || {
                let file = ch.file.as_ref().and_then(|rel| own_file(&folder, rel));
                file.is_some_and(|path| path.is_file())
            };
            if ch.skipped {
                continue;
            }
            // Finished, or finished in the Voice folder set now before another one was.
            if (ch.state == ChapterState::Done || ch.file.is_some()) && is_there() && whole() {
                if ch.state != ChapterState::Done {
                    self.deps
                        .store
                        .update_voice_book_chapter_state(
                            ch.id.clone(),
                            ChapterState::Done,
                            ch.file.clone(),
                            ch.seconds,
                        )
                        .await?;
                    self.emit_latest(book_id).await;
                }
                continue;
            }
            // A file that is not here may be in another Voice folder: named until it is made here.
            let elsewhere = ch.file.clone().filter(|_| !is_there());
            self.deps
                .store
                .update_voice_book_chapter_state(
                    ch.id.clone(),
                    ChapterState::Working,
                    elsewhere.clone(),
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
                parts = part_rows(&ch.id, chapter_parts(&ch.text, &rules));
                self.deps
                    .store
                    .replace_voice_book_parts(ch.id.clone(), parts.clone())
                    .await?;
                self.emit_latest(book_id).await;
            }

            let parts_dir = book_dir.join("parts").join(&ch.id);
            let (root, dir) = (folder.clone(), parts_dir.clone());
            tokio::task::spawn_blocking(move || {
                make_below(&root, &dir).map_err(|e| {
                    if root.is_dir() {
                        AppError::internal(e)
                    } else {
                        errors::folder_missing()
                    }
                })
            })
            .await
            .map_err(AppError::internal)??;

            let mut chapter_seconds = 0.0_f64;
            // Each part's file, and whether a paragraph ends with it.
            let mut part_files: Vec<(PathBuf, bool)> = Vec::with_capacity(parts.len());

            for part in &mut parts {
                if cancel.is_cancelled() {
                    drop(held);
                    return Ok(false);
                }
                let ends_paragraph = part.text.ends_with(PARAGRAPH_END);
                if part.state == PartState::Done
                    && let Some(path) = part.file.as_ref().and_then(|rel| own_file(&folder, rel))
                    && path.is_file()
                    && !cut_by_the_engine(part, &model.family)
                {
                    chapter_seconds += part.seconds;
                    part_files.push((path, ends_paragraph));
                    continue;
                }
                let made = self
                    .speak_part(
                        &part.text,
                        model,
                        &spoken,
                        reference.as_deref(),
                        seed,
                        cancel,
                    )
                    .await;
                let (labeled, secs, rate) = match made {
                    Ok(made) => made,
                    Err(e) if paused_by(&e, cancel) => {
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
                                elsewhere.clone(),
                                if elsewhere.is_some() {
                                    ch.seconds
                                } else {
                                    chapter_seconds
                                },
                            )
                            .await;
                        drop(held);
                        return Err(e);
                    }
                };
                if book_rate != rate {
                    book_rate = rate;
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
                part_files.push((abs, ends_paragraph));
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
            let assembled = tokio::task::spawn_blocking(move || -> AppResult<()> {
                // The rate of this chapter's own sound: another chapter may be in another voice.
                let rate = match part_files.first() {
                    Some((first, _)) => {
                        let bytes = std::fs::read(first).map_err(AppError::internal)?;
                        sound_of(&bytes)?.rate
                    }
                    None => DEFAULT_RATE,
                };
                let file = std::fs::File::create(&ch_tmp)
                    .map_err(|e| AppError::internal(e.to_string()))?;
                let mut writer = voice::wav::WavWriter::new(file, rate)
                    .map_err(|e| AppError::internal(e.to_string()))?;
                for (i, (p, ends_paragraph)) in part_files.iter().enumerate() {
                    writer.append_wav_file(p).map_err(|e| match e {
                        StreamWavError::Io(e) => AppError::internal(e.to_string()),
                        StreamWavError::Wav(e) => errors::sound_unreadable(e.to_string()),
                    })?;
                    if i + 1 < part_files.len() {
                        let gap = if *ends_paragraph {
                            PARAGRAPH_GAP
                        } else {
                            SENTENCE_GAP
                        };
                        writer
                            .write_silence(gap)
                            .map_err(|e| AppError::internal(e.to_string()))?;
                    }
                }
                writer
                    .finish()
                    .map_err(|e| AppError::internal(e.to_string()))?;
                std::fs::rename(&ch_tmp, &ch_abs).map_err(|e| AppError::internal(e.to_string()))?;
                Ok(())
            })
            .await
            .map_err(AppError::internal)?;
            if let Err(e) = assembled {
                if e.code == errors::ENGINE_FAILED {
                    // The parts do not join (one is damaged, or an earlier version kept them at
                    // two rates): the next run speaks them again, else each would end here.
                    self.deps
                        .store
                        .replace_voice_book_parts(ch.id.clone(), Vec::new())
                        .await?;
                }
                return Err(e);
            }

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

    /// Speaks `text`, a part, and returns its WAV file, its seconds and its sample rate. Each
    /// piece of at most `voice::text::MAX_PIECE_CHARS` characters is a request of its own: the
    /// engine cuts the sound of a longer one short without notice.
    async fn speak_part(
        &self,
        text: &str,
        model: &store::VoiceModelRow,
        spoken: &SpokenIn,
        reference: Option<&[u8]>,
        seed: i64,
        cancel: &CancellationToken,
    ) -> AppResult<(Vec<u8>, f64, u32)> {
        let mut made = Vec::new();
        for piece in voice::text::split(text, &[]).pieces {
            let request = request(model, spoken, reference, &piece.text, seed);
            let bytes = speak_piece(self.deps.speaker.as_ref(), model, &request, cancel).await?;
            let pcm = sound_of(&bytes)?;
            let seconds = pcm.samples.len() as f64 / f64::from(pcm.rate);
            if ended_at_limit(&model.family, request.n_predict, seconds) {
                tracing::warn!(model = %model.id, "a piece of a book may have been cut short");
            }
            made.push((pcm, piece.ends_paragraph));
        }
        let rate = made
            .first()
            .map(|(pcm, _)| pcm.rate)
            .ok_or_else(|| errors::sound_unreadable("the part has nothing to say"))?;
        let (wav, seconds) = joined_wav(&made)?;
        Ok((wav, seconds, rate))
    }

    async fn emit_latest(&self, book_id: &str) {
        if let Ok(Some(full)) = self.deps.store.get_voice_book(book_id.to_owned()).await {
            self.deps.sink.book(&book_dto(&full));
        }
    }
}

/// The file `rel` in the Voice folder `folder`, or `None` when it leads out of it: a database
/// restored by an earlier version was not checked for that.
fn own_file(folder: &Path, rel: &str) -> Option<PathBuf> {
    Path::new(rel)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
        .then(|| folder.join(rel))
}

/// Whether the sound of `part` ends where the engine cut it: earlier versions asked for a whole
/// part in one request that named no limit, so most of it is missing. It is spoken again.
fn cut_by_the_engine(part: &VoiceBookPartRow, family: &str) -> bool {
    part.text.chars().count() > voice::text::MAX_PIECE_CHARS
        && ended_at_limit(family, Some(ENGINE_FRAMES), part.seconds)
}

/// Whether the error `e` is a pause and no failure: the person's own, or the engine was stopped
/// under it (their Stop, quitting, an update). An engine that gave way to a chat model or a
/// Studio job once too often is a failure, so the book says why it does not go on.
fn paused_by(e: &AppError, cancel: &CancellationToken) -> bool {
    cancel.is_cancelled()
        || (e.code == errors::CANCELLED && e.details == errors::why::ENGINE_STOPPED)
}

/// The seed every piece of book `id` is spoken with: made from its id, so a resumed book goes on
/// in the same delivery.
fn book_seed(id: &str) -> i64 {
    // FNV-1a, which stays the same from one version of the app to the next.
    let hash = id.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    i64::from(hash % i32::MAX.unsigned_abs()) + 1
}

/// Pronunciation rules ready to use, the longest `from` first so multi-word or longer names win
/// over substrings.
struct Pronouncer(Vec<(regex::Regex, String)>);

impl Pronouncer {
    fn new(rules: &[PronunciationRule]) -> Self {
        let mut active: Vec<(&str, &str)> = rules
            .iter()
            .map(|r| (r.from.trim(), r.to.trim()))
            .filter(|(from, to)| !from.is_empty() && !to.is_empty())
            .collect();
        active.sort_by_key(|a| std::cmp::Reverse(a.0.chars().count()));
        Self(
            active
                .into_iter()
                .filter_map(|(from, to)| Some((whole_word_ci(from)?, to.to_owned())))
                .collect(),
        )
    }

    fn apply(&self, text: &str) -> String {
        let mut current = text.to_owned();
        for (from, to) in &self.0 {
            // As written: a "$" in it is no group of the pattern.
            if let std::borrow::Cow::Owned(said) =
                from.replace_all(&current, regex::NoExpand(to.as_str()))
            {
                current = said;
            }
        }
        current
    }
}

/// `needle` as a whole word in any case. A word boundary is asked for only at an end of it that
/// is part of a word: after "Dr." or "C#" there is none before a space.
fn whole_word_ci(needle: &str) -> Option<regex::Regex> {
    let in_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let edge = |word: bool| if word { r"\b" } else { "" };
    let (start, end) = (
        edge(in_word(needle.chars().next())),
        edge(in_word(needle.chars().next_back())),
    );
    regex::Regex::new(&format!("(?i){start}{}{end}", regex::escape(needle))).ok()
}

/// What is spoken of a chapter's `text`, part by part. It is split before the rules are applied,
/// so a rule changes only the parts its word is in.
fn chapter_parts(text: &str, rules: &Pronouncer) -> Vec<String> {
    split_chapter_parts(text)
        .iter()
        .map(|part| rules.apply(part))
        // A rule may leave nothing to say.
        .filter(|part| part.chars().any(char::is_alphanumeric))
        .collect()
}

/// The rows of a chapter's parts not spoken yet.
fn part_rows(chapter_id: &str, texts: Vec<String>) -> Vec<VoiceBookPartRow> {
    texts
        .into_iter()
        .enumerate()
        .map(|(idx, text)| VoiceBookPartRow {
            id: uuid::Uuid::new_v4().to_string(),
            chapter_id: chapter_id.to_owned(),
            idx: idx as u32,
            text,
            state: PartState::Pending,
            file: None,
            seconds: 0.0,
        })
        .collect()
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

/// Splits a chapter body into <= [`MAX_PART_CHARS`] chunks on sentence/paragraph boundaries. A
/// chunk whose end is a paragraph's, with more after it, ends in [`PARAGRAPH_END`].
pub fn split_chapter_parts(text: &str) -> Vec<String> {
    let gap = PARAGRAPH_END.len();
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut cur_chars = 0usize;
    // Whether a paragraph ended with the piece before.
    let mut paragraph_ended = false;
    for piece in voice::text::split(text, &[]).pieces {
        let p = piece.text.trim();
        if p.is_empty() {
            continue;
        }
        let plen = p.chars().count();
        if !cur.is_empty() {
            let full = cur_chars + gap + plen + gap > MAX_PART_CHARS;
            if paragraph_ended {
                cur.push_str(PARAGRAPH_END);
            } else if !full {
                cur.push(' ');
            }
            cur_chars += gap;
            if full {
                parts.push(std::mem::take(&mut cur));
                cur_chars = 0;
            }
        }
        cur.push_str(p);
        cur_chars += plen;
        paragraph_ended = piece.ends_paragraph;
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
        let out = say("dr. chen uses sql and SQLite, not MySQL or sqls.", &rules);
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

    fn rule(from: &str, to: &str) -> PronunciationRule {
        PronunciationRule {
            from: from.into(),
            to: to.into(),
        }
    }

    fn say(text: &str, rules: &[PronunciationRule]) -> String {
        Pronouncer::new(rules).apply(text)
    }

    #[test]
    fn a_rule_may_start_or_end_with_a_mark_and_is_said_as_written() {
        let rules = [
            rule("Dr.", "Doctor"),
            rule("e.g.", "for example"),
            rule("C++", "see plus plus"),
            rule("C#", "see sharp"),
            rule(".NET", "dot net"),
        ];
        assert_eq!(
            say("Dr. Chen knows C++, C# and .NET, e.g. well.", &rules),
            "Doctor Chen knows see plus plus, see sharp and dot net, for example well."
        );
        // Still whole words at an end that is a letter.
        assert_eq!(say("MDr. C#", &[rule("Dr.", "Doctor")]), "MDr. C#");
        // "$" names no group of a pattern.
        assert_eq!(
            say(
                "The fee, on the ticker.",
                &[rule("fee", "$5 fee"), rule("ticker", "$AAPL ticker")]
            ),
            "The $5 fee, on the $AAPL ticker."
        );
    }

    #[test]
    fn a_paragraph_break_stays_after_the_paragraphs_last_sentence() {
        assert_eq!(
            split_chapter_parts("A one. A two.\n\nB one. B two."),
            ["A one. A two.\n\nB one. B two."]
        );
        // Paragraphs of 100 sentences of 14 characters: a part ends a paragraph or cuts it.
        let paragraph = "Hello world 1. ".repeat(100);
        let text = [paragraph.trim(); 3].join("\n\n");
        let parts = split_chapter_parts(&text);
        assert!(parts.iter().all(|p| p.chars().count() <= MAX_PART_CHARS));
        assert!(!parts[0].ends_with(PARAGRAPH_END), "cut in a paragraph");
        assert!(!parts.last().unwrap().ends_with(PARAGRAPH_END));
        let exact = "Hello world 1. ".repeat(125);
        let parts = split_chapter_parts(&format!("{exact}\n\n{exact}"));
        assert!(parts[0].ends_with(PARAGRAPH_END), "a paragraph ends here");
        assert!(parts[0].chars().count() <= MAX_PART_CHARS);
    }

    // ---- reading a book with a fake engine -------------------------------------------------

    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::sync::Notify;

    use super::super::clips::tests::{Answer, Setup, setup, soon};
    use super::super::dto::VoiceBookChapterPatch;

    /// Tells nobody.
    struct NoSink;

    impl BookSink for NoSink {
        fn book(&self, _book: &VoiceBook) {}
        fn finished(&self) {}
    }

    fn books_with(s: &Setup, speaker: Arc<dyn Speaker>) -> Arc<Books> {
        Books::new(BookDeps {
            store: s.store.clone(),
            speaker,
            sink: Arc::new(NoSink),
            default_folder: s.folder(),
            app_exe: PathBuf::new(),
        })
    }

    /// Book `id`, read with `model`, with a chapter of each of `texts` (named `<id>-0`, …).
    async fn add_book(s: &Setup, id: &str, model: &str, texts: &[&str]) {
        let now = "2026-12-20T12:00:00Z".to_owned();
        let model = s.store.voice_model(model).await.unwrap().unwrap();
        let (voice_label, voice_ids_json) = spoken_meta(&SpokenIn::Default, &model);
        let book = VoiceBookRow {
            id: id.into(),
            title: "A book".into(),
            source_name: "book.txt".into(),
            model_id: Some(model.id),
            model_name: model.name,
            voice_label,
            voice_ids_json,
            pronunciations_json: "[]".into(),
            state: BookState::Draft,
            rate: 0,
            error_json: None,
            created_at: now.clone(),
            updated_at: now,
        };
        let chapters = texts
            .iter()
            .enumerate()
            .map(|(idx, text)| VoiceBookChapterRow {
                id: format!("{id}-{idx}"),
                book_id: id.into(),
                idx: idx as u32,
                title: format!("Chapter {idx}"),
                text: (*text).to_owned(),
                skipped: false,
                state: ChapterState::Pending,
                file: None,
                seconds: 0.0,
            })
            .collect();
        s.store.create_voice_book(book, chapters).await.unwrap();
    }

    /// Book `id` once its run has ended.
    async fn ended(books: &Books, id: &str) -> VoiceBookFull {
        soon(async {
            loop {
                let run = books.active().running.as_ref().map(|r| r.ended.clone());
                match run {
                    Some(mut run) => drop(run.changed().await),
                    None => return books.full(id).await.unwrap(),
                }
            }
        })
        .await
    }

    fn patch() -> VoiceBookUpdatePatch {
        VoiceBookUpdatePatch::default()
    }

    fn with_rule(from: &str, to: &str) -> VoiceBookUpdatePatch {
        VoiceBookUpdatePatch {
            pronunciations: Some(vec![VoiceBookPronunciation {
                from: from.into(),
                to: to.into(),
            }]),
            ..patch()
        }
    }

    /// About 1,900 characters: with another like it, two parts.
    fn long(word: &str) -> String {
        format!("{word} went on to the next town. ").repeat(65)
    }

    #[tokio::test]
    async fn a_part_is_spoken_in_pieces_the_engine_does_not_cut_short() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "chatterbox", &["One.\n\nTwo.", &long("Ana")]).await;
        books.start("b1").await.unwrap();
        let full = ended(&books, "b1").await;
        assert_eq!(full.book.state, BookState::Done);

        let asked = s.speaker.asked();
        assert_eq!(asked.len(), 2 + 65);
        for (_, request) in &asked {
            assert!(request.input.chars().count() <= voice::text::MAX_PIECE_CHARS);
            assert!(request.n_predict.is_some(), "else it ends at 512 frames");
            assert_eq!(request.seed, asked[0].1.seed, "one delivery all through");
            assert!(request.seed.is_some());
        }
        // The first chapter: two pieces of half a second, a paragraph's pause between them.
        let file = s.folder().join(full.chapters[0].file.as_ref().unwrap());
        let sound = voice::wav::parse(&std::fs::read(file).unwrap()).unwrap();
        let seconds = sound.samples.len() as f64 / f64::from(sound.rate);
        assert!(
            (seconds - (1.0 + f64::from(PARAGRAPH_GAP))).abs() < 0.01,
            "{seconds}"
        );
    }

    #[test]
    fn a_books_seed_is_its_own_and_stays_the_same() {
        assert_eq!(book_seed("b1"), book_seed("b1"));
        assert_ne!(book_seed("b1"), book_seed("b2"));
        assert!((1..=i64::from(i32::MAX)).contains(&book_seed("")));
    }

    #[test]
    fn a_part_an_earlier_version_had_cut_is_spoken_again() {
        let part = |text: &str, seconds| VoiceBookPartRow {
            state: PartState::Done,
            seconds,
            ..part_rows("c", vec![text.to_owned()]).remove(0)
        };
        assert!(cut_by_the_engine(&part(&long("Ana"), 20.6), "chatterbox"));
        assert!(!cut_by_the_engine(&part(&long("Ana"), 130.0), "chatterbox"));
        assert!(!cut_by_the_engine(&part("Short.", 20.6), "chatterbox"));
        assert!(!cut_by_the_engine(&part(&long("Ana"), 20.6), "kokoro"));
    }

    /// Such a part in a finished chapter too: most of the chapter is missing.
    #[tokio::test]
    async fn a_finished_chapter_an_earlier_version_had_cut_is_read_again() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "chatterbox", &["One.", &long("Ana")]).await;
        books.start("b1").await.unwrap();
        let full = ended(&books, "b1").await;
        let part = full.parts.iter().find(|p| p.chapter_id == "b1-1").unwrap();
        s.store
            .update_voice_book_part_state(part.id.clone(), PartState::Done, part.file.clone(), 20.6)
            .await
            .unwrap();
        let read = s.speaker.inputs().len();
        books.start("b1").await.unwrap();
        let full = ended(&books, "b1").await;
        assert_eq!(full.book.state, BookState::Done);
        assert_eq!(full.chapters[1].state, ChapterState::Done);
        let pieces = voice::text::split(&part.text, &[]).pieces.len();
        assert_eq!(s.speaker.inputs().len() - read, pieces, "and nothing else");
    }

    #[tokio::test]
    async fn an_engine_that_gives_way_is_asked_again_and_too_often_is_said() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "kokoro", &["One. Two."]).await;
        s.speaker.answer([Answer::GaveWay]);
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
        assert_eq!(s.speaker.inputs(), ["One.", "One.", "Two."]);

        add_book(&s, "b2", "kokoro", &["One."]).await;
        s.speaker.answer((0..4).map(|_| Answer::GaveWay));
        books.start("b2").await.unwrap();
        let full = ended(&books, "b2").await;
        assert_eq!(full.book.state, BookState::Failed);
        assert!(full.book.error_json.is_some());

        // The person's own Stop, or quitting, is a pause.
        s.speaker
            .answer([Answer::Fail(errors::cancelled(errors::why::ENGINE_STOPPED))]);
        books.start("b2").await.unwrap();
        assert_eq!(ended(&books, "b2").await.book.state, BookState::Paused);
        books.start("b2").await.unwrap();
        assert_eq!(ended(&books, "b2").await.book.state, BookState::Done);
    }

    /// An engine that is busy with another model until `free` is told, and speaks at `rate`; a
    /// request goes on until `finish` is told when `slow` is set, whatever its cancel says.
    #[derive(Default)]
    struct Busy {
        rate: AtomicU32,
        waits: bool,
        slow: AtomicU32,
        finish: Notify,
        spoken: AtomicU32,
    }

    #[async_trait::async_trait]
    impl Speaker for Busy {
        async fn speak(
            &self,
            _model: &store::VoiceModelRow,
            _request: runtime::llama::tts::TtsRequest,
            cancel: CancellationToken,
        ) -> AppResult<Vec<u8>> {
            self.spoken.fetch_add(1, Ordering::SeqCst);
            if self.slow.load(Ordering::SeqCst) == 1 {
                self.finish.notified().await;
                if cancel.is_cancelled() {
                    return Err(errors::cancelled(errors::why::BY_REQUEST));
                }
            }
            Ok(voice::wav::write(&voice::wav::Pcm {
                rate: self.rate.load(Ordering::SeqCst),
                samples: vec![1; 1000],
            }))
        }

        async fn hold(
            &self,
            _model_id: &str,
            _kind: RunKind,
        ) -> AppResult<Option<super::super::engine::RunHeld>> {
            if self.waits {
                std::future::pending::<()>().await;
            }
            Ok(None)
        }
    }

    #[tokio::test]
    async fn resume_right_after_pause_waits_for_the_old_run_and_then_reads_on() {
        let s = setup().await;
        let busy = Arc::new(Busy {
            rate: AtomicU32::new(24_000),
            slow: AtomicU32::new(1),
            ..Busy::default()
        });
        let books = books_with(&s, busy.clone());
        add_book(&s, "b1", "kokoro", &["One."]).await;
        books.start("b1").await.unwrap();
        soon(async {
            while busy.spoken.load(Ordering::SeqCst) == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await;
        let pause = {
            let books = books.clone();
            tokio::spawn(async move { books.pause("b1").await })
        };
        while !books
            .active()
            .running
            .as_ref()
            .unwrap()
            .cancel
            .is_cancelled()
        {
            tokio::task::yield_now().await;
        }
        let resume = {
            let books = books.clone();
            tokio::spawn(async move { books.start("b1").await })
        };
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert!(!resume.is_finished(), "the old run has not ended");
        busy.finish.notify_one();
        assert_eq!(
            soon(resume).await.unwrap().unwrap().state,
            VoiceBookState::Working
        );
        soon(pause).await.unwrap().unwrap();
        // The new run is still at it: the pause of the old one did not write over its state.
        let now = books.full("b1").await.unwrap();
        assert_eq!(now.book.state, BookState::Working);
        busy.slow.store(0, Ordering::SeqCst);
        busy.finish.notify_one();
        let full = ended(&books, "b1").await;
        assert_eq!(full.book.state, BookState::Done);
    }

    #[tokio::test]
    async fn a_book_that_waits_for_the_engine_is_paused_at_once() {
        let s = setup().await;
        let books = books_with(
            &s,
            Arc::new(Busy {
                waits: true,
                ..Busy::default()
            }),
        );
        add_book(&s, "b1", "kokoro", &["One."]).await;
        books.start("b1").await.unwrap();
        let paused = soon(books.pause("b1")).await.unwrap();
        assert_eq!(paused.state, VoiceBookState::Paused);
    }

    #[tokio::test]
    async fn a_start_that_fails_leaves_the_place_to_the_next_book() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        assert_eq!(books.start("gone").await.unwrap_err().code, "not_found");
        add_book(&s, "b1", "kokoro", &["One."]).await;
        s.speaker.answer([Answer::Panic]);
        books.start("b1").await.unwrap();
        ended(&books, "b1").await;
        // A fault in the app while it was read: a pause, and it goes on.
        books.pause("b1").await.unwrap();
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
    }

    #[tokio::test]
    async fn a_new_rule_is_heard_in_what_was_read_and_what_was_not() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        // Chapter 0: "Ana" in its later parts only. Chapter 1: not in it. Chapter 2: skipped.
        let first = format!("{}{}", long("Bo").repeat(2), long("Ana"));
        add_book(&s, "b1", "kokoro", &[&first, "Bo left.", "Ana left."]).await;
        s.store
            .update_voice_book_chapter_edit(
                "b1-2".into(),
                "Skipped".into(),
                "Ana left.".into(),
                true,
            )
            .await
            .unwrap();
        books.start("b1").await.unwrap();
        let before = ended(&books, "b1").await;
        assert_eq!(before.book.state, BookState::Done);
        let read = s.speaker.inputs().len();

        books.update("b1", with_rule("Ana", "Anna")).await.unwrap();
        let after = books.full("b1").await.unwrap();
        assert_eq!(after.chapters[0].state, ChapterState::Pending);
        assert_eq!(after.chapters[1], before.chapters[1], "nothing new in it");
        let of = |full: &VoiceBookFull, id: &str| -> Vec<VoiceBookPartRow> {
            let parts = full.parts.iter().filter(|p| p.chapter_id == id);
            parts.cloned().collect()
        };
        let (old, new) = (of(&before, "b1-0"), of(&after, "b1-0"));
        assert_eq!(new.len(), old.len());
        assert_eq!(new[0], old[0], "its words are the same: its sound is kept");
        let last = new.last().unwrap();
        assert_eq!(last.state, PartState::Pending);
        assert!(last.text.contains("Anna went") && !last.text.contains("Ana "));

        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
        let again = s.speaker.inputs().split_off(read);
        assert!(!again.is_empty() && again.len() < read);
        assert!(again.iter().any(|t| t.starts_with("Anna went")));
        assert!(again.iter().all(|t| !t.contains("Ana ")));

        // The same rules again, and a new title, change nothing.
        let same = VoiceBookUpdatePatch {
            title: Some("New".into()),
            ..with_rule("Ana", "Anna")
        };
        let kept = books.full("b1").await.unwrap();
        books.update("b1", same).await.unwrap();
        let now = books.full("b1").await.unwrap();
        assert_eq!((now.chapters, now.parts), (kept.chapters, kept.parts));
    }

    #[tokio::test]
    async fn another_model_starts_the_unfinished_chapter_again_and_its_rate_is_the_files() {
        let s = setup().await;
        let busy = Arc::new(Busy {
            rate: AtomicU32::new(32_000),
            ..Busy::default()
        });
        let books = books_with(&s, busy.clone());
        add_book(&s, "b1", "soprano", &["One.", &long("Ana").repeat(2)]).await;
        // Chapter 0 done, chapter 1 stopped with one of its parts spoken.
        books.start("b1").await.unwrap();
        let mut full = ended(&books, "b1").await;
        let half = full.chapters.remove(1);
        s.store
            .update_voice_book_chapter_state(half.id, ChapterState::Working, None, 0.0)
            .await
            .unwrap();
        let last = full.parts.pop().unwrap();
        s.store
            .update_voice_book_part_state(last.id, PartState::Pending, None, 0.0)
            .await
            .unwrap();

        busy.rate.store(22_050, Ordering::SeqCst);
        let kokoro = VoiceBookUpdatePatch {
            model_id: Some("kokoro".into()),
            ..patch()
        };
        books.update("b1", kokoro).await.unwrap();
        let changed = books.full("b1").await.unwrap();
        assert_eq!(changed.chapters[0], full.chapters[0], "finished: it stays");
        assert!(changed.parts.is_empty());
        books.start("b1").await.unwrap();
        let done = ended(&books, "b1").await;
        assert_eq!(
            done.book.state,
            BookState::Done,
            "{:?}",
            done.book.error_json
        );
        let rate = |chapter: usize| {
            let file = s
                .folder()
                .join(done.chapters[chapter].file.as_ref().unwrap());
            voice::wav::parse(&std::fs::read(file).unwrap())
                .unwrap()
                .rate
        };
        assert_eq!((rate(0), rate(1)), (32_000, 22_050));
    }

    /// Two voices in one chapter, as an earlier version could leave them, failed every resume.
    #[tokio::test]
    async fn parts_that_do_not_join_are_spoken_again_at_the_next_resume() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "kokoro", &["One."]).await;
        let rel = "books/b1/parts/b1-0/0000.wav";
        std::fs::create_dir_all(s.folder().join("books/b1/parts/b1-0")).unwrap();
        std::fs::write(
            s.folder().join(rel),
            voice::wav::write(&voice::wav::Pcm {
                rate: 32_000,
                samples: vec![1; 100],
            }),
        )
        .unwrap();
        let mut parts = part_rows("b1-0", vec!["One.".into(), "Two.".into()]);
        parts[0].state = PartState::Done;
        parts[0].file = Some(rel.into());
        s.store
            .replace_voice_book_parts("b1-0".into(), parts)
            .await
            .unwrap();
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Failed);
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
    }

    #[tokio::test]
    async fn a_voice_folder_that_is_not_there_is_said_and_never_made_again() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "kokoro", &["One."]).await;
        let gone = s.scratch.path().join("drive").join("Voice");
        std::fs::create_dir_all(&gone).unwrap();
        let mut prefs = prefs::load(&s.store).await;
        prefs.folder = Some(gone.to_string_lossy().into_owned());
        prefs::save(&s.store, &prefs).await.unwrap();
        std::fs::remove_dir_all(s.scratch.path().join("drive")).unwrap();
        let err = books.start("b1").await.unwrap_err();
        assert_eq!(err.code, errors::FOLDER_MISSING);
        assert!(!s.scratch.path().join("drive").exists());
        assert_eq!(books.full("b1").await.unwrap().book.state, BookState::Draft);
        assert!(s.speaker.inputs().is_empty());

        // Connected again: it reads.
        std::fs::create_dir_all(&gone).unwrap();
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
        assert!(gone.join("books/b1/chapter-001.wav").is_file());
    }

    /// After a restore on another computer the rows say done and the files are not there.
    #[tokio::test]
    async fn a_finished_chapter_whose_file_is_gone_is_read_again() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        for id in ["b1", "b2"] {
            add_book(&s, id, "kokoro", &["One.", "Two."]).await;
            books.start(id).await.unwrap();
            assert_eq!(ended(&books, id).await.book.state, BookState::Done);
        }
        assert_eq!(books.drop_lost_chapters().await.unwrap(), 0);

        // The drive with the Voice folder is not connected: nothing is said about its files.
        let mut prefs = prefs::load(&s.store).await;
        let gone = s.scratch.path().join("gone");
        std::fs::create_dir(&gone).unwrap();
        prefs.folder = Some(gone.to_string_lossy().into_owned());
        prefs::save(&s.store, &prefs).await.unwrap();
        std::fs::remove_dir(&gone).unwrap();
        assert_eq!(books.drop_lost_chapters().await.unwrap(), 0);
        prefs.folder = None;
        prefs::save(&s.store, &prefs).await.unwrap();

        std::fs::remove_file(s.folder().join("books/b1/chapter-002.wav")).unwrap();
        assert_eq!(books.drop_lost_chapters().await.unwrap(), 1);
        let full = books.full("b1").await.unwrap();
        assert_eq!(full.book.state, BookState::Paused);
        assert_eq!(full.chapters[0].state, ChapterState::Done);
        assert_eq!(full.chapters[1].state, ChapterState::Pending);
        assert_eq!(books.full("b2").await.unwrap().book.state, BookState::Done);

        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
        assert!(s.folder().join("books/b1/chapter-002.wav").is_file());
    }

    /// Deleted while the app runs: the next start of it is not waited for.
    #[tokio::test]
    async fn resuming_a_finished_book_makes_a_chapter_whose_file_is_gone_again() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "kokoro", &["One.", "Two."]).await;
        books.start("b1").await.unwrap();
        ended(&books, "b1").await;
        let read = s.speaker.inputs().len();
        let file = s.folder().join("books/b1/chapter-002.wav");
        std::fs::remove_file(&file).unwrap();
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
        assert!(file.is_file());
        assert_eq!(s.speaker.inputs().len(), read, "its parts are still there");
    }

    #[tokio::test]
    async fn exporting_a_chapter_whose_file_is_gone_lets_the_book_be_resumed() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "kokoro", &["One.", "Two."]).await;
        books.start("b1").await.unwrap();
        ended(&books, "b1").await;
        let out = tempfile::tempdir().unwrap();
        std::fs::remove_file(s.folder().join("books/b1/chapter-002.wav")).unwrap();

        let err = books.export("b1", out.path(), &[]).await.unwrap_err();
        assert_eq!(err.details, "chapter wav missing");
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
        let full = books.full("b1").await.unwrap();
        assert_eq!(full.book.state, BookState::Paused);
        assert_eq!(full.chapters[0].state, ChapterState::Done);
        assert_eq!(full.chapters[1].state, ChapterState::Pending);

        books.start("b1").await.unwrap();
        ended(&books, "b1").await;
        assert_eq!(books.export("b1", out.path(), &[]).await.unwrap(), 2);

        // The drive with the Voice folder is not connected: that is said, and no chapter is lost.
        let gone = s.scratch.path().join("gone");
        std::fs::create_dir(&gone).unwrap();
        let mut prefs = prefs::load(&s.store).await;
        prefs.folder = Some(gone.to_string_lossy().into_owned());
        prefs::save(&s.store, &prefs).await.unwrap();
        std::fs::remove_dir(&gone).unwrap();
        let err = books.export("b1", out.path(), &[]).await.unwrap_err();
        assert_eq!(err.code, errors::FOLDER_MISSING);
        assert_eq!(books.full("b1").await.unwrap().book.state, BookState::Done);
    }

    /// Saves `folder` as the Voice folder (`None`: the default one).
    async fn use_folder(s: &Setup, folder: Option<&Path>) {
        let mut prefs = prefs::load(&s.store).await;
        prefs.folder = folder.map(|f| f.to_string_lossy().into_owned());
        prefs::save(&s.store, &prefs).await.unwrap();
    }

    /// The setting moves no file, and says they work again once it is changed back.
    #[tokio::test]
    async fn changing_the_voice_folder_back_brings_the_finished_chapters_back() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        for id in ["b1", "b2"] {
            add_book(&s, id, "kokoro", &["One.", "Two."]).await;
            books.start(id).await.unwrap();
            ended(&books, id).await;
        }
        let before = books.full("b1").await.unwrap();
        let other = s.scratch.path().join("other");
        std::fs::create_dir(&other).unwrap();
        let out = tempfile::tempdir().unwrap();

        // Lost at a start of the app, or at an export.
        use_folder(&s, Some(&other)).await;
        books.export("b2", out.path(), &[]).await.unwrap_err();
        assert_eq!(books.drop_lost_chapters().await.unwrap(), 2);
        for id in ["b1", "b2"] {
            let full = books.full(id).await.unwrap();
            assert_eq!(full.book.state, BookState::Paused);
            assert!(
                full.chapters
                    .iter()
                    .all(|c| c.state == ChapterState::Pending)
            );
        }
        assert_eq!(books.find_lost_chapters().await.unwrap(), 0);
        // Another voice leaves a finished chapter its sound, and new words do not.
        let soprano = VoiceBookUpdatePatch {
            model_id: Some("soprano".into()),
            ..patch()
        };
        books.update("b1", soprano).await.unwrap();
        let changed = VoiceBookUpdatePatch {
            chapters: Some(vec![VoiceBookChapterPatch {
                id: "b2-1".into(),
                title: None,
                skipped: None,
                text: Some("Three.".into()),
            }]),
            ..patch()
        };
        books.update("b2", changed).await.unwrap();

        use_folder(&s, None).await;
        assert_eq!(books.find_lost_chapters().await.unwrap(), 3);
        let after = books.full("b1").await.unwrap();
        assert_eq!(after.book.state, BookState::Done);
        assert_eq!(after.chapters, before.chapters);
        assert_eq!(books.export("b1", out.path(), &[]).await.unwrap(), 2);
        let full = books.full("b2").await.unwrap();
        assert_eq!(full.book.state, BookState::Paused);
        assert_eq!(full.chapters[0].state, ChapterState::Done);
        assert_eq!(full.chapters[1].state, ChapterState::Pending);
        assert_eq!(books.drop_lost_chapters().await.unwrap(), 0);
    }

    /// Read again in the other folder, but stopped before its first chapter was made there.
    #[tokio::test]
    async fn a_chapter_not_made_yet_in_the_new_folder_still_names_its_file_in_the_old_one() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "kokoro", &["One.", "Two."]).await;
        books.start("b1").await.unwrap();
        let before = ended(&books, "b1").await;
        let other = s.scratch.path().join("other");
        std::fs::create_dir(&other).unwrap();
        use_folder(&s, Some(&other)).await;
        books.drop_lost_chapters().await.unwrap();
        s.speaker
            .answer([Answer::Fail(errors::sound_unreadable("test"))]);
        books
            .update(
                "b1",
                VoiceBookUpdatePatch {
                    model_id: Some("soprano".into()),
                    ..patch()
                },
            )
            .await
            .unwrap();
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Failed);

        use_folder(&s, None).await;
        // A run that starts before the files were looked for finds them as well.
        books.start("b1").await.unwrap();
        let after = ended(&books, "b1").await;
        assert_eq!(after.book.state, BookState::Done);
        assert_eq!(after.chapters, before.chapters);

        // In the other folder it is made anew.
        use_folder(&s, Some(&other)).await;
        books.drop_lost_chapters().await.unwrap();
        books.start("b1").await.unwrap();
        assert_eq!(ended(&books, "b1").await.book.state, BookState::Done);
        assert!(other.join("books/b1/chapter-002.wav").is_file());
    }

    #[tokio::test]
    async fn a_file_outside_the_voice_folder_is_never_a_books() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        add_book(&s, "b1", "kokoro", &["One."]).await;
        let outside = s.scratch.path().join("private.txt");
        std::fs::write(&outside, "private").unwrap();
        let out = tempfile::tempdir().unwrap();
        for file in [
            "../private.txt".into(),
            outside.to_string_lossy().into_owned(),
        ] {
            s.store
                .update_voice_book_chapter_state("b1-0".into(), ChapterState::Done, Some(file), 1.0)
                .await
                .unwrap();
            books.export("b1", out.path(), &[]).await.unwrap_err();
            assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
            let full = books.full("b1").await.unwrap();
            assert_eq!(full.chapters[0].state, ChapterState::Pending);
        }
    }

    #[tokio::test]
    async fn deleting_removes_the_books_own_folder_and_nothing_for_an_unknown_id() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        let id = "3f0c1a52-6d0e-4b57-9a53-0c1f5a1f7e10";
        add_book(&s, id, "kokoro", &["One."]).await;
        books.start(id).await.unwrap();
        ended(&books, id).await;
        books.delete("..").await.unwrap();
        assert!(s.folder().join("voices").is_dir());
        let own = s.folder().join(BOOKS_FOLDER).join(id);
        assert!(own.is_dir());
        books.delete(id).await.unwrap();
        assert!(!own.exists());
    }

    /// A database an earlier version restored may hold any id.
    #[tokio::test]
    async fn deleting_a_book_whose_id_is_a_path_removes_only_its_row() {
        let s = setup().await;
        let books = books_with(&s, s.speaker.clone());
        let documents = s.scratch.path().join("documents");
        std::fs::create_dir_all(&documents).unwrap();
        std::fs::create_dir_all(s.folder().join(BOOKS_FOLDER)).unwrap();
        for id in ["../voices", &documents.to_string_lossy()] {
            add_book(&s, id, "kokoro", &["One."]).await;
            books.delete(id).await.unwrap();
            assert!(books.full(id).await.is_err(), "its row is gone");
        }
        assert!(s.folder().join("voices").is_dir());
        assert!(documents.is_dir());
    }
}
