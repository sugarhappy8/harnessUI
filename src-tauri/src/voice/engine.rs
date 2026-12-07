//! The voice engine: Voice's own `llama-server`, a second managed child beside the chat
//! model's (`docs/dev/0.3.0/voice-design.md` 6.2). It is started through
//! `runtime::llama::server::start` like the chat model's, so the spawn helper, the loopback
//! port, the per-launch key, the health wait and the process group or Job Object apply
//! unchanged; it is never part of the chat's one model slot, and its process has its own slot
//! in the crash registry (`children::track_voice`).
//!
//! - **One server, one model.** [`VoiceEngine::ensure`] starts the server for a model, or
//!   reuses the one that runs. Another model stops it and starts the other. After a start the
//!   server is asked whether its model speaks ([`Servers::speech_info`]); one that does not is
//!   stopped and refused in its own words.
//! - **Where it runs** ([`place`]). Voice never takes memory from the chat or from Studio:
//!   before a start the card is read with the chat model counted ([`Card::now`]), and the
//!   model goes on the card only when three times its two files' size, plus 512 MiB, fits
//!   ([`card_need`]). Otherwise, while Studio works, and when the person chose so, it runs on
//!   the processor, with the reason for the webview's one line ([`ProcessorNote`]). A start
//!   that fails on the card is tried once more on the processor.
//! - **Giving way** ([`VoiceEngine::stop_if_on_card`]). A chat model's load and a Studio job
//!   on this computer stop an engine that is on the card, before they read it. The engine
//!   starts again at its next use, placed afresh. A start in progress is given up, not waited
//!   for, so nothing waits for Voice longer than a stop takes. A start that was still reading
//!   the card when they came reads it again, so it never goes by a card that was free before.
//! - **One request at a time** ([`VoiceEngine::speak`]), in the order they came. A request
//!   that runs when the engine is stopped, or gives way, ends as `voice_cancelled`; so do the
//!   requests that waited when the engine was stopped. Those that waited when it gave way are
//!   spoken by the engine started afresh.
//! - **A clip's pieces with one model** ([`VoiceEngine::run`], Task RW1). A clip and a read
//!   aloud each hold the engine for their model while their pieces are made. Work for the same
//!   model goes between them, as one request at a time does; work for another model waits
//!   until every run of the model held has ended, so the engine loads each model once, not once
//!   a piece. A read aloud waits for at most the clip being made: the model of a read aloud's
//!   run is kept for [`READ_ALOUD_KEEPS`] after it, for the reply's next part, before a clip
//!   of another model may take the engine. While a read aloud waits behind a clip, the status
//!   says so (`behind_clip`).
//! - **Idle stop.** While a server runs, one task watches it ([`watch_server`]): every
//!   [`IDLE_CHECK_EVERY`] it compares the injected clock with the last use and stops the
//!   server after the minutes in Voice's settings (0: never). There is no timer per request,
//!   and a request that runs or waits is never cut off.
//! - **A crash.** The same task sees the process end. While idle, the status goes to stopped
//!   and the next use starts it again. During a request, the engine is started again once and
//!   the request asked again; a second end fails the request with the engine's own last lines.
//! - **The status** ([`VoiceEngine::status`]) is sent as the `voice-engine` event on every
//!   change, and only on a change.
//! - **Privacy.** Nothing here logs or returns the text to speak, a voice's name or a path:
//!   log lines name the model by id, and the engine's last lines name the model's two files
//!   by file name only ([`without_paths`]). The pinned server's own lines hold no request
//!   text (checked by hand against b12774 with its default log level).
//!
//! What the engine asks of the app is behind traits ([`EngineDeps`]), so its tests use fakes
//! (`engine_tests.rs`); [`app_deps`] is the app's own.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use models::fit::Target;
use runtime::llama::server::Candidate;
use runtime::llama::tts::{SpeechInfo, TtsError, TtsRequest};
use runtime::{BackendKind, FineLaunch, GpuUse, LaunchConfig, RunningServer, StartSpec};
use store::{VoiceFile, VoiceModelRow};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Notify, watch};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::dto::{EngineState, ProcessorNote, VoiceEngineStatus};
use super::errors;
use super::prefs::{DEFAULT_KEEP_LOADED_MINUTES, RunOn, VoicePrefs};
use crate::error::{AppError, AppResult};
use crate::gpu_lease::GpuLease;
use crate::runtime_manager::StudioGate;
use crate::state::AppState;
use crate::studio::deps::{AppHardware, LocalHardware};

/// The event that carries the engine's status to the main window, on every change.
pub const ENGINE_EVENT: &str = "voice-engine";

/// How often a running engine is checked against its last use.
pub const IDLE_CHECK_EVERY: Duration = Duration::from_secs(10);

/// How long one request for speech may take at least: ten minutes, to which
/// [`speak_timeout`] adds time for the length of its text.
const SPEAK_TIMEOUT: Duration = Duration::from_secs(600);

/// Characters a second of speech, roughly, for how long a text takes to say.
pub const CHARS_PER_SECOND: f64 = 12.0;

/// The longest a text of `chars` characters (`char`s) may take to say, in seconds: two and a
/// half times its estimate (`chars` / [`CHARS_PER_SECOND`]), plus 5 seconds. A slow reader, a
/// pause or a number read out in words fits; a model that does not stop does not.
pub fn longest_seconds(chars: usize) -> f64 {
    chars as f64 / CHARS_PER_SECOND * 2.5 + 5.0
}

/// How long `request` may take: [`SPEAK_TIMEOUT`], plus a minute for each second its text
/// may take to say ([`longest_seconds`]). With the pinned server, cloning on a busy processor
/// of 4 cores was 20 to 50 times slower than real time, and a reference clip of 10 seconds
/// took up to 50 seconds before the first frame; a piece of 300 characters gets 77 minutes.
/// It is a backstop: Cancel and a stop of the engine end a request at once.
fn speak_timeout(request: &TtsRequest) -> Duration {
    SPEAK_TIMEOUT + Duration::from_secs_f64(60.0 * longest_seconds(request.input.chars().count()))
}

/// The most a stop is waited for (the server gets three seconds to end by itself before its
/// process tree is killed). Past it the caller goes on: nothing waits for Voice longer.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// After an answer broke off: how long the engine's end is waited for before the failure
/// counts as the request's own (the watcher reads the process's last output first).
const DEATH_WAIT: Duration = Duration::from_secs(5);

/// How long the model of a read aloud's run is kept after it for the reply's next part, which
/// the webview asks for as soon as this one is back, before a clip of another model may take
/// the engine (Task RW1).
pub const READ_ALOUD_KEEPS: Duration = Duration::from_secs(5);

/// How many times the size of its two files a running voice model is counted as. Measured
/// with the pinned server on the processor, after a few requests: Qwen3-TTS (1.48 GB of
/// files) used 4.3 to 4.8 GB, and Chatterbox Turbo (1.04 GB of files) used 2.3 GB. The files
/// plus a quarter, the design's first rule, was far too low.
pub const CARD_FILES_FACTOR: u64 = 3;

/// The graphics memory a voice model needs beyond [`CARD_FILES_FACTOR`] times its files.
const CARD_SPARE_BYTES: u64 = 512 * 1024 * 1024;

/// The context the voice server is asked for (`-c`): the one every speech model was tried
/// with in the pinned server, and the one the measurements behind [`CARD_FILES_FACTOR`] were
/// taken with. The server caps it to what a model was trained with (Soprano: 1024).
const VOICE_CTX: u32 = 4096;

/// The host prompt cache the voice server gets (`--cache-ram`, in MiB): the chat's launch
/// always passes one; Voice asks for the small one its contract test runs with.
const VOICE_CACHE_RAM_MIB: u32 = 128;

/// How many of the engine's last lines go into an error's details.
const LAST_LINES: usize = 40;

/// The most processor threads the voice engine's server gets.
pub const MAX_VOICE_THREADS: u16 = 4;

/// The processor threads the voice engine's server is started with (`-t`): half the cores,
/// at least 1 and at most [`MAX_VOICE_THREADS`].
///
/// With llama.cpp's own count (no `-t`) speech gets very slow when other programs want the
/// processor too, which is when Voice runs there: on 4 busy cores one sentence took 92 to 415
/// seconds, against 4.5 with two threads and 0.5 to 2.2 with one (`llama_voice.rs`). A
/// measurement on a quiet machine may change this rule: it is this one line.
pub fn voice_threads(physical_cores: u32) -> u16 {
    u16::try_from(physical_cores / 2)
        .unwrap_or(MAX_VOICE_THREADS)
        .clamp(1, MAX_VOICE_THREADS)
}

/// The processor's cores, from its threads (`usage::logical_processors`, which the chat's
/// launch reads too): half of them on an x86-64 processor, as Studio counts them
/// (`runtime::sd::args::processor_threads`); at least 1.
pub fn physical_cores(logical: u32, x86_64: bool) -> u32 {
    let cores = if x86_64 { logical / 2 } else { logical };
    cores.max(1)
}

/// The graphics memory a voice model whose two files take `files_bytes` needs to go on the
/// card: three times the files ([`CARD_FILES_FACTOR`]), plus 512 MiB.
pub fn card_need(files_bytes: u64) -> u64 {
    files_bytes
        .saturating_mul(CARD_FILES_FACTOR)
        .saturating_add(CARD_SPARE_BYTES)
}

/// The graphics card as the voice engine reads it before a start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardNow {
    /// The free graphics memory with the chat model counted; `None` when this computer has no
    /// graphics card the engine can use.
    pub free_bytes: Option<u64>,
    /// A chat model is on the card (loaded or loading).
    pub chat_on_card: bool,
    /// A Studio job on this computer holds the card.
    pub studio_working: bool,
}

/// Where a start goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// On the graphics card.
    Card,
    /// On the processor, with why when a graphics card exists and one of the three lines is
    /// true. `None` with no card, when the person chose the processor, and for a model too
    /// big for a card that holds no chat model (no line says that).
    Processor(Option<ProcessorNote>),
}

/// Where a model whose two files take `files_bytes` starts: on the card when it fits there
/// ([`card_need`]); on the processor with no card, when *Run voice on* says so, while Studio
/// works, and when it does not fit.
pub fn place(card: &CardNow, files_bytes: u64, run_on: RunOn) -> Placement {
    let Some(free) = card.free_bytes else {
        return Placement::Processor(None);
    };
    if run_on == RunOn::Processor {
        return Placement::Processor(None);
    }
    if card.studio_working {
        return Placement::Processor(Some(ProcessorNote::StudioWorking));
    }
    if free >= card_need(files_bytes) {
        return Placement::Card;
    }
    Placement::Processor(card.chat_on_card.then_some(ProcessorNote::ChatFillsCard))
}

/// `lines` with each of `files` named by its file name only: the engine's own lines name the
/// model's files by their full paths, which hold the person's folders.
pub fn without_paths(lines: &str, files: &[&Path]) -> String {
    let mut shown = lines.to_owned();
    for file in files {
        let full = file.to_string_lossy();
        if full.is_empty() {
            continue;
        }
        // Either separator, so a path of another system is cut too.
        let name = full.rsplit(['/', '\\']).next().unwrap_or_default();
        shown = shown.replace(full.as_ref(), name);
    }
    shown
}

/// What to start: a voice model's two files, and where.
pub struct Launch {
    /// The voice model's id.
    pub model_id: String,
    /// The model file.
    pub backbone: VoiceFile,
    /// The file it speaks through.
    pub mmproj: VoiceFile,
    /// On the graphics card (else on the processor).
    pub on_card: bool,
}

/// Starting a server and talking to it (the app's: `llama-server` through
/// `runtime::llama::server::start`, and `runtime::llama::tts`).
#[async_trait]
pub trait Servers: Send + Sync {
    /// Starts `launch` and waits until the server answers. A failure is the error to show,
    /// with the engine's own last lines as its details. Dropping the future ends the process.
    async fn start(&self, launch: &Launch) -> AppResult<Box<dyn Server>>;
    /// Whether the model the server at `base_url` loaded speaks, and its voices.
    async fn speech_info(&self, base_url: &str, api_key: &str) -> Result<SpeechInfo, TtsError>;
    /// One request for speech: the WAV file the server answers.
    async fn speak(
        &self,
        base_url: &str,
        api_key: &str,
        request: &TtsRequest,
        timeout: Duration,
    ) -> Result<Vec<u8>, TtsError>;
}

/// A started server. Dropping it ends its process.
#[async_trait]
pub trait Server: Send {
    /// `http://127.0.0.1:<port>`.
    fn base_url(&self) -> String;
    /// Its per-launch key.
    fn api_key(&self) -> String;
    /// Returns once the process has ended by itself.
    async fn wait_exit(&mut self);
    /// Its own last lines, the model's files named by file name only.
    fn last_lines(&self) -> String;
    /// Stops it and waits for it to end.
    async fn stop(self: Box<Self>);
}

/// The graphics card.
#[async_trait]
pub trait Card: Send + Sync {
    /// The card as it is now: what a chat model's load and a Studio job read, with the chat
    /// model counted.
    async fn now(&self) -> CardNow;
}

/// The time, for the idle stop.
pub trait Clock: Send + Sync {
    /// Now, in milliseconds from a start of the clock's own. Only differences are read, so in
    /// the app it is a monotonic clock ([`MonotonicClock`]): a system clock put forward or
    /// back does not stop an engine in use, or keep an idle one loaded.
    fn now_ms(&self) -> i64;
}

/// Where a change of status goes (the app's: the `voice-engine` event).
pub trait StatusSink: Send + Sync {
    /// The status changed to `status`.
    fn status(&self, status: &VoiceEngineStatus);
}

/// What the engine needs from the app, as traits so tests use fakes.
pub struct EngineDeps {
    /// Starting a server and talking to it.
    pub servers: Arc<dyn Servers>,
    /// The graphics card.
    pub card: Arc<dyn Card>,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// Where a change of status goes.
    pub sink: Arc<dyn StatusSink>,
}

/// A voice engine that can speak. `Debug` shows the key as `<redacted>`.
#[allow(
    dead_code,
    reason = "0.3.0 Voice contract: the callers of `ensure` read it (`voice_model_prepare` learns the voices from `info`)"
)]
#[derive(Clone)]
pub struct Running {
    /// The server's address: `http://127.0.0.1:<port>`.
    pub base_url: String,
    /// The server's per-launch key.
    pub api_key: String,
    /// What the server said after its start: that its model speaks, and its built-in voices.
    pub info: SpeechInfo,
    /// It runs on the processor.
    pub on_processor: bool,
}

impl std::fmt::Debug for Running {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Running")
            .field("base_url", &self.base_url)
            .field("api_key", &"<redacted>")
            .field("info", &self.info)
            .field("on_processor", &self.on_processor)
            .finish()
    }
}

/// Tells a server (and the request that uses it) to stop, with why.
#[derive(Clone)]
struct StopSignal {
    token: CancellationToken,
    why: Arc<StdMutex<&'static str>>,
}

impl StopSignal {
    fn new() -> Self {
        Self {
            token: CancellationToken::new(),
            why: Arc::new(StdMutex::new(errors::why::ENGINE_STOPPED)),
        }
    }

    /// Fires once: a later reason does not replace the first.
    fn fire(&self, why: &'static str) {
        if !self.token.is_cancelled() {
            *self.why.lock().unwrap_or_else(PoisonError::into_inner) = why;
            self.token.cancel();
        }
    }

    fn is_fired(&self) -> bool {
        self.token.is_cancelled()
    }

    async fn fired(&self) {
        self.token.cancelled().await;
    }

    fn why(&self) -> &'static str {
        *self.why.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The server that starts or runs.
struct Slot {
    /// Which start this is: a watcher and a start act only on their own.
    seq: u64,
    model_id: String,
    on_processor: bool,
    /// On the processor because *Run voice on* said so while a card exists: back on
    /// Automatic, the next use places it afresh.
    by_choice: bool,
    stop: StopSignal,
    /// Fired by the watcher when the process ended by itself.
    died: CancellationToken,
    /// The process's last lines, left by the watcher when it ended by itself.
    last_words: Arc<StdMutex<String>>,
    /// True once the process is gone (or its start was given up).
    ended: watch::Receiver<bool>,
    /// `None` while it starts.
    running: Option<Running>,
}

impl Slot {
    /// Whether it runs where *Run voice on* says now.
    fn placed_right(&self, run_on: RunOn) -> bool {
        match run_on {
            RunOn::Processor => self.on_processor,
            RunOn::Auto => !self.by_choice,
        }
    }

    fn live(&self, running: &Running) -> Live {
        Live {
            running: running.clone(),
            stop: self.stop.clone(),
            died: self.died.clone(),
            last_words: Arc::clone(&self.last_words),
        }
    }
}

/// A running server as one request uses it.
struct Live {
    running: Running,
    stop: StopSignal,
    died: CancellationToken,
    last_words: Arc<StdMutex<String>>,
}

struct State {
    /// What the webview was last told.
    status: VoiceEngineStatus,
    slot: Option<Slot>,
    /// Servers told to stop that may not have ended yet. A start comes after them, so it
    /// reads the card with their memory given back.
    ending: Vec<watch::Receiver<bool>>,
    /// When the engine was last used, by the injected clock.
    last_use_ms: i64,
    /// Requests that run or wait their turn: the idle stop leaves the engine to them.
    in_use: usize,
    /// Voice's settings: minutes the engine stays loaded after its last use (0: until quit).
    keep_loaded_minutes: u32,
    /// Voice's settings: *Run voice on*.
    run_on: RunOn,
    next_seq: u64,
    /// How often [`VoiceEngine::stop`] was called: a request that came before a stop ends
    /// as cancelled when its turn comes.
    stops: u64,
    /// How often the engine was asked to leave the card ([`VoiceEngine::stop_if_on_card`]),
    /// on it or not: a reading of the card that began before the last time is made again.
    asked_to_give_way: u64,
    /// How many [`StartsHeld`] live: while any does, nothing new starts.
    starts_held: u32,
    /// Who holds the engine for a run of pieces, and who waits to.
    runs: Runs,
}

/// While it lives, the voice engine starts nothing new ([`VoiceEngine::hold_starts`]).
#[must_use = "new starts are refused only while this lives"]
pub struct StartsHeld(Arc<VoiceEngine>);

impl Drop for StartsHeld {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.starts_held = state.starts_held.saturating_sub(1);
    }
}

/// What holds the engine for a run of pieces ([`VoiceEngine::run`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// A clip's pieces, made in Voice.
    Clip,
    /// One read-aloud request's pieces.
    ReadAloud,
}

/// The runs of pieces: the model held, by how many, and who waits for the engine.
#[derive(Default)]
struct Runs {
    held: Option<Held>,
    /// In the order they came.
    waiting: VecDeque<Waiter>,
    next_ticket: u64,
    /// The model of the last read aloud's run, and until when it is kept for the reply's next
    /// part ([`READ_ALOUD_KEEPS`]).
    kept: Option<(String, Instant)>,
}

/// The model the runs that hold the engine use.
struct Held {
    model_id: String,
    runs: usize,
    /// How many of them are clips.
    clips: usize,
}

/// A run that waits for the engine.
struct Waiter {
    ticket: u64,
    model_id: String,
    kind: RunKind,
}

/// Whether a run that waits may take the engine now.
enum May {
    Now,
    /// Not before this moment, unless something changes first.
    After(Instant),
    Not,
}

impl Runs {
    /// Whether the run with `ticket` may take the engine for `model_id` at `now`. A run waits
    /// while another model is held, and behind a run of another model that came before it. A
    /// read aloud's next part goes before the clips that wait while its model is held by read
    /// alouds only, or kept; a clip of another model waits until that model is no longer kept.
    fn may(&self, ticket: u64, model_id: &str, kind: RunKind, now: Instant) -> May {
        if self
            .held
            .as_ref()
            .is_some_and(|held| held.model_id != model_id)
        {
            return May::Not;
        }
        let kept = self
            .kept
            .as_ref()
            .filter(|(_, until)| *until > now)
            .map(|(kept, until)| (kept.as_str(), *until));
        let reading_on = kind == RunKind::ReadAloud
            && (self
                .held
                .as_ref()
                .is_some_and(|held| held.clips == 0 && held.model_id == model_id)
                || kept.is_some_and(|(kept, _)| kept == model_id));
        let behind_another = self
            .waiting
            .iter()
            .take_while(|waiter| waiter.ticket != ticket)
            .any(|waiter| {
                waiter.model_id != model_id && !(reading_on && waiter.kind == RunKind::Clip)
            });
        if behind_another {
            return May::Not;
        }
        match kept {
            Some((kept, until)) if kind == RunKind::Clip && kept != model_id => May::After(until),
            _ => May::Now,
        }
    }

    /// The run with `ticket` takes the engine for `model_id`.
    fn grant(&mut self, ticket: u64, model_id: &str, kind: RunKind) {
        self.waiting.retain(|waiter| waiter.ticket != ticket);
        let clip = usize::from(kind == RunKind::Clip);
        match &mut self.held {
            Some(held) => {
                held.runs += 1;
                held.clips += clip;
            }
            None => {
                self.held = Some(Held {
                    model_id: model_id.to_owned(),
                    runs: 1,
                    clips: clip,
                });
            }
        }
        if self.kept.as_ref().is_some_and(|(kept, _)| kept != model_id) {
            self.kept = None;
        }
    }

    /// A run of `kind` for `model_id` ended at `now`. A read aloud's model is kept for the
    /// reply's next part only while the engine is on (`engine_on`): one the engine was stopped
    /// under keeps nothing, so a clip of another model does not wait for an engine that is off.
    fn release(&mut self, model_id: &str, kind: RunKind, engine_on: bool, now: Instant) {
        if let Some(held) = &mut self.held {
            held.runs = held.runs.saturating_sub(1);
            if kind == RunKind::Clip {
                held.clips = held.clips.saturating_sub(1);
            }
            if held.runs == 0 {
                self.held = None;
            }
        }
        if kind == RunKind::ReadAloud && engine_on {
            self.kept = Some((model_id.to_owned(), now + READ_ALOUD_KEEPS));
        }
    }

    /// A read aloud waits while a clip holds the engine.
    fn behind_clip(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.clips > 0)
            && self
                .waiting
                .iter()
                .any(|waiter| waiter.kind == RunKind::ReadAloud)
    }
}

/// A run of pieces that holds the engine for its model while it lives ([`VoiceEngine::run`]).
#[must_use = "the engine is held for the run only while this lives"]
pub struct RunHeld {
    engine: Weak<VoiceEngine>,
    model_id: String,
    kind: RunKind,
}

impl Drop for RunHeld {
    fn drop(&mut self) {
        let Some(engine) = self.engine.upgrade() else {
            return;
        };
        {
            let mut state = engine.state();
            let engine_on = state.slot.is_some();
            state
                .runs
                .release(&self.model_id, self.kind, engine_on, Instant::now());
            engine.show_runs(&mut state);
        }
        engine.runs_changed.notify_waiters();
    }
}

/// A run that waits for the engine: given up (its caller stopped waiting), it leaves the line.
struct Waiting<'a> {
    engine: &'a VoiceEngine,
    ticket: u64,
    granted: bool,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if self.granted {
            return;
        }
        {
            let mut state = self.engine.state();
            state
                .runs
                .waiting
                .retain(|waiter| waiter.ticket != self.ticket);
            self.engine.show_runs(&mut state);
        }
        self.engine.runs_changed.notify_waiters();
    }
}

/// What a use finds when its turn comes.
enum Found {
    /// The model's server runs, where it should.
    Reuse(Live),
    /// Nothing runs.
    Nothing,
    /// Another server was told to stop: look again once it has ended.
    Retired,
    /// The engine was stopped since the use came.
    Stopped,
}

/// One request or start counted as a use of the engine while it lives; its end is the
/// engine's last use.
struct InUse<'a>(&'a VoiceEngine);

impl Drop for InUse<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.in_use = state.in_use.saturating_sub(1);
        state.last_use_ms = self.0.deps.clock.now_ms();
    }
}

/// A start in progress, from the moment it reads the card. Dropped before
/// [`Starting::finish`] (it failed, it was stopped, or its caller gave up waiting), it leaves
/// nothing behind: its slot is cleared, the status says stopped unless a failure was shown,
/// and whoever waits for its end is told.
struct Starting<'a> {
    engine: &'a VoiceEngine,
    /// Its slot; `None` while it reads the card, when nothing of it is in the state yet.
    seq: Option<u64>,
    ended: Option<watch::Sender<bool>>,
}

impl Starting<'_> {
    /// The start worked: its server's watcher tells of the end from here.
    fn finish(mut self) -> watch::Sender<bool> {
        self.ended.take().unwrap_or_else(|| watch::channel(true).0)
    }
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        let Some(ended) = self.ended.take() else {
            return;
        };
        {
            let mut state = self.engine.state();
            let mine = match self.seq {
                Some(seq) => state.slot.as_ref().is_some_and(|slot| slot.seq == seq),
                // Given up while it read the card: the status said Starting, and nothing
                // else can run or start meanwhile (it holds the turn).
                None => state.slot.is_none(),
            };
            if mine {
                state.slot = None;
                self.engine.show(&mut state, VoiceEngineStatus::default());
            }
        }
        let _ = ended.send(true);
    }
}

/// The voice engine: one `llama-server` with one voice model, started on first use.
pub struct VoiceEngine {
    me: Weak<VoiceEngine>,
    deps: EngineDeps,
    /// One request (or start) at a time, in the order they came: tokio's mutex is fair.
    turn: tokio::sync::Mutex<()>,
    state: StdMutex<State>,
    /// [`State::stops`], told on each [`Self::stop`]: a start that waits for the card ends
    /// its wait at once.
    stopped: watch::Sender<u64>,
    /// Told when the runs change, and on each stop: the runs that wait look again.
    runs_changed: Notify,
}

impl VoiceEngine {
    /// A stopped engine with the defaults of Voice's settings ([`Self::set_prefs`] gives it
    /// the saved ones).
    pub fn new(deps: EngineDeps) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            deps,
            turn: tokio::sync::Mutex::new(()),
            state: StdMutex::new(State {
                status: VoiceEngineStatus::default(),
                slot: None,
                ending: Vec::new(),
                last_use_ms: 0,
                in_use: 0,
                keep_loaded_minutes: DEFAULT_KEEP_LOADED_MINUTES,
                run_on: RunOn::Auto,
                next_seq: 0,
                stops: 0,
                asked_to_give_way: 0,
                starts_held: 0,
                runs: Runs::default(),
            }),
            stopped: watch::Sender::new(0),
            runs_changed: Notify::new(),
        })
    }

    /// Voice's settings as saved now: how long the engine stays loaded counts from the next
    /// check of a running engine, and *Run voice on* from its next use (an engine that runs
    /// elsewhere is then stopped and started where it should be).
    pub fn set_prefs(&self, prefs: &VoicePrefs) {
        let mut state = self.state();
        state.keep_loaded_minutes = prefs.keep_loaded_minutes;
        state.run_on = prefs.run_on;
    }

    /// The server for `model`, ready to speak: the one that runs, or a new one (another
    /// model's is stopped first). A new one is placed as [`place`] says, with one more start
    /// on the processor after a failed start on the card, and must say that its model speaks.
    /// Waits its turn behind the requests that came before.
    ///
    /// The address and key it returns are the engine's own: a caller that wants speech uses
    /// [`Self::speak`], which also keeps the engine from stopping meanwhile.
    #[allow(
        dead_code,
        reason = "0.3.0 Voice contract: `voice_model_prepare` loads a model once to learn its voices"
    )]
    pub async fn ensure(&self, model: &VoiceModelRow) -> AppResult<Running> {
        let stops_seen = self.stops();
        let _in_use = self.begin_use();
        let _turn = self.turn.lock().await;
        self.ensure_in_turn(model, stops_seen)
            .await
            .map(|live| live.running)
    }

    /// Speaks `request` with `model` and returns the WAV file: starts or reuses the engine
    /// ([`Self::ensure`]), one request at a time in the order they came, and marks the
    /// engine's last use.
    ///
    /// Ends as `voice_cancelled` when `cancel` fires (the engine stays), when the engine is
    /// stopped while the request runs or waits, and when the engine leaves the graphics card
    /// to a chat model or a Studio job while the request runs. An engine that ends by itself
    /// while it speaks is started again once and asked again; a second end is
    /// `voice_engine_failed` with the engine's own last lines.
    #[allow(
        dead_code,
        reason = "0.3.0 Voice contract: the clips and read aloud of the next tasks speak through it"
    )]
    pub async fn speak(
        &self,
        model: &VoiceModelRow,
        request: TtsRequest,
        cancel: CancellationToken,
    ) -> AppResult<Vec<u8>> {
        let stops_seen = self.stops();
        let _in_use = self.begin_use();
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(errors::cancelled(errors::why::BY_REQUEST)),
            spoken = self.speak_in_turn(model, &request, stops_seen) => spoken,
        }
    }

    /// Stops the engine and waits until its process has ended (at most [`STOP_WAIT`]). The
    /// request that runs and those that wait end as `voice_cancelled`; a request made after
    /// it starts the engine again. A failure shown is cleared. Safe to call again.
    pub async fn stop(&self) {
        {
            let mut state = self.state();
            state.stops = state.stops.wrapping_add(1);
            self.stopped.send_replace(state.stops);
            self.retire(&mut state, errors::why::ENGINE_STOPPED);
            self.show(&mut state, VoiceEngineStatus::default());
        }
        self.runs_changed.notify_waiters();
        self.wait_for_endings().await;
    }

    /// Stops the engine ([`Self::stop`]) when it holds voice model `id`: it runs it, starts
    /// with it, or failed with it. Returns whether it did. An engine with another model, or
    /// none, is left as it is: a voice model's delete calls this before its files go.
    pub async fn stop_if_holding(&self, id: &str) -> bool {
        let holds = {
            let state = self.state();
            state.slot.as_ref().is_some_and(|slot| slot.model_id == id)
                || state.status.model_id.as_deref() == Some(id)
        };
        if holds {
            self.stop().await;
        }
        holds
    }

    /// Stops the engine if it is on the graphics card, or starts there, and waits until its
    /// process has ended (at most [`STOP_WAIT`]): called before a chat model's load reads the
    /// card and when a Studio job takes it. An engine on the processor is left running. The
    /// request that runs ends as `voice_cancelled`; those that wait are spoken by the engine
    /// started afresh. It cannot fail.
    pub async fn stop_if_on_card(&self) {
        {
            let mut state = self.state();
            // Counted even with nothing to stop: a start that reads the card now reads it again.
            state.asked_to_give_way = state.asked_to_give_way.wrapping_add(1);
            if state.slot.as_ref().is_some_and(|slot| !slot.on_processor) {
                tracing::info!("the voice engine leaves the graphics card");
                self.retire(&mut state, errors::why::GAVE_WAY);
                self.show(&mut state, VoiceEngineStatus::default());
            }
        }
        // Also one that was on its way out already: its memory is back when this returns.
        self.wait_for_endings().await;
    }

    /// Refuses new starts while the guard it returns lives. An update takes it before it stops
    /// the engine, so a use that comes before the installer has replaced the app's files
    /// starts no `llama-server` from the folder being replaced: it is refused as a stop
    /// refuses the requests that wait (`voice_cancelled`). Once the guard is dropped (the
    /// install failed or was given up), the next use starts the engine again. It stops
    /// nothing itself.
    pub fn hold_starts(self: &Arc<Self>) -> StartsHeld {
        self.state().starts_held += 1;
        StartsHeld(Arc::clone(self))
    }

    /// Refuses new starts from now on, never to be let go: the app's quit takes it first
    /// (Task RW1), so a clip that waited its turn, or a read aloud, starts no `llama-server`
    /// while the app ends, where nothing would stop it on macOS and Linux. It stops nothing
    /// itself.
    pub fn hold_starts_for_good(&self) {
        self.state().starts_held += 1;
    }

    /// Holds the engine for a run of pieces of `kind` with `model_id` (a clip's, or one read
    /// aloud request's) while the guard it returns lives. Runs for the model held take it at
    /// once; a run for another model waits until every run that holds the engine has ended,
    /// behind the runs of another model that came before it. A read aloud's next part goes
    /// before the clips that wait while its model is kept ([`READ_ALOUD_KEEPS`]). The pieces
    /// still wait their turn at [`Self::speak`]. A run that waits when the engine is stopped
    /// ends as `voice_cancelled`, as a request that waits does.
    pub async fn run(&self, model_id: &str, kind: RunKind) -> AppResult<RunHeld> {
        let stops_seen = self.stops();
        let ticket = {
            let mut state = self.state();
            let ticket = state.runs.next_ticket;
            state.runs.next_ticket = ticket.wrapping_add(1);
            state.runs.waiting.push_back(Waiter {
                ticket,
                model_id: model_id.to_owned(),
                kind,
            });
            self.show_runs(&mut state);
            ticket
        };
        let mut waiting = Waiting {
            engine: self,
            ticket,
            granted: false,
        };
        loop {
            // Told of any change from here on, so none is missed between the look and the wait.
            let changed = self.runs_changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let until = {
                let mut state = self.state();
                if state.stops != stops_seen {
                    return Err(errors::cancelled(errors::why::ENGINE_STOPPED));
                }
                match state.runs.may(ticket, model_id, kind, Instant::now()) {
                    May::Now => {
                        state.runs.grant(ticket, model_id, kind);
                        self.show_runs(&mut state);
                        waiting.granted = true;
                        drop(state);
                        // Runs of the same model behind it may take it too.
                        self.runs_changed.notify_waiters();
                        return Ok(RunHeld {
                            engine: self.me.clone(),
                            model_id: model_id.to_owned(),
                            kind,
                        });
                    }
                    May::After(until) => Some(until),
                    May::Not => None,
                }
            };
            match until {
                Some(until) => {
                    tokio::select! {
                        () = &mut changed => {}
                        () = tokio::time::sleep_until(until) => {}
                    }
                }
                None => changed.await,
            }
        }
    }

    /// The engine as the webview shows it.
    pub fn status(&self) -> VoiceEngineStatus {
        self.state().status.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stops(&self) -> u64 {
        self.state().stops
    }

    fn begin_use(&self) -> InUse<'_> {
        self.state().in_use += 1;
        InUse(self)
    }

    /// Shows `status`, with whether a read aloud waits behind a clip as the runs say, and sends
    /// it when it is not what was shown before. Sent with the state held, so the events come in
    /// the order of the changes.
    fn show(&self, state: &mut State, mut status: VoiceEngineStatus) {
        status.behind_clip = state.runs.behind_clip();
        if state.status != status {
            state.status = status;
            self.deps.sink.status(&state.status);
        }
    }

    /// Shows what the runs say now ([`Runs::behind_clip`]), with the rest as it was.
    fn show_runs(&self, state: &mut State) {
        let status = state.status.clone();
        self.show(state, status);
    }

    /// Takes the server (running or starting) out of the state and tells it to stop for
    /// `why`. Its end is kept to wait for. The model of the last read aloud is no longer kept
    /// for the reply's next part: nothing is loaded to keep (Task RW3).
    fn retire(&self, state: &mut State, why: &'static str) {
        state.runs.kept = None;
        if let Some(slot) = state.slot.take() {
            slot.stop.fire(why);
            state.ending.push(slot.ended);
        }
    }

    /// Waits until every server told to stop has ended, each for at most [`STOP_WAIT`].
    async fn wait_for_endings(&self) {
        let waiting = self.state().ending.clone();
        for mut ended in waiting {
            // An error is the sender gone: its process is gone too.
            let _ = tokio::time::timeout(STOP_WAIT, ended.wait_for(|ended| *ended)).await;
            self.state()
                .ending
                .retain(|kept| !kept.same_channel(&ended));
        }
    }

    /// What a use of `model` finds now that its turn has come.
    fn find(&self, model: &VoiceModelRow, stops_seen: u64) -> Found {
        let mut state = self.state();
        if state.stops != stops_seen {
            return Found::Stopped;
        }
        let run_on = state.run_on;
        let Some(slot) = &state.slot else {
            return Found::Nothing;
        };
        if let Some(running) = &slot.running
            && slot.model_id == model.id
            && slot.placed_right(run_on)
            && !slot.stop.is_fired()
        {
            return Found::Reuse(slot.live(running));
        }
        // Another model, or it should run elsewhere now.
        self.retire(&mut state, errors::why::ENGINE_STOPPED);
        self.show(&mut state, VoiceEngineStatus::default());
        Found::Retired
    }

    /// [`Self::ensure`] with the turn held.
    async fn ensure_in_turn(&self, model: &VoiceModelRow, stops_seen: u64) -> AppResult<Live> {
        loop {
            self.wait_for_endings().await;
            match self.find(model, stops_seen) {
                Found::Reuse(live) => return Ok(live),
                Found::Nothing => break,
                Found::Retired => {}
                Found::Stopped => return Err(errors::cancelled(errors::why::ENGINE_STOPPED)),
            }
        }
        self.start(model, stops_seen).await
    }

    /// Starts the server for `model`: placed, started (once more on the processor after a
    /// failed start on the card), asked whether it speaks, and watched from then on.
    async fn start(&self, model: &VoiceModelRow, stops_seen: u64) -> AppResult<Live> {
        let files_bytes = model.backbone.size.saturating_add(model.mmproj.size);
        let (ended_tx, ended_rx) = watch::channel(false);
        let stop = StopSignal::new();
        let mut starting = Starting {
            engine: self,
            seq: None,
            ended: Some(ended_tx),
        };
        let mut stopped = self.stopped.subscribe();
        let (seq, placement) = loop {
            // The card is read with nothing of this start in the state yet, so a chat load or
            // a Studio job that comes meanwhile finds nothing to stop. The reading may then be
            // of a card that is theirs now: it is made again (and waits for them).
            let asked_before = {
                let mut state = self.state();
                // Stopped since the use came, or an update is being installed.
                if state.stops != stops_seen || state.starts_held > 0 {
                    return Err(errors::cancelled(errors::why::ENGINE_STOPPED));
                }
                // Starting from here: the reading waits for a chat model's load that passed
                // Studio's gate to take the card, which can last as long as that load.
                let on_processor = state.run_on == RunOn::Processor;
                self.show(
                    &mut state,
                    status_of(
                        EngineState::Starting,
                        &model.id,
                        if on_processor {
                            Placement::Processor(None)
                        } else {
                            Placement::Card
                        },
                    ),
                );
                state.asked_to_give_way
            };
            // Stop ends the wait at once, in a stop's own words.
            let card = tokio::select! {
                biased;
                _ = stopped.wait_for(|stops| *stops != stops_seen) => {
                    return Err(errors::cancelled(errors::why::ENGINE_STOPPED));
                }
                card = self.deps.card.now() => card,
            };
            let claimed = {
                let mut state = self.state();
                if state.stops != stops_seen || state.starts_held > 0 {
                    return Err(errors::cancelled(errors::why::ENGINE_STOPPED));
                }
                if state.asked_to_give_way == asked_before {
                    let placement = place(&card, files_bytes, state.run_on);
                    let seq = state.next_seq;
                    state.next_seq += 1;
                    state.slot = Some(Slot {
                        seq,
                        model_id: model.id.clone(),
                        on_processor: placement != Placement::Card,
                        by_choice: state.run_on == RunOn::Processor && card.free_bytes.is_some(),
                        stop: stop.clone(),
                        died: CancellationToken::new(),
                        last_words: Arc::new(StdMutex::new(String::new())),
                        ended: ended_rx.clone(),
                        running: None,
                    });
                    self.show(
                        &mut state,
                        status_of(EngineState::Starting, &model.id, placement),
                    );
                    Some((seq, placement))
                } else {
                    None
                }
            };
            if let Some(claimed) = claimed {
                break claimed;
            }
        };
        starting.seq = Some(seq);

        let mut placement = placement;
        let server = loop {
            let launch = Launch {
                model_id: model.id.clone(),
                backbone: model.backbone.clone(),
                mmproj: model.mmproj.clone(),
                on_card: placement == Placement::Card,
            };
            let started = tokio::select! {
                biased;
                () = stop.fired() => return Err(errors::cancelled(stop.why())),
                started = self.deps.servers.start(&launch) => started,
            };
            match started {
                Ok(server) => break server,
                Err(failed) if placement == Placement::Card => {
                    tracing::warn!(
                        model = %model.id,
                        code = %failed.code,
                        "the voice engine did not start on the graphics card; trying the processor"
                    );
                    placement = Placement::Processor(Some(ProcessorNote::CardFailed));
                    if !self.moved_to_processor(seq, &model.id, placement) {
                        return Err(errors::cancelled(stop.why()));
                    }
                }
                Err(failed) => {
                    self.start_failed(seq, &model.id, &failed);
                    return Err(failed);
                }
            }
        };

        // A voice model without its speech file loads as a text model and looks healthy.
        let (base_url, api_key) = (server.base_url(), server.api_key());
        let asked = tokio::select! {
            biased;
            () = stop.fired() => None,
            info = self.deps.servers.speech_info(&base_url, &api_key) => Some(info),
        };
        let refused = match asked {
            None => {
                server.stop().await;
                return Err(errors::cancelled(stop.why()));
            }
            Some(Ok(info)) if info.speaks => {
                let running = Running {
                    base_url,
                    api_key,
                    info,
                    on_processor: placement != Placement::Card,
                };
                match self.started(seq, &model.id, placement, &running) {
                    Some(live) => {
                        let (died, last_words) = (live.died.clone(), Arc::clone(&live.last_words));
                        tokio::spawn(watch_server(
                            self.me.clone(),
                            server,
                            seq,
                            stop,
                            died,
                            last_words,
                            starting.finish(),
                        ));
                        tracing::info!(
                            model = %model.id,
                            on_processor = running.on_processor,
                            "the voice engine is ready"
                        );
                        return Ok(live);
                    }
                    // Stopped just as it came up.
                    None => {
                        server.stop().await;
                        return Err(errors::cancelled(stop.why()));
                    }
                }
            }
            Some(Ok(_)) => {
                server.stop().await;
                errors::no_speech_part()
            }
            Some(Err(error)) => {
                let lines = server.last_lines();
                server.stop().await;
                errors::engine_not_started(format!("{error}\n{lines}"))
            }
        };
        self.start_failed(seq, &model.id, &refused);
        Err(refused)
    }

    /// The start `seq` goes on with the processor: shown, unless it was stopped meanwhile
    /// (`false`).
    fn moved_to_processor(&self, seq: u64, model_id: &str, placement: Placement) -> bool {
        let mut state = self.state();
        let Some(slot) = state
            .slot
            .as_mut()
            .filter(|slot| slot.seq == seq && !slot.stop.is_fired())
        else {
            return false;
        };
        slot.on_processor = true;
        self.show(
            &mut state,
            status_of(EngineState::Starting, model_id, placement),
        );
        true
    }

    /// The start `seq` has a server that speaks: it is the running one from here, unless it
    /// was stopped meanwhile (`None`).
    fn started(
        &self,
        seq: u64,
        model_id: &str,
        placement: Placement,
        running: &Running,
    ) -> Option<Live> {
        let mut state = self.state();
        let slot = state
            .slot
            .as_mut()
            .filter(|slot| slot.seq == seq && !slot.stop.is_fired())?;
        slot.running = Some(running.clone());
        let live = slot.live(running);
        state.last_use_ms = self.deps.clock.now_ms();
        self.show(
            &mut state,
            status_of(EngineState::Ready, model_id, placement),
        );
        Some(live)
    }

    /// The start `seq` of `model_id` failed with `error`: nothing runs, and the status says
    /// why, unless it was stopped meanwhile.
    fn start_failed(&self, seq: u64, model_id: &str, error: &AppError) {
        let mut state = self.state();
        if state.slot.as_ref().is_some_and(|slot| slot.seq == seq) {
            state.slot = None;
            self.show(&mut state, failed_status(model_id, error));
        }
    }

    /// [`Self::speak`] once its turn has come: the request asked of the engine, and asked
    /// again once after the engine ended by itself and was started again.
    async fn speak_in_turn(
        &self,
        model: &VoiceModelRow,
        request: &TtsRequest,
        stops_seen: u64,
    ) -> AppResult<Vec<u8>> {
        let _turn = self.turn.lock().await;
        let mut started_again = false;
        loop {
            let live = self.ensure_in_turn(model, stops_seen).await?;
            let answer = tokio::select! {
                biased;
                () = live.stop.fired() => return Err(errors::cancelled(live.stop.why())),
                () = live.died.cancelled() => None,
                answer = self.deps.servers.speak(
                    &live.running.base_url,
                    &live.running.api_key,
                    request,
                    speak_timeout(request),
                ) => Some(answer),
            };
            match answer {
                Some(Ok(sound)) => return Ok(sound),
                // No whole answer: the engine may have ended, which its watcher tells a
                // moment later. If it lives, the failure is this request's own.
                Some(Err(TtsError::Io(reason))) => {
                    tokio::select! {
                        biased;
                        () = live.stop.fired() => return Err(errors::cancelled(live.stop.why())),
                        () = live.died.cancelled() => {}
                        () = tokio::time::sleep(DEATH_WAIT) => {
                            return Err(errors::speech_not_finished(
                                TtsError::Io(reason).to_string(),
                            ));
                        }
                    }
                }
                Some(Err(TtsError::NotSpeech)) => return Err(errors::no_speech_part()),
                Some(Err(TtsError::Cancelled)) => {
                    return Err(errors::cancelled(errors::why::BY_REQUEST));
                }
                // The status only: the server's own words can echo a voice's name, which the
                // privacy rule keeps out of errors.
                Some(Err(TtsError::Http { status, .. })) => {
                    return Err(errors::request_refused(format!(
                        "llama-server answered HTTP {status}"
                    )));
                }
                None => {}
            }
            // The engine ended by itself while it spoke.
            if started_again {
                let lines = live
                    .last_words
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let failed = errors::engine_stopped_speaking(lines);
                let mut state = self.state();
                if state.slot.is_none() {
                    self.show(&mut state, failed_status(&model.id, &failed));
                }
                return Err(failed);
            }
            started_again = true;
            tracing::warn!(
                model = %model.id,
                "the voice engine ended while it was speaking; starting it again once"
            );
        }
    }

    /// The watcher's check: stops the server `seq` when it was not used for the minutes of
    /// Voice's settings (0: never) and nothing uses it or waits for it. Returns whether it
    /// was stopped.
    fn stop_if_idle(&self, seq: u64) -> bool {
        let mut state = self.state();
        let mine = state.slot.as_ref().is_some_and(|slot| slot.seq == seq);
        if !mine {
            return false;
        }
        let keep_ms = i64::from(state.keep_loaded_minutes) * 60_000;
        let idle_ms = self.deps.clock.now_ms().saturating_sub(state.last_use_ms);
        if keep_ms == 0 || state.in_use > 0 || idle_ms < keep_ms {
            return false;
        }
        tracing::info!("the voice engine was not used for a while; stopping it");
        self.retire(&mut state, errors::why::ENGINE_STOPPED);
        self.show(&mut state, VoiceEngineStatus::default());
        true
    }

    /// The watcher saw the process of server `seq` end by itself: nothing runs, and the next
    /// use starts it again.
    fn server_died(&self, seq: u64) {
        let mut state = self.state();
        if state.slot.as_ref().is_some_and(|slot| slot.seq == seq) {
            tracing::warn!("the voice engine ended by itself");
            state.slot = None;
            self.show(&mut state, VoiceEngineStatus::default());
        }
    }
}

/// The status of an engine that starts or runs `model_id` as `placement` says.
fn status_of(state: EngineState, model_id: &str, placement: Placement) -> VoiceEngineStatus {
    let (on_processor, note) = match placement {
        Placement::Card => (false, None),
        Placement::Processor(note) => (true, note),
    };
    VoiceEngineStatus {
        state,
        model_id: Some(model_id.to_owned()),
        on_processor,
        note,
        error: None,
        // What the runs say is put in by `VoiceEngine::show`.
        behind_clip: false,
    }
}

/// The status of an engine that failed with `error` for `model_id`: nothing runs.
fn failed_status(model_id: &str, error: &AppError) -> VoiceEngineStatus {
    VoiceEngineStatus {
        state: EngineState::Failed,
        model_id: Some(model_id.to_owned()),
        on_processor: false,
        note: None,
        error: Some(error.clone()),
        behind_clip: false,
    }
}

/// The one task that owns a running server: it stops it when told to, stops it when it was
/// idle for too long (checked every [`IDLE_CHECK_EVERY`] against the engine's clock), and
/// sees it end by itself. `ended` is told once the process is gone.
async fn watch_server(
    engine: Weak<VoiceEngine>,
    mut server: Box<dyn Server>,
    seq: u64,
    stop: StopSignal,
    died: CancellationToken,
    last_words: Arc<StdMutex<String>>,
    ended: watch::Sender<bool>,
) {
    let ended_by_itself = loop {
        tokio::select! {
            biased;
            () = stop.fired() => break false,
            () = server.wait_exit() => break true,
            () = tokio::time::sleep(IDLE_CHECK_EVERY) => {
                // Without an engine there is nobody to speak for.
                if engine.upgrade().is_none_or(|engine| engine.stop_if_idle(seq)) {
                    break false;
                }
            }
        }
    };
    if ended_by_itself {
        *last_words.lock().unwrap_or_else(PoisonError::into_inner) = server.last_lines();
        drop(server);
        if let Some(engine) = engine.upgrade() {
            engine.server_died(seq);
        }
        died.cancel();
    } else {
        server.stop().await;
    }
    let _ = ended.send(true);
}

// ---- the app's own ----------------------------------------------------------------------------

/// What the engine asks of the app, as the app answers it: `llama-server` started through
/// `runtime::llama::server::start`, the graphics card as a chat load and a Studio job read
/// it, a monotonic clock, and the `voice-engine` event to the main window.
pub fn app_deps(app: AppHandle) -> EngineDeps {
    EngineDeps {
        servers: Arc::new(AppServers(app.clone())),
        card: Arc::new(AppCard(app.clone())),
        clock: Arc::new(app_clock()),
        sink: Arc::new(AppSink(app)),
    }
}

/// How long a voice model may take to load: three minutes, plus one for each GB of its two
/// files, at most 15 minutes. The shape of a chat model's limit, and more generous: a voice
/// model loads on the processor exactly when the computer is busy, where a cold load of a
/// model of 1 to 1.5 GB took up to 53 seconds with one thread (12 seconds warm). The status
/// says "starting" meanwhile.
pub(crate) fn load_timeout(files_bytes: u64) -> Duration {
    Duration::from_secs((180 + (files_bytes / 1_000_000_000) * 60).min(900))
}

/// Where one of a voice model's files is, by the shape of its recorded path whatever `local`
/// says (Task RW3): a path recorded from the root is joined as `Path::join` joins it (a whole
/// path stays as it is); a relative one (a row recorded before Task RW3) is in the models
/// folder, joined one segment at a time, as a download's destination is, so on Windows both are
/// spelled with the same separators and compare equal as text.
pub(crate) fn file_path(models_dir: &Path, file: &VoiceFile) -> PathBuf {
    let recorded = Path::new(&file.path);
    if recorded.has_root() || recorded.is_absolute() {
        return models_dir.join(recorded);
    }
    let mut path = models_dir.to_path_buf();
    path.extend(file.path.split('/').filter(|s| !s.is_empty()));
    path
}

/// The launch of a voice model on `candidate`: the backbone with its speech file as the
/// projector, on the candidate's graphics device with every layer there (a model that does
/// not fit fails, and the engine tries the processor), or on the processor with no device.
/// Nothing of the chat's own is set: no thinking budget, Save memory, Keep in memory or Fine
/// control but the thread count.
pub(crate) fn launch_config(
    candidate: &Candidate,
    backbone: PathBuf,
    mmproj: PathBuf,
    port: u16,
    api_key: String,
    threads: u16,
) -> LaunchConfig {
    let gpu = if candidate.backend.kind == BackendKind::Cpu {
        GpuUse::Off
    } else {
        GpuUse::All
    };
    LaunchConfig {
        mmproj: Some(mmproj),
        device: candidate.device.clone(),
        gpu,
        hip_visible_devices: candidate.hip_visible_devices.clone(),
        cache_ram_mib: VOICE_CACHE_RAM_MIB,
        fine: FineLaunch {
            threads: Some(threads),
            ..FineLaunch::default()
        },
        ..LaunchConfig::new(backbone, VOICE_CTX, port, api_key)
    }
}

/// The last of the engine's own lines, the model's files named by file name only.
pub(crate) fn last_lines(tail: &[String], files: &[PathBuf; 2]) -> String {
    let from = tail.len().saturating_sub(LAST_LINES);
    without_paths(
        &tail[from..].join("\n"),
        &[files[0].as_path(), files[1].as_path()],
    )
}

/// Where `launch`'s two files are ([`file_path`]), or why it cannot start when one of them is not
/// there ([`missing_files`]): what the app's servers find before a start.
pub(crate) fn launch_files(models_dir: &Path, launch: &Launch) -> AppResult<[PathBuf; 2]> {
    let files = [
        file_path(models_dir, &launch.backbone),
        file_path(models_dir, &launch.mmproj),
    ];
    match missing_files(launch, &files) {
        Some(missing) => Err(missing),
        None => Ok(files),
    }
}

/// Why `launch` cannot start when one of its two `files` (where [`file_path`] finds them) is
/// not there: a person's own file is not where they keep it ([`errors::local_files_missing`]),
/// a downloaded one is gone from the models folder ([`errors::model_files_missing`]). `None`
/// when both are there.
fn missing_files(launch: &Launch, files: &[PathBuf; 2]) -> Option<AppError> {
    let mut missing = [&launch.backbone, &launch.mmproj]
        .into_iter()
        .zip(files)
        .filter(|(_, path)| !path.is_file())
        .peekable();
    missing.peek()?;
    Some(if missing.any(|(file, _)| file.local) {
        errors::local_files_missing()
    } else {
        errors::model_files_missing()
    })
}

/// Where the voice engine's server starts, on the card or on the processor, from the probes
/// `backends` gives (`true` probes again; the app's are cached). The cache can hold a probe that
/// failed once (the first start's malware scan on macOS outlasted its wait), so with no
/// backend in it the probes are made again, once. With none still, [`errors::no_runtime`].
pub(crate) async fn voice_candidate<F, Probed>(
    on_card: bool,
    mut backends: F,
) -> AppResult<Candidate>
where
    F: FnMut(bool) -> Probed,
    Probed: std::future::Future<Output = Vec<(runtime::Backend, runtime::ProbeResult)>>,
{
    let pick = |found: &[(runtime::Backend, runtime::ProbeResult)]| {
        let (card, processor) = crate::runtime_manager::voice_candidates(found);
        if on_card { card } else { processor }
    };
    if let Some(candidate) = pick(&backends(false).await) {
        return Ok(candidate);
    }
    tracing::info!(on_card, "no backend for the voice engine; probing again");
    pick(&backends(true).await).ok_or_else(|| {
        errors::no_runtime(if on_card {
            "no backend for the graphics card after a fresh probe"
        } else {
            "no backend for the processor after a fresh probe"
        })
    })
}

/// The app's servers: the pinned `llama-server`.
struct AppServers(AppHandle);

#[async_trait]
impl Servers for AppServers {
    async fn start(&self, launch: &Launch) -> AppResult<Box<dyn Server>> {
        let Some(state) = self.0.try_state::<AppState>() else {
            return Err(errors::engine_not_started("the app is still starting"));
        };
        let models_dir = crate::hub::models_dir(&self.0).await;
        let files = launch_files(&models_dir, launch)?;
        // The probes a chat load reads: cached, so nothing is probed here but the first time,
        // and again when the cache holds no backend to start on.
        let candidate = voice_candidate(launch.on_card, |reprobe| {
            let runtime = state.runtime.clone();
            async move { runtime.backends(reprobe).await }
        })
        .await?;
        let port = runtime::free_loopback_port()
            .map_err(|e| errors::engine_not_started(format!("no free port: {e}")))?;
        let threads = voice_threads(physical_cores(
            usage::logical_processors(),
            cfg!(target_arch = "x86_64"),
        ));
        let spec = StartSpec {
            backend: candidate.backend.clone(),
            launch: launch_config(
                &candidate,
                files[0].clone(),
                files[1].clone(),
                port,
                runtime::random_api_key(),
                threads,
            ),
            load_timeout: load_timeout(launch.backbone.size.saturating_add(launch.mmproj.size)),
        };
        // The server's events must be drained; the engine reads its last lines when it needs
        // them, and nothing else of them.
        let (events, mut heard) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move { while heard.recv().await.is_some() {} });
        let server = runtime::start(spec, events).await.map_err(|error| {
            let lines = last_lines(error.stderr_tail(), &files);
            errors::engine_not_started(format!("{:?}\n\n{lines}", error.failure()))
        })?;
        // Recorded in the voice engine's own slot, so the chat model's server stays recorded.
        let pid = server.pid();
        if let Some(pid) = pid {
            crate::children::track_voice(&self.0, pid, &candidate.backend.server);
        }
        tracing::info!(
            model = %launch.model_id,
            backend = %candidate.backend.kind,
            threads,
            "the voice engine's server started"
        );
        Ok(Box::new(AppServer {
            app: self.0.clone(),
            server: Some(server),
            pid,
            files,
        }))
    }

    async fn speech_info(&self, base_url: &str, api_key: &str) -> Result<SpeechInfo, TtsError> {
        runtime::llama::tts::speech_info(base_url, api_key).await
    }

    async fn speak(
        &self,
        base_url: &str,
        api_key: &str,
        request: &TtsRequest,
        timeout: Duration,
    ) -> Result<Vec<u8>, TtsError> {
        runtime::llama::tts::speak(base_url, api_key, request, timeout).await
    }
}

/// The voice engine's `llama-server`. Dropping it ends the process and forgets it in the
/// crash registry.
struct AppServer {
    app: AppHandle,
    /// `None` once it was stopped.
    server: Option<RunningServer>,
    /// The process, as the crash registry recorded it.
    pid: Option<u32>,
    /// The model's two files, for [`last_lines`].
    files: [PathBuf; 2],
}

#[async_trait]
impl Server for AppServer {
    fn base_url(&self) -> String {
        self.server
            .as_ref()
            .map(RunningServer::base_url)
            .unwrap_or_default()
    }

    fn api_key(&self) -> String {
        self.server
            .as_ref()
            .map(|server| server.api_key().to_owned())
            .unwrap_or_default()
    }

    async fn wait_exit(&mut self) {
        if let Some(server) = self.server.as_mut() {
            server.wait_exit().await;
        }
    }

    fn last_lines(&self) -> String {
        self.server
            .as_ref()
            .map(|server| last_lines(&server.stderr_tail(), &self.files))
            .unwrap_or_default()
    }

    async fn stop(mut self: Box<Self>) {
        if let Some(server) = self.server.take() {
            server.stop().await;
        }
    }
}

impl Drop for AppServer {
    /// Stopped, ended by itself or given up: the process is ended first (dropping the server
    /// ends it), then the crash registry forgets it. A newer server's record stays.
    fn drop(&mut self) {
        drop(self.server.take());
        if let Some(pid) = self.pid {
            crate::children::untrack_voice(&self.app, pid);
        }
    }
}

/// The app's graphics card: the device a chat load would use, its free memory as a Studio job
/// reads it (the probe, corrected for the chat model loaded now), and the lease a Studio job
/// holds.
pub(crate) struct AppCard(pub(crate) AppHandle);

#[async_trait]
impl Card for AppCard {
    async fn now(&self) -> CardNow {
        let Some(state) = self.0.try_state::<AppState>() else {
            return CardNow {
                free_bytes: None,
                chat_on_card: false,
                studio_working: false,
            };
        };
        let lease = self
            .0
            .try_state::<Arc<GpuLease>>()
            .map(|lease| lease.inner().clone());
        // A chat model that passed Studio's gate and has not started its server yet is about
        // to take the card, and the card does not show it: read once it does. That load
        // stopped an engine on the card before, so nothing of Voice's is counted either.
        if let Some(lease) = &lease {
            lease.chat_loads_settled().await;
        }
        let found = state.runtime.backends(false).await;
        let (card, _) = crate::runtime_manager::voice_candidates(&found);
        let free_bytes = match card {
            None => None,
            Some(_) => match AppHardware(self.0.clone()).target().await.0 {
                Target::Gpu { free_bytes, .. } => Some(free_bytes),
                Target::AppleUnified {
                    working_set_bytes, ..
                } => Some(working_set_bytes),
                Target::Cpu { .. } => None,
            },
        };
        CardNow {
            free_bytes,
            chat_on_card: state.runtime.device_bytes().is_some(),
            studio_working: lease.is_some_and(|lease| lease.holds_card()),
        }
    }
}

/// The clock the app's engine counts its idle time on (Task FW1: a monotonic one).
pub(crate) fn app_clock() -> MonotonicClock {
    MonotonicClock(std::time::Instant::now())
}

/// A monotonic clock, in milliseconds since it was made: it never goes back, and a change of
/// the system's time does not move it.
pub(crate) struct MonotonicClock(std::time::Instant);

impl Clock for MonotonicClock {
    fn now_ms(&self) -> i64 {
        i64::try_from(self.0.elapsed().as_millis()).unwrap_or(i64::MAX)
    }
}

/// The app's sink: the `voice-engine` event to the main window.
struct AppSink(AppHandle);

impl StatusSink for AppSink {
    fn status(&self, status: &VoiceEngineStatus) {
        let _ = self
            .0
            .emit_to(crate::MAIN_WINDOW, ENGINE_EVENT, status.clone());
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
pub(crate) mod tests;
