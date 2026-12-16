//! Clips with a fake voice engine: what each piece asks of the engine, the file that comes
//! out, what the card is told, cancel, failure, the queue, start-up, and what is refused.

use std::collections::VecDeque;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use runtime::llama::tts::TtsRequest;
use store::{ClipState, Store, VoiceClipRow, VoiceFile, VoiceModelRow, VoiceRow, VoiceSource};
use tokio::sync::{Notify, mpsc, watch};
use tokio_util::sync::CancellationToken;
use voice::wav::{self, Pcm};

use super::*;
use crate::error::{AppError, AppResult};
use crate::studio::test_support::Scratch;
use crate::voice::dto::{VoiceChoice, VoiceClip, VoiceClipSound, VoiceClipState};
use crate::voice::errors::{self, notes};

/// The fake engine's samples a second.
pub(crate) const RATE: u32 = 24_000;
/// How long a piece is unless a test says otherwise.
pub(crate) const PIECE_SECONDS: f64 = 0.5;

// ---- the fake engine -----------------------------------------------------------------------

/// How the fake engine answers one request.
pub(crate) enum Answer {
    /// Sound this many seconds long; each sample is the request's number (1, 2, …), so the
    /// pieces can be told apart in a joined file.
    Sound(f64),
    /// This error.
    Fail(AppError),
    /// Nothing until the request is dropped; then `voice_cancelled`, as the engine ends it.
    UntilCancelled,
    /// Sound once `go` is told (or `voice_cancelled` if the request is dropped first).
    Hold(Arc<Notify>),
    /// The engine gave way to a chat model while it spoke this.
    GaveWay,
    /// A fault in the app while this is asked.
    Panic,
}

/// A voice engine that answers as it is told and remembers what it was asked.
pub(crate) struct FakeSpeaker {
    asked: StdMutex<Vec<(String, TtsRequest)>>,
    answers: StdMutex<VecDeque<Answer>>,
    calls: watch::Sender<usize>,
}

impl FakeSpeaker {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            asked: StdMutex::new(Vec::new()),
            answers: StdMutex::new(VecDeque::new()),
            calls: watch::Sender::new(0),
        })
    }

    /// The next requests are answered so, in order; after them, [`PIECE_SECONDS`] of sound.
    pub(crate) fn answer(&self, answers: impl IntoIterator<Item = Answer>) {
        self.answers.lock().unwrap().extend(answers);
    }

    /// Each request: the model's id and the request.
    pub(crate) fn asked(&self) -> Vec<(String, TtsRequest)> {
        self.asked.lock().unwrap().clone()
    }

    /// The text of each request.
    pub(crate) fn inputs(&self) -> Vec<String> {
        self.asked().into_iter().map(|(_, r)| r.input).collect()
    }

    /// Returns once `n` requests were made.
    pub(crate) async fn until_asked(&self, n: usize) {
        let mut calls = self.calls.subscribe();
        soon(calls.wait_for(|made| *made >= n)).await.unwrap();
    }
}

/// `seconds` of sound whose every sample is `value`, as the engine's WAV file.
pub(crate) fn sound(value: usize, seconds: f64) -> Vec<u8> {
    wav::write(&Pcm {
        rate: RATE,
        samples: vec![value as i16; samples(seconds)],
    })
}

fn samples(seconds: f64) -> usize {
    (seconds * f64::from(RATE)).round() as usize
}

#[async_trait]
impl Speaker for FakeSpeaker {
    async fn speak(
        &self,
        model: &VoiceModelRow,
        request: TtsRequest,
        cancel: CancellationToken,
    ) -> AppResult<Vec<u8>> {
        let n = {
            let mut asked = self.asked.lock().unwrap();
            asked.push((model.id.clone(), request));
            asked.len()
        };
        self.calls.send_replace(n);
        let answer = self.answers.lock().unwrap().pop_front();
        match answer.unwrap_or(Answer::Sound(PIECE_SECONDS)) {
            Answer::Sound(seconds) => Ok(sound(n, seconds)),
            Answer::Fail(e) => Err(e),
            Answer::UntilCancelled => {
                cancel.cancelled().await;
                Err(errors::cancelled(errors::why::BY_REQUEST))
            }
            Answer::Hold(go) => tokio::select! {
                () = go.notified() => Ok(sound(n, PIECE_SECONDS)),
                () = cancel.cancelled() => Err(errors::cancelled(errors::why::BY_REQUEST)),
            },
            Answer::GaveWay => Err(errors::cancelled(errors::why::GAVE_WAY)),
            Answer::Panic => panic!("a fault in the app, as a test asks"),
        }
    }
}

/// The `voice-clip` events, in the order they were sent.
struct Events(mpsc::UnboundedSender<VoiceClip>);

impl ClipSink for Events {
    fn clip(&self, clip: &VoiceClip) {
        let _ = self.0.send(clip.clone());
    }
}

/// `what`, or a failed test after 30 seconds: only a guard, nothing waits for time.
pub(crate) async fn soon<F: Future>(what: F) -> F::Output {
    tokio::time::timeout(Duration::from_secs(30), what)
        .await
        .expect("it did not happen within 30 seconds")
}

// ---- models, voices, rows ------------------------------------------------------------------

fn model(id: &str, name: &str, family: &str, clones: bool) -> VoiceModelRow {
    let file = |name: &str| VoiceFile {
        path: format!("ggml-org/voices/{id}/{name}"),
        size: 1000,
        sha256: "0".repeat(64),
        local: false,
    };
    VoiceModelRow {
        id: id.to_owned(),
        catalog_id: None,
        name: name.to_owned(),
        family: family.to_owned(),
        clones,
        tried: true,
        voices: None,
        default_voice: None,
        languages: Vec::new(),
        size_bytes: 2000,
        source: VoiceSource::Catalog,
        repo: None,
        revision: None,
        backbone: file("backbone.gguf"),
        mmproj: file("mmproj.gguf"),
        licence_json: None,
        added_at: "2026-11-30T09:15:02.123Z".to_owned(),
    }
}

/// Kokoro: its own voices, a default one, no cloning.
pub(crate) fn kokoro() -> VoiceModelRow {
    VoiceModelRow {
        voices: Some(vec!["af_heart".into(), "am_adam".into()]),
        default_voice: Some("af_heart".into()),
        ..model("kokoro", "Kokoro 82M", "kokoro", false)
    }
}

/// Soprano: one voice of its own, not read yet.
pub(crate) fn soprano() -> VoiceModelRow {
    model("soprano", "Soprano", "soprano", false)
}

/// Chatterbox Turbo: clones, one voice of its own ("default", the cloning check found), and
/// English.
pub(crate) fn chatterbox() -> VoiceModelRow {
    VoiceModelRow {
        voices: Some(vec!["default".into()]),
        languages: vec!["en".into()],
        ..model("chatterbox", "Chatterbox Turbo", "chatterbox", true)
    }
}

/// Qwen3-TTS: clones, no voices of its own, the ten languages it takes.
pub(crate) fn qwen() -> VoiceModelRow {
    VoiceModelRow {
        voices: Some(Vec::new()),
        languages: ["zh", "en", "de", "it", "pt", "es", "ja", "ko", "fr", "ru"]
            .map(String::from)
            .to_vec(),
        ..model("qwen", "Qwen3-TTS", "qwen3tts_gen", true)
    }
}

fn voice_row(id: &str, name: &str, language: Option<&str>) -> VoiceRow {
    VoiceRow {
        id: id.to_owned(),
        name: name.to_owned(),
        language: language.map(str::to_owned),
        transcript: Some("What the recording says.".into()),
        kind: "reference".into(),
        reference_sha256: "0".repeat(64),
        seconds: 12.0,
        sources_json: "[]".into(),
        consent_version: 1,
        consent_text: "This is my voice.".into(),
        consent_at: "2026-12-01T10:00:00.000Z".into(),
        created_at: "2026-12-01T10:00:00.000Z".into(),
    }
}

/// What a voice's reference recording holds here: its id, so a request shows whose it sent.
pub(crate) fn reference_of(id: &str) -> Vec<u8> {
    format!("the reference recording of {id}").into_bytes()
}

/// A clip row as the store keeps it, made with Kokoro.
fn clip_row(id: &str, created_at: &str, state: ClipState) -> VoiceClipRow {
    VoiceClipRow {
        id: id.to_owned(),
        text: format!("The text of {id}."),
        model_id: Some("kokoro".into()),
        model_name: "Kokoro 82M".into(),
        voice_label: "af_heart".into(),
        voice_ids_json: "[]".into(),
        seed: 7,
        rate: RATE,
        seconds: 1.0,
        state,
        pieces_done: 1,
        pieces_total: 1,
        error_json: None,
        notes_json: "[]".into(),
        file: None,
        created_at: created_at.to_owned(),
    }
}

/// A store with the four models and two voices ("Mira", English, and "Tom", Welsh), a
/// Voice folder with both voices' recordings, clips, and a fake engine.
pub(crate) struct Setup {
    pub(crate) scratch: Scratch,
    pub(crate) store: Store,
    pub(crate) speaker: Arc<FakeSpeaker>,
    clips: Arc<Clips>,
    events: mpsc::UnboundedReceiver<VoiceClip>,
}

pub(crate) async fn setup() -> Setup {
    let scratch = Scratch::new();
    let store = Store::open_in_memory().unwrap();
    for m in [kokoro(), soprano(), chatterbox(), qwen()] {
        store.insert_voice_model(m).await.unwrap();
    }
    store
        .insert_voice(voice_row("mira", "Mira", Some("en")))
        .await
        .unwrap();
    store
        .insert_voice(voice_row("tom", "Tom", Some("cy")))
        .await
        .unwrap();
    let folder = scratch.path().join("voice");
    for id in ["mira", "tom"] {
        let reference = reference_path(&folder, id);
        std::fs::create_dir_all(reference.parent().unwrap()).unwrap();
        std::fs::write(&reference, reference_of(id)).unwrap();
    }
    let speaker = FakeSpeaker::new();
    let (tx, events) = mpsc::unbounded_channel();
    let clips = Clips::new(ClipDeps {
        store: store.clone(),
        speaker: speaker.clone(),
        sink: Arc::new(Events(tx)),
        default_folder: folder,
    });
    Setup {
        scratch,
        store,
        speaker,
        clips,
        events,
    }
}

impl Setup {
    pub(crate) fn folder(&self) -> PathBuf {
        self.scratch.path().join("voice")
    }

    async fn start(&self, text: &str, model: &str, voice: VoiceChoice) -> VoiceClip {
        self.clips.start(text, model, &voice).await.unwrap()
    }

    /// Every event until clip `id` ends, the one that ends it last.
    async fn until_ended(&mut self, id: &str) -> Vec<VoiceClip> {
        let mut seen = Vec::new();
        loop {
            let clip = soon(self.events.recv()).await.expect("the events stopped");
            let ended = clip.id == id && clip.state != VoiceClipState::Working;
            seen.push(clip);
            if ended {
                return seen;
            }
        }
    }

    async fn row(&self, id: &str) -> Option<VoiceClipRow> {
        self.store.voice_clip(id).await.unwrap()
    }

    /// Clip `id`'s file on disk, as its row names it.
    async fn file(&self, id: &str) -> PathBuf {
        let relative = self
            .row(id)
            .await
            .unwrap()
            .file
            .expect("the clip has a file");
        self.folder().join(relative)
    }

    /// Every file under the Voice folder's `clips` and `.partial`.
    fn clip_files(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found);
                } else {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.folder().join("clips"), &mut found);
        walk(&self.folder().join(".partial"), &mut found);
        found
    }
}

/// `own("mira")`
fn own(id: &str) -> VoiceChoice {
    VoiceChoice::Own {
        voice_id: id.to_owned(),
    }
}

fn built_in(name: &str) -> VoiceChoice {
    VoiceChoice::BuiltIn {
        name: name.to_owned(),
    }
}

/// The runs of a sound: each value and how many samples in a row have it.
fn runs(samples: &[i16]) -> Vec<(i16, usize)> {
    let mut runs: Vec<(i16, usize)> = Vec::new();
    for &s in samples {
        match runs.last_mut() {
            Some((value, n)) if *value == s => *n += 1,
            _ => runs.push((s, 1)),
        }
    }
    runs
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

// ---- a clip from start to end --------------------------------------------------------------

#[tokio::test]
async fn a_clip_speaks_each_piece_in_order_in_its_voice_and_joins_them() {
    let mut s = setup().await;
    let text = "It was late. The door opened.\nTom: Where were you?\n\nMira: Out.";
    let started = s.start(text, "chatterbox", own("mira")).await;

    assert_eq!(started.state, VoiceClipState::Working);
    assert_eq!((started.pieces_done, started.pieces_total), (0, 4));
    assert_eq!(started.voice_label, "Mira, Tom");
    assert_eq!(started.model_name, "Chatterbox Turbo");
    assert_eq!(started.first_line, "It was late. The door opened.");
    let events = s.until_ended(&started.id).await;

    // Each piece in its voice: the reference of the voice of its line, no transcript, the
    // clip's one seed, English only for the voice that speaks it, frames for its length.
    let asked = s.speaker.asked();
    let inputs: Vec<&str> = asked.iter().map(|(_, r)| r.input.as_str()).collect();
    assert_eq!(
        inputs,
        [
            "It was late.",
            "The door opened.",
            "Where were you?",
            "Out."
        ]
    );
    let references: Vec<Option<Vec<u8>>> = asked
        .iter()
        .map(|(_, r)| r.speaker_ref_wav.clone())
        .collect();
    assert_eq!(
        references,
        [
            Some(reference_of("mira")),
            Some(reference_of("mira")),
            Some(reference_of("tom")),
            Some(reference_of("mira")),
        ]
    );
    let langs: Vec<Option<&str>> = asked.iter().map(|(_, r)| r.lang.as_deref()).collect();
    assert_eq!(langs, [Some("en"), Some("en"), None, Some("en")]);
    let frames: Vec<Option<i32>> = asked.iter().map(|(_, r)| r.n_predict).collect();
    assert_eq!(frames, [Some(188), Some(209), Some(204), Some(146)]);
    for (model, request) in &asked {
        assert_eq!(model, "chatterbox");
        assert_eq!(request.voice, None);
        assert_eq!(request.speaker_ref_text, None);
        assert_eq!(request.seed, asked[0].1.seed);
        assert!(request.seed.is_some_and(|seed| seed > 0));
    }

    // The card: one event a piece, then the end, each with a higher seq.
    let shape: Vec<(VoiceClipState, u32)> =
        events.iter().map(|c| (c.state, c.pieces_done)).collect();
    use VoiceClipState::{Done, Working};
    assert_eq!(
        shape,
        [
            (Working, 1),
            (Working, 2),
            (Working, 3),
            (Working, 4),
            (Done, 4)
        ]
    );
    let mut seq = started.seq;
    for event in &events {
        assert!(event.seq > seq, "seq {} after {seq}", event.seq);
        seq = event.seq;
    }
    assert!(events.windows(2).all(|w| w[0].seconds <= w[1].seconds));
    let done = events.last().unwrap();
    // Four half-second pieces, a quarter second after a sentence, 0.6 after the paragraph.
    assert!(near(done.seconds, 3.1), "{}", done.seconds);
    assert_eq!(done.error.as_ref().map(|e| e.code.clone()), None);
    assert!(done.notes.is_empty());

    // The file: under clips/<year-month>/, in order, with the gaps, and the AI label.
    let row = s.row(&started.id).await.unwrap();
    let month = &row.created_at[..7];
    assert_eq!(
        row.file.as_deref(),
        Some(format!("clips/{month}/{}.wav", started.id).as_str())
    );
    let bytes = std::fs::read(s.file(&started.id).await).unwrap();
    let pcm = wav::parse(&bytes).unwrap();
    assert_eq!(pcm.rate, RATE);
    let half = samples(PIECE_SECONDS);
    assert_eq!(
        runs(&pcm.samples),
        [
            (1, half),
            (0, samples(0.25)),
            (2, half),
            (0, samples(0.25)),
            (3, half),
            (0, samples(0.6)),
            (4, half),
        ]
    );
    assert_eq!(
        wav::label(&bytes),
        Some((wav::SOFTWARE.to_owned(), wav::AI_COMMENT.to_owned()))
    );
    assert_eq!(s.clips.bytes(&started.id).await.unwrap(), bytes);
    assert!(
        !s.folder()
            .join(".partial")
            .join(format!("{}.wav", started.id))
            .exists()
    );
}

#[tokio::test]
async fn a_built_in_voice_is_sent_by_its_name_and_names_are_words_without_cloning() {
    let mut s = setup().await;
    let started = s
        .start("Mira: hello there.", "kokoro", built_in("am_adam"))
        .await;
    assert_eq!(started.voice_label, "am_adam");
    let events = s.until_ended(&started.id).await;
    assert_eq!(events.last().unwrap().state, VoiceClipState::Done);

    let asked = s.speaker.asked();
    assert_eq!(asked.len(), 1);
    let (model, request) = &asked[0];
    assert_eq!(model, "kokoro");
    assert_eq!(request.input, "Mira: hello there.");
    assert_eq!(request.voice.as_deref(), Some("am_adam"));
    assert_eq!(request.speaker_ref_wav, None);
    assert_eq!(request.lang, None);
    // Kokoro's sound is not cut at a number of frames: the model keeps its own limit.
    assert_eq!(request.n_predict, None);
    assert!(events.last().unwrap().notes.is_empty());
}

#[tokio::test]
async fn the_model_s_default_voice_names_the_clip() {
    let mut s = setup().await;
    let kokoro = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    assert_eq!(kokoro.voice_label, "af_heart");
    s.until_ended(&kokoro.id).await;
    // A model whose voices are not read yet speaks in its own; the card names the model.
    let soprano = s.start("Hello.", "soprano", VoiceChoice::Default).await;
    assert_eq!(soprano.voice_label, "Soprano");
    s.until_ended(&soprano.id).await;
    // So does a cloning model that has a voice of its own, without a reference.
    let chatterbox = s.start("Hello.", "chatterbox", VoiceChoice::Default).await;
    assert_eq!(chatterbox.voice_label, "Chatterbox Turbo");
    s.until_ended(&chatterbox.id).await;

    let asked = s.speaker.asked();
    let voices: Vec<Option<String>> = asked.iter().map(|(_, r)| r.voice.clone()).collect();
    assert_eq!(voices, [Some("af_heart".to_owned()), None, None]);
    assert_eq!(asked[2].1.speaker_ref_wav, None);
}

#[tokio::test]
async fn a_name_that_matches_no_voice_is_read_as_written_and_noted() {
    let mut s = setup().await;
    let started = s
        .start("Mira: Hi.\nBob: Hello.", "chatterbox", own("tom"))
        .await;
    assert_eq!(
        started.notes,
        ["No voice called 'Bob', so that line was read as written."]
    );
    assert_eq!(started.voice_label, "Mira, Tom");
    let events = s.until_ended(&started.id).await;
    assert_eq!(events.last().unwrap().notes, started.notes);
    let asked = s.speaker.asked();
    assert_eq!(s.speaker.inputs(), ["Hi.", "Bob: Hello."]);
    assert_eq!(asked[0].1.speaker_ref_wav, Some(reference_of("mira")));
    assert_eq!(asked[1].1.speaker_ref_wav, Some(reference_of("tom")));
}

#[tokio::test]
async fn a_piece_that_ends_at_its_frame_limit_is_noted_as_maybe_cut_short() {
    let mut s = setup().await;
    // "Hello." may take 6.25 s: 157 frames at 25 a second. "Hello again." 188 frames. Both
    // pieces end at their limit; the card says so once.
    s.speaker
        .answer([Answer::Sound(157.0 / 25.0), Answer::Sound(188.0 / 25.0)]);
    let cut = s
        .start("Hello. Hello again.", "chatterbox", own("mira"))
        .await;
    let events = s.until_ended(&cut.id).await;
    assert_eq!(events.last().unwrap().notes, [notes::CUT_SHORT]);
    let row = s.row(&cut.id).await.unwrap();
    assert_eq!(row.notes_json, format!("[\"{}\"]", notes::CUT_SHORT));

    // A piece that ended well before its limit is not noted.
    s.speaker.answer([Answer::Sound(5.9)]);
    let whole = s.start("Hello.", "chatterbox", own("mira")).await;
    let events = s.until_ended(&whole.id).await;
    assert!(events.last().unwrap().notes.is_empty());
}

#[test]
fn a_piece_gets_frames_for_how_long_it_may_take_to_say() {
    // Its characters / 12 seconds, 2.5 times that plus 5 seconds, at the family's rate.
    assert_eq!(n_predict("chatterbox", 12), Some(188));
    assert_eq!(n_predict("qwen3tts_gen", 12), Some(94));
    assert_eq!(n_predict("qwen3tts_gen", 300), Some(844));
    // Never more than 1500 frames.
    assert_eq!(n_predict("chatterbox", 300), Some(MAX_FRAMES));
    assert_eq!(MAX_FRAMES, 1500);
    // A family whose frames are not known keeps the model's own limit.
    assert_eq!(n_predict("kokoro", 300), None);
    assert_eq!(n_predict("soprano", 12), None);
}

#[test]
fn lang_is_sent_only_when_the_model_lists_the_voice_s_language() {
    let voice = |language: Option<&str>| SpokenIn::Own {
        id: "v".into(),
        name: "V".into(),
        language: language.map(str::to_owned),
    };
    let reference = reference_of("v");
    let lang = |model: &VoiceModelRow, language: Option<&str>| {
        request(model, &voice(language), Some(&reference), "Hi.", 7).lang
    };
    assert_eq!(lang(&qwen(), Some("de")).as_deref(), Some("de"));
    // Qwen3-TTS refuses a language outside its ten.
    assert_eq!(lang(&qwen(), Some("cy")), None);
    assert_eq!(lang(&qwen(), None), None);
    assert_eq!(lang(&chatterbox(), Some("de")), None);

    let sent = request(&qwen(), &voice(Some("de")), Some(&reference), "Hi.", 7);
    assert_eq!(sent.speaker_ref_wav, Some(reference));
    assert_eq!(sent.speaker_ref_text, None);
    assert_eq!(sent.voice, None);
    assert_eq!(sent.seed, Some(7));
}

#[tokio::test]
async fn a_piece_the_engine_gave_way_on_is_asked_again() {
    let mut s = setup().await;
    s.speaker.answer([Answer::GaveWay]);
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    let events = s.until_ended(&started.id).await;
    assert_eq!(events.last().unwrap().state, VoiceClipState::Done);
    assert_eq!(s.speaker.inputs(), ["Hello.", "Hello."]);
}

/// Task X1: the engine stopping while it speaks a clip, a second time, keeps the clip's own
/// next step (read aloud has another, speak_tests.rs).
#[tokio::test]
async fn the_engine_stopping_while_speaking_a_clip_says_to_make_it_again() {
    let mut s = setup().await;
    let stopped = errors::engine_stopped_speaking("the engine's last lines");
    s.speaker.answer([Answer::Fail(stopped.clone())]);
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    let events = s.until_ended(&started.id).await;

    let error = events
        .last()
        .unwrap()
        .error
        .clone()
        .expect("the card says why");
    assert_eq!(error.code, stopped.code);
    assert_eq!(
        error.message,
        "The voice engine stopped while it was speaking."
    );
    assert_eq!(
        error.next_step,
        "Make it again. If it keeps happening, try a smaller model."
    );
}

/// 0.3.0 (Task RW1, R2-36): a clip that failed says to make it again, which its card offers
/// (*Make again*), never "Try again", which it has no button for: the engine that could not
/// start, no whole answer, and a sound that could not be read.
#[tokio::test]
async fn a_failed_clip_s_next_step_names_make_again_which_its_card_offers() {
    for (failure, next) in [
        (
            errors::engine_not_started("its lines"),
            "Make it again, or pick a smaller model.",
        ),
        (
            errors::speech_not_finished("timed out"),
            "Make it again. If it keeps happening, try a smaller model.",
        ),
        (
            errors::sound_unreadable("not a WAV file"),
            "Make it again. If it keeps happening, try another model.",
        ),
    ] {
        let mut s = setup().await;
        s.speaker.answer([Answer::Fail(failure.clone())]);
        let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
        let events = s.until_ended(&started.id).await;
        let error = events
            .last()
            .unwrap()
            .error
            .clone()
            .expect("the card says why");
        assert_eq!(
            (error.message.as_str(), error.next_step.as_str()),
            (failure.message.as_str(), next)
        );
        // The row keeps the same words, so the card says it again when Voice is opened.
        let page = s.clips.page(None).await.unwrap();
        assert_eq!(page.clips[0].error.as_ref().unwrap().next_step, next);
    }
}

#[tokio::test]
async fn a_clip_stopped_by_the_engine_and_not_by_the_person_fails_and_says_why() {
    // The engine was stopped at the second piece (Stop in Settings, an update), or it gave
    // way to a chat model at the first piece more times than a piece is asked again.
    let stopped = errors::cancelled(errors::why::ENGINE_STOPPED);
    for (answers, done, why) in [
        (
            vec![Answer::Sound(PIECE_SECONDS), Answer::Fail(stopped.clone())],
            1,
            errors::why::ENGINE_STOPPED,
        ),
        (
            (0..=GIVE_WAY_TRIES).map(|_| Answer::GaveWay).collect(),
            0,
            errors::why::GAVE_WAY,
        ),
    ] {
        let mut s = setup().await;
        s.speaker.answer(answers);
        let started = s
            .start("One. Two. Three.", "kokoro", VoiceChoice::Default)
            .await;
        let events = s.until_ended(&started.id).await;

        let ended = events.last().unwrap();
        assert_eq!(
            (ended.state, ended.pieces_done),
            (VoiceClipState::Failed, done),
            "{why}"
        );
        let error = ended.error.as_ref().expect("the card says why");
        assert_eq!(
            (
                error.code.as_str(),
                error.message.as_str(),
                error.details.as_str()
            ),
            (errors::CANCELLED, stopped.message.as_str(), why)
        );
        let row = s.row(&started.id).await.expect("the clip is kept");
        assert_eq!(row.state, ClipState::Failed, "{why}");
    }
}

// ---- cancel and failure --------------------------------------------------------------------

#[tokio::test]
async fn cancelling_at_the_second_of_five_pieces_keeps_the_first_as_a_stopped_clip() {
    let mut s = setup().await;
    s.speaker
        .answer([Answer::Sound(PIECE_SECONDS), Answer::UntilCancelled]);
    let started = s
        .start(
            "One. Two. Three. Four. Five.",
            "kokoro",
            VoiceChoice::Default,
        )
        .await;
    s.speaker.until_asked(2).await;
    s.clips.cancel(&started.id).await.unwrap();
    let events = s.until_ended(&started.id).await;

    let shape: Vec<(VoiceClipState, u32)> =
        events.iter().map(|c| (c.state, c.pieces_done)).collect();
    assert_eq!(
        shape,
        [(VoiceClipState::Working, 1), (VoiceClipState::Stopped, 1)]
    );
    let stopped = events.last().unwrap();
    assert_eq!(stopped.pieces_total, 5);
    assert!(near(stopped.seconds, PIECE_SECONDS));
    assert_eq!(stopped.error.as_ref().map(|e| e.code.clone()), None);
    // No piece is asked after the cancel.
    assert_eq!(s.speaker.inputs(), ["One.", "Two."]);
    let pcm = wav::parse(&s.clips.bytes(&started.id).await.unwrap()).unwrap();
    assert_eq!(runs(&pcm.samples), [(1, samples(PIECE_SECONDS))]);
    assert_eq!(s.row(&started.id).await.unwrap().state, ClipState::Stopped);
}

#[tokio::test]
async fn cancelling_before_a_piece_is_made_forgets_the_clip_and_tells_its_card() {
    let mut s = setup().await;
    s.speaker.answer([Answer::UntilCancelled]);
    let started = s.start("One. Two.", "kokoro", VoiceChoice::Default).await;
    s.speaker.until_asked(1).await;
    s.clips.cancel(&started.id).await.unwrap();
    let events = s.until_ended(&started.id).await;

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].state, VoiceClipState::Stopped);
    assert_eq!(events[0].pieces_done, 0);
    assert!(events[0].seq > started.seq);
    assert!(s.row(&started.id).await.is_none());
    assert!(s.clips.page(None).await.unwrap().clips.is_empty());
    assert!(s.clip_files().is_empty());
}

#[tokio::test]
async fn a_failure_at_the_third_piece_keeps_two_as_a_failed_clip_with_the_error() {
    let mut s = setup().await;
    let refused = errors::request_refused("HTTP 500");
    s.speaker.answer([
        Answer::Sound(PIECE_SECONDS),
        Answer::Sound(PIECE_SECONDS),
        Answer::Fail(refused.clone()),
    ]);
    let started = s
        .start(
            "One. Two. Three. Four. Five.",
            "kokoro",
            VoiceChoice::Default,
        )
        .await;
    let events = s.until_ended(&started.id).await;

    let shape: Vec<(VoiceClipState, u32)> =
        events.iter().map(|c| (c.state, c.pieces_done)).collect();
    use VoiceClipState::{Failed, Working};
    assert_eq!(shape, [(Working, 1), (Working, 2), (Failed, 2)]);
    let failed = events.last().unwrap();
    let error = failed.error.as_ref().expect("the card shows the error");
    assert_eq!(
        (&error.code, &error.message, &error.next_step),
        (&refused.code, &refused.message, &refused.next_step)
    );
    assert!(near(failed.seconds, 1.25));
    assert_eq!(s.speaker.inputs(), ["One.", "Two.", "Three."]);
    let pcm = wav::parse(&s.clips.bytes(&started.id).await.unwrap()).unwrap();
    let half = samples(PIECE_SECONDS);
    assert_eq!(
        runs(&pcm.samples),
        [(1, half), (0, samples(0.25)), (2, half)]
    );
}

/// Each event of clip `started` is newer than the one before it, so the card keeps every one.
fn each_newer(started: &VoiceClip, events: &[VoiceClip]) {
    let mut seq = started.seq;
    for event in events {
        assert!(event.seq > seq, "seq {} after {seq}", event.seq);
        seq = event.seq;
    }
}

#[tokio::test]
async fn a_clip_whose_file_cannot_be_written_fails_and_its_card_takes_the_failure() {
    let mut s = setup().await;
    // Where the clips go is a file, so the clip's file cannot be made (as with a full disk).
    std::fs::write(s.folder().join("clips"), b"not a folder").unwrap();
    let started = s
        .start("One. Two. Three.", "kokoro", VoiceChoice::Default)
        .await;
    let events = s.until_ended(&started.id).await;

    // Nothing was kept, so the card offers no sound to play.
    let shape: Vec<(VoiceClipState, u32)> =
        events.iter().map(|c| (c.state, c.pieces_done)).collect();
    use VoiceClipState::{Failed, Working};
    assert_eq!(
        shape,
        [(Working, 1), (Working, 2), (Working, 3), (Failed, 0)]
    );
    each_newer(&started, &events);
    let failed = events.last().unwrap();
    assert_eq!(
        failed.error.as_ref().map(|e| e.code.as_str()),
        Some("voice_clip_not_saved")
    );
    assert_eq!(failed.seconds, 0.0);
    // A page read later says the same as the last event.
    let page = s.clips.page(None).await.unwrap();
    assert_eq!(
        (page.clips[0].state, page.clips[0].seq),
        (Failed, failed.seq)
    );
    assert_eq!(s.row(&started.id).await.unwrap().file, None);
    let missing = s.clips.bytes(&started.id).await.unwrap_err();
    assert_eq!(missing.code, "voice_clip_missing");
    assert!(s.clip_files().is_empty(), "{:?}", s.clip_files());
}

#[tokio::test]
async fn a_voice_whose_recording_is_missing_fails_the_clip_before_speaking() {
    let mut s = setup().await;
    std::fs::remove_file(reference_path(&s.folder(), "mira")).unwrap();
    let started = s.start("Hello.", "chatterbox", own("mira")).await;
    let events = s.until_ended(&started.id).await;

    let failed = events.last().unwrap();
    assert_eq!(failed.state, VoiceClipState::Failed);
    assert_eq!(failed.pieces_done, 0);
    let error = failed.error.as_ref().unwrap();
    assert_eq!(error.code, "voice_audio_unreadable");
    let said = serde_json::to_string(error).unwrap();
    assert!(!said.contains("Mira") && !said.contains("mira"), "{said}");
    assert!(!said.contains(&*s.folder().to_string_lossy()), "{said}");
    assert!(s.speaker.asked().is_empty());
    assert_eq!(s.row(&started.id).await.unwrap().file, None);
}

/// Task RW3 (C-7): a voice deleted between the look at its row and the read of its recording
/// (a delete takes its row first, then its folder) is said to be gone, as a voice deleted
/// before is, not to have a recording that cannot be read. While the voice is there, a
/// recording that cannot be read says so as before, and one that can is read.
#[tokio::test]
async fn a_recording_read_after_its_voice_was_deleted_says_the_voice_is_gone() {
    let s = setup().await;
    let read = read_reference_of(&s.store, &s.folder(), "tom")
        .await
        .unwrap();
    assert!(!read.is_empty());
    std::fs::remove_file(reference_path(&s.folder(), "mira")).unwrap();
    let there = read_reference_of(&s.store, &s.folder(), "mira")
        .await
        .unwrap_err();
    assert_eq!(there.code, "voice_audio_unreadable");
    s.store.delete_voice("mira").await.unwrap();
    let gone = read_reference_of(&s.store, &s.folder(), "mira")
        .await
        .unwrap_err();
    assert_eq!(
        (gone.code.as_str(), gone.message.as_str()),
        (
            errors::voice_gone().code.as_str(),
            errors::voice_gone().message.as_str()
        )
    );
    let said = serde_json::to_string(&gone).unwrap();
    assert!(!said.contains("Mira") && !said.contains("mira"), "{said}");
}

/// Clip B, queued behind clip A (held at its first piece), once `meanwhile` has run and A has
/// ended: the events of B until it ended, and what the engine was asked.
async fn queued_behind_a_clip_while(
    s: &mut Setup,
    model: &str,
    voice: VoiceChoice,
    meanwhile: impl AsyncFnOnce(&Setup),
) -> (Vec<VoiceClip>, Vec<String>) {
    let go = Arc::new(Notify::new());
    s.speaker.answer([Answer::Hold(go.clone())]);
    let first = s.start("A one.", "kokoro", VoiceChoice::Default).await;
    s.speaker.until_asked(1).await;
    let second = s.start("B one. B two.", model, voice).await;
    meanwhile(s).await;
    go.notify_one();
    s.until_ended(&first.id).await;
    let events = s.until_ended(&second.id).await;
    (events, s.speaker.inputs())
}

#[tokio::test]
async fn a_queued_clip_whose_model_was_deleted_meanwhile_fails_as_no_model() {
    let mut s = setup().await;
    let (events, asked) =
        queued_behind_a_clip_while(&mut s, "soprano", VoiceChoice::Default, async |s| {
            s.store.delete_voice_model("soprano").await.unwrap();
        })
        .await;

    assert_eq!(
        asked,
        ["A one."],
        "nothing is asked of a model that is gone"
    );
    let failed = events.last().unwrap();
    assert_eq!(failed.state, VoiceClipState::Failed);
    assert_eq!(failed.pieces_done, 0);
    let error = failed.error.as_ref().unwrap();
    assert_eq!(error.code, "voice_no_model");
    assert_eq!(error.message, errors::no_model().message);
}

#[tokio::test]
async fn a_queued_clip_whose_voice_was_deleted_meanwhile_fails_as_voice_gone() {
    let mut s = setup().await;
    let (events, asked) = queued_behind_a_clip_while(&mut s, "chatterbox", own("tom"), async |s| {
        // As deleting a voice does: its row, then its folder.
        s.store.delete_voice("tom").await.unwrap();
        let folder = reference_path(&s.folder(), "tom");
        std::fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    })
    .await;

    assert_eq!(
        asked,
        ["A one."],
        "nothing is asked in a voice that is gone"
    );
    let failed = events.last().unwrap();
    assert_eq!(failed.state, VoiceClipState::Failed);
    let error = failed.error.as_ref().unwrap();
    assert_eq!(
        (error.code.as_str(), error.message.as_str()),
        ("not_found", errors::voice_gone().message.as_str()),
        "not that the recording could not be read"
    );
    let said = serde_json::to_string(error).unwrap();
    assert!(!said.contains("Tom") && !said.contains("tom"), "{said}");
}

// ---- one at a time -------------------------------------------------------------------------

#[tokio::test]
async fn a_second_clip_waits_its_turn_and_the_clips_are_made_in_order() {
    let mut s = setup().await;
    let go = Arc::new(Notify::new());
    s.speaker.answer([Answer::Hold(go.clone())]);
    let first = s
        .start("A one. A two.", "kokoro", VoiceChoice::Default)
        .await;
    s.speaker.until_asked(1).await;
    let second = s
        .start("B one. B two.", "kokoro", VoiceChoice::Default)
        .await;
    assert_eq!(second.state, VoiceClipState::Working);
    assert_eq!(second.pieces_done, 0);
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    assert_eq!(s.speaker.inputs(), ["A one."], "the second clip waits");

    go.notify_one();
    let events = s.until_ended(&second.id).await;
    assert_eq!(s.speaker.inputs(), ["A one.", "A two.", "B one.", "B two."]);
    let order: Vec<(&str, VoiceClipState)> = events
        .iter()
        .map(|c| (if c.id == first.id { "A" } else { "B" }, c.state))
        .collect();
    use VoiceClipState::{Done, Working};
    assert_eq!(
        order,
        [
            ("A", Working),
            ("A", Working),
            ("A", Done),
            ("B", Working),
            ("B", Working),
            ("B", Done),
        ]
    );
}

#[tokio::test]
async fn cancelling_a_clip_that_waits_its_turn_ends_it_at_once() {
    let mut s = setup().await;
    let go = Arc::new(Notify::new());
    s.speaker.answer([Answer::Hold(go.clone())]);
    let first = s.start("A one.", "kokoro", VoiceChoice::Default).await;
    s.speaker.until_asked(1).await;
    let second = s.start("B one.", "kokoro", VoiceChoice::Default).await;

    s.clips.cancel(&second.id).await.unwrap();
    let events = s.until_ended(&second.id).await;
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].state, events[0].pieces_done),
        (VoiceClipState::Stopped, 0)
    );
    assert!(s.row(&second.id).await.is_none());

    go.notify_one();
    let events = s.until_ended(&first.id).await;
    assert_eq!(events.last().unwrap().state, VoiceClipState::Done);
    assert_eq!(s.speaker.inputs(), ["A one."]);
}

#[tokio::test]
async fn a_fault_while_a_clip_is_made_fails_it_and_the_next_is_still_made() {
    let mut s = setup().await;
    s.speaker.answer([Answer::Panic]);
    let broken = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    let events = s.until_ended(&broken.id).await;
    let failed = events.last().unwrap();
    assert_eq!(failed.state, VoiceClipState::Failed);
    assert_eq!(
        failed.error.as_ref().map(|e| e.code.as_str()),
        Some("internal")
    );

    let next = s
        .start("Hello again.", "kokoro", VoiceChoice::Default)
        .await;
    let events = s.until_ended(&next.id).await;
    assert_eq!(events.last().unwrap().state, VoiceClipState::Done);
}

#[tokio::test]
async fn a_fault_after_two_pieces_fails_the_clip_and_its_card_takes_the_failure() {
    let mut s = setup().await;
    s.speaker.answer([
        Answer::Sound(PIECE_SECONDS),
        Answer::Sound(PIECE_SECONDS),
        Answer::Panic,
    ]);
    let started = s
        .start(
            "One. Two. Three. Four. Five.",
            "kokoro",
            VoiceChoice::Default,
        )
        .await;
    let events = s.until_ended(&started.id).await;

    // The two pieces went with the fault: nothing was kept, so no sound is offered.
    let shape: Vec<(VoiceClipState, u32)> =
        events.iter().map(|c| (c.state, c.pieces_done)).collect();
    use VoiceClipState::{Failed, Working};
    assert_eq!(shape, [(Working, 1), (Working, 2), (Failed, 0)]);
    each_newer(&started, &events);
    let failed = events.last().unwrap();
    assert_eq!(
        failed.error.as_ref().map(|e| e.code.as_str()),
        Some("internal")
    );
    let page = s.clips.page(None).await.unwrap();
    assert_eq!(
        (page.clips[0].state, page.clips[0].seq),
        (Failed, failed.seq)
    );
    assert_eq!(s.row(&started.id).await.unwrap().file, None);
}

// ---- start-up, save as, delete, bytes, pages -----------------------------------------------

#[tokio::test]
async fn at_start_up_a_clip_the_app_closed_on_becomes_failed() {
    let s = setup().await;
    let working = VoiceClipRow {
        pieces_done: 2,
        pieces_total: 5,
        seconds: 1.2,
        ..clip_row("closed-on", "2026-12-02T08:00:00.000Z", ClipState::Working)
    };
    s.store.insert_voice_clip(working).await.unwrap();
    let done = VoiceClipRow {
        file: Some("clips/2026-12/done.wav".into()),
        ..clip_row("done", "2026-12-02T07:00:00.000Z", ClipState::Done)
    };
    s.store.insert_voice_clip(done.clone()).await.unwrap();
    let partial = s.folder().join(".partial").join("closed-on.wav");
    std::fs::create_dir_all(partial.parent().unwrap()).unwrap();
    std::fs::write(&partial, b"half a clip").unwrap();
    // Last written more than ten minutes before the start (Task RW4).
    age(&partial, 11);

    assert_eq!(repair(&s.store).await.unwrap(), 1);
    // Review round 3 (R3-13): the start waits for the database alone; the Voice folder's
    // disk, which may be slow or not there, is swept afterwards.
    assert!(partial.exists(), "repair reads and removes no file");
    sweep(&s.store, &s.folder(), SystemTime::now())
        .await
        .unwrap();

    let row = s.row("closed-on").await.unwrap();
    assert_eq!(row.state, ClipState::Failed);
    assert_eq!(
        (row.pieces_done, row.seconds, row.file.as_deref()),
        (0, 0.0, None)
    );
    let clip = clip_dto(&row, &HashSet::new());
    let error = clip.error.unwrap();
    assert_eq!(error.message, "The app closed while this was being made.");
    assert!(!partial.exists());
    let untouched = s.row("done").await.unwrap();
    assert_eq!(
        (untouched.state, untouched.file),
        (ClipState::Done, done.file)
    );
    assert_eq!(repair(&s.store).await.unwrap(), 0);
}

#[tokio::test]
async fn at_start_up_files_left_in_partial_that_no_working_clip_owns_are_removed() {
    let s = setup().await;
    let partial = s.folder().join(".partial");
    std::fs::create_dir_all(&partial).unwrap();
    // Left by a write that failed when the app could not clean up after it.
    let left = partial.join("left-behind.wav");
    std::fs::write(&left, b"half a clip").unwrap();
    age(&left, 11);
    // Not a file the app writes there.
    let other = partial.join("notes.txt");
    std::fs::write(&other, b"not the app's").unwrap();

    assert_eq!(
        sweep(&s.store, &s.folder(), SystemTime::now())
            .await
            .unwrap(),
        1
    );
    assert!(!left.exists(), "the half-written clip is gone");
    assert!(
        other.exists(),
        "only files the app writes there are removed"
    );
}

/// Marks the file at `path` as last changed `minutes` ago.
fn age(path: &Path, minutes: u64) {
    let then = std::time::SystemTime::now() - Duration::from_secs(minutes * 60);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(then)
        .unwrap();
}

/// Task RW1: a clip's file whose row is gone, or keeps no file (the app closed between the
/// write and the record, or a delete could not remove it), is removed at start-up once it
/// is ten minutes old: another install of the app sharing the Voice folder may be writing it.
#[tokio::test]
async fn at_start_up_clip_files_no_clip_owns_are_removed_once_ten_minutes_old() {
    let s = setup().await;
    let put = |relative: &str, minutes: Option<u64>| -> PathBuf {
        let path = s.folder().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"a clip").unwrap();
        if let Some(minutes) = minutes {
            age(&path, minutes);
        }
        path
    };
    let new_id = || uuid::Uuid::new_v4().to_string();

    // A clip and its file: kept, however old.
    let done_id = new_id();
    let done_file = format!("clips/2026-11/{done_id}.wav");
    let done = VoiceClipRow {
        file: Some(done_file.clone()),
        ..clip_row(&done_id, "2026-11-02T07:00:00.000Z", ClipState::Done)
    };
    s.store.insert_voice_clip(done).await.unwrap();
    let kept = put(&done_file, Some(60));
    // A clip that keeps no file, and a file left with its id: removed.
    let failed_id = new_id();
    let failed = clip_row(&failed_id, "2026-12-02T07:00:00.000Z", ClipState::Failed);
    s.store.insert_voice_clip(failed).await.unwrap();
    let left = put(&format!("clips/2026-12/{failed_id}.wav"), Some(11));
    // A file whose clip is gone: removed.
    let orphan = put(&format!("clips/2026-12/{}.wav", new_id()), Some(11));
    // The same, changed in the last ten minutes: kept.
    let fresh = put(&format!("clips/2026-12/{}.wav", new_id()), Some(9));
    // Not files the app makes: kept.
    let not_an_id = put("clips/2026-12/notes.wav", Some(60));
    let not_in_a_month = put(&format!("clips/{}.wav", new_id()), Some(60));
    let not_a_clip = put(&format!("clips/2026-12/{}.txt", new_id()), Some(60));

    sweep(&s.store, &s.folder(), SystemTime::now())
        .await
        .unwrap();
    assert!(!left.exists(), "a file its clip does not keep goes");
    assert!(!orphan.exists(), "a file no clip owns goes");
    for stays in [&kept, &fresh, &not_an_id, &not_in_a_month, &not_a_clip] {
        assert!(stays.exists(), "{stays:?} stays");
    }
}

/// Review round 3 (R3-13): the sweep runs after the start, while a clip may already be
/// written: a file in `.partial/` changed since the app started is that clip's, and stays.
#[tokio::test]
async fn the_sweep_keeps_a_half_written_clip_from_after_the_app_started() {
    let s = setup().await;
    let partial = s.folder().join(".partial");
    std::fs::create_dir_all(&partial).unwrap();
    let before = partial.join("before.wav");
    std::fs::write(&before, b"half a clip").unwrap();
    // Ten minutes and more before the start (Task RW4).
    age(&before, 12);
    let since = partial.join("since.wav");
    std::fs::write(&since, b"a clip being written").unwrap();
    let started = SystemTime::now() - Duration::from_secs(60);

    assert_eq!(sweep(&s.store, &s.folder(), started).await.unwrap(), 1);
    assert!(!before.exists(), "left from before the start: gone");
    assert!(since.exists(), "written since the start: kept");
}

/// Task RW4 (S-4): a Voice folder on another computer can keep a clock that runs behind, so a
/// clip being written in the first minutes after the start can look older than the start. A
/// file in `.partial/` is removed only once it was last changed at least ten minutes before
/// the start, as the sweep of `clips/` waits; one changed just before it stays.
#[tokio::test]
async fn the_sweep_keeps_a_half_written_clip_changed_just_before_the_app_started() {
    let s = setup().await;
    let partial = s.folder().join(".partial");
    std::fs::create_dir_all(&partial).unwrap();
    let started = SystemTime::now();
    let put = |name: &str, before_start: Duration| -> PathBuf {
        let path = partial.join(name);
        std::fs::write(&path, b"half a clip").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(started - before_start)
            .unwrap();
        path
    };
    // Being written now, on a folder whose clock is half a minute behind.
    let just_before = put("just-before.wav", Duration::from_secs(30));
    let nine_before = put("nine-before.wav", Duration::from_secs(9 * 60));
    let left = put("left.wav", Duration::from_secs(11 * 60));

    assert_eq!(sweep(&s.store, &s.folder(), started).await.unwrap(), 1);
    assert!(just_before.exists(), "changed just before the start: kept");
    assert!(
        nine_before.exists(),
        "changed under ten minutes before: kept"
    );
    assert!(
        !left.exists(),
        "ten minutes and more before the start: gone"
    );
}

/// Task RW3 (C-3): the sweep reads the clips' files once and compares in memory, so a Voice
/// folder of many clips is swept as surely as one of a few.
#[tokio::test]
async fn the_sweep_compares_many_clip_files_with_the_clips_at_once() {
    let s = setup().await;
    let mut kept = Vec::new();
    let mut gone = Vec::new();
    for n in 0..400 {
        let id = uuid::Uuid::new_v4().to_string();
        let relative = format!("clips/2026-{:02}/{id}.wav", n % 12 + 1);
        let path = s.folder().join(&relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"a clip").unwrap();
        age(&path, 11);
        if n % 2 == 0 {
            let row = VoiceClipRow {
                file: Some(relative),
                ..clip_row(&id, "2026-11-02T07:00:00.000Z", ClipState::Done)
            };
            s.store.insert_voice_clip(row).await.unwrap();
            kept.push(path);
        } else {
            gone.push(path);
        }
    }

    assert_eq!(
        sweep(&s.store, &s.folder(), SystemTime::now())
            .await
            .unwrap(),
        200
    );
    assert!(
        kept.iter().all(|path| path.exists()),
        "each clip's file stays"
    );
    assert!(
        gone.iter().all(|path| !path.exists()),
        "each file no clip owns goes"
    );
}

#[tokio::test]
async fn unowned_clip_files_are_moved_aside_after_a_replacement() {
    let s = setup().await;
    let id = uuid::Uuid::new_v4().to_string();
    let orphan = s.folder().join(format!("clips/2026-12/{id}.wav"));
    std::fs::create_dir_all(orphan.parent().unwrap()).unwrap();
    std::fs::write(&orphan, b"wav-data").unwrap();
    age(&orphan, 15);
    let partial = s.folder().join(".partial/half.wav");
    std::fs::create_dir_all(partial.parent().unwrap()).unwrap();
    std::fs::write(&partial, b"partial").unwrap();
    age(&partial, 15);

    let mode = crate::set_aside::SweepMode::SetAside("set-aside-20261216-091500".into());
    let swept = sweep_with_mode(&s.store, &s.folder(), SystemTime::now(), &mode)
        .await
        .unwrap();
    assert_eq!(swept, 2);
    assert!(!orphan.exists());
    assert!(!partial.exists(), "partial files are still removed");
    assert!(
        s.folder()
            .join(format!("set-aside-20261216-091500/clips/2026-12/{id}.wav"))
            .is_file()
    );
    assert!(
        !s.folder()
            .join("set-aside-20261216-091500/.partial/half.wav")
            .exists()
    );
}

#[tokio::test]
async fn unowned_clip_files_are_still_removed_without_a_replacement() {
    let s = setup().await;
    let id = uuid::Uuid::new_v4().to_string();
    let orphan = s.folder().join(format!("clips/2026-12/{id}.wav"));
    std::fs::create_dir_all(orphan.parent().unwrap()).unwrap();
    std::fs::write(&orphan, b"wav-data").unwrap();
    age(&orphan, 15);

    let swept = sweep_with_mode(
        &s.store,
        &s.folder(),
        SystemTime::now(),
        &crate::set_aside::SweepMode::Delete,
    )
    .await
    .unwrap();
    assert_eq!(swept, 1);
    assert!(!orphan.exists());
}

#[test]
fn a_clip_whose_write_fails_halfway_leaves_no_partial_file() {
    let scratch = Scratch::new();
    let folder = scratch.path().join("voice");
    std::fs::create_dir_all(&folder).unwrap();
    let failed = write_clip_with(
        &folder,
        "c1",
        "clips/2026-12/c1.wav",
        &sound(1, 1.0),
        |path, bytes| {
            // Half of it is written, then the disk is full.
            std::fs::write(path, &bytes[..bytes.len() / 2])?;
            Err(std::io::Error::other("the disk is full"))
        },
    );
    assert!(failed.is_err());
    assert!(!folder.join(".partial").join("c1.wav").exists());
    assert!(!folder.join("clips").join("2026-12").join("c1.wav").exists());
}

#[test]
fn a_clip_s_file_is_synced_to_the_disk_before_it_is_given_its_name() {
    let scratch = Scratch::new();
    let folder = scratch.path().join("voice");
    std::fs::create_dir_all(&folder).unwrap();
    write_clip(&folder, "c2", "clips/2026-12/c2.wav", &sound(1, 0.5)).unwrap();
    let partial = folder.join(".partial").join("c2.wav");
    assert!(
        crate::voice::voices::was_synced(&partial),
        "a power cut after the rename never leaves a half-written clip"
    );
    assert!(
        folder
            .join("clips")
            .join("2026-12")
            .join("c2.wav")
            .is_file()
    );
    assert!(!partial.exists());
}

/// Review round 3 (R3-29): nothing that can fail sits between a clip's row and its place in
/// the queue. A database that refuses what the card is told refuses the clip before its row is
/// written, so no clip is left working that nothing makes.
#[tokio::test]
async fn a_clip_whose_card_cannot_be_told_is_refused_before_its_row_is_written() {
    let s = setup().await;
    s.clips
        .refuse_voice_ids
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let err = s
        .clips
        .start("Hello.", "kokoro", &VoiceChoice::Default)
        .await
        .unwrap_err();
    assert_eq!(err.code, "internal");
    assert!(
        s.store.voice_clips(None, 0).await.unwrap().is_empty(),
        "no working clip is left that nothing makes"
    );
    assert!(s.speaker.asked().is_empty());
}

/// Task RW1: the clip's file is written, then its row is told; when the database refuses
/// that, the file goes, and the card says the sound was not saved (not working for ever).
#[tokio::test]
async fn a_clip_whose_end_cannot_be_recorded_keeps_no_file_and_says_it_was_not_saved() {
    let mut s = setup().await;
    s.clips
        .refuse_final_record
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let started = s.start("One. Two.", "kokoro", VoiceChoice::Default).await;
    let events = s.until_ended(&started.id).await;

    let failed = events.last().unwrap();
    assert_eq!(failed.state, VoiceClipState::Failed);
    assert_eq!(failed.pieces_done, 0, "its card offers no sound");
    assert_eq!(failed.error.as_ref().unwrap().code, "voice_clip_not_saved");
    assert!(s.clip_files().is_empty(), "{:?}", s.clip_files());
    let row = s.row(&started.id).await.unwrap();
    assert_eq!((row.state, row.file), (ClipState::Failed, None));
}

#[tokio::test]
async fn save_as_copies_the_clip_to_the_chosen_place_with_its_label() {
    let mut s = setup().await;
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.until_ended(&started.id).await;
    let out = s.scratch.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let chosen = out.join("My clip.wav");
    std::fs::write(&chosen, b"a file that was there").unwrap();

    s.clips
        .save_as(&started.id, chosen.to_str().unwrap(), &[])
        .await
        .unwrap();
    let copied = std::fs::read(&chosen).unwrap();
    assert_eq!(copied, std::fs::read(s.file(&started.id).await).unwrap());
    assert_eq!(
        wav::label(&copied),
        Some((wav::SOFTWARE.to_owned(), wav::AI_COMMENT.to_owned()))
    );
    let left: Vec<_> = std::fs::read_dir(&out).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "only the copy is left in the folder");

    let refused = s
        .clips
        .save_as(&started.id, "My clip.wav", &[])
        .await
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
    std::fs::remove_file(s.file(&started.id).await).unwrap();
    let missing = s
        .clips
        .save_as(&started.id, out.join("again.wav").to_str().unwrap(), &[])
        .await
        .unwrap_err();
    assert_eq!(missing.code, "voice_clip_missing");
}

/// Task RW3 (R4-2): *Save as…* trusts no path from the webview. It goes through the export's own
/// check (`artifacts::export_target`): a place inside a folder of the app's (its data folder, or
/// the Voice folder's own `clips`, `voices` and `.partial`) and a name that does not end in
/// `.wav` are refused in the export's words, and nothing is written; a good place gets the copy.
#[tokio::test]
async fn save_as_refuses_the_apps_own_folders_and_a_name_not_ending_in_wav() {
    let mut s = setup().await;
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.until_ended(&started.id).await;
    let app_data = s.scratch.path().join("app-data");
    std::fs::create_dir_all(&app_data).unwrap();
    let db = app_data.join("app.db");
    std::fs::write(&db, b"the database").unwrap();
    let forbidden = vec![app_data.clone()];
    let folder = s.clips.folder().await;
    let out = s.scratch.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for own in ["clips", "voices", ".partial"] {
        std::fs::create_dir_all(folder.join(own)).unwrap();
    }

    let save = |path: PathBuf| {
        let clips = s.clips.clone();
        let (id, forbidden) = (started.id.clone(), forbidden.clone());
        async move { clips.save_as(&id, path.to_str().unwrap(), &forbidden).await }
    };
    for inside in [
        app_data.join("app.wav"),
        folder.join("clips").join("mine.wav"),
        folder.join("voices").join("mine.wav"),
        folder.join(".partial").join("mine.wav"),
    ] {
        let refused = save(inside.clone()).await.unwrap_err();
        assert_eq!(refused.code, "bad_request");
        assert_eq!(
            refused.message, "That folder belongs to the app. Choose another one.",
            "{inside:?}"
        );
        assert!(!inside.exists(), "nothing written at {inside:?}");
    }
    let refused = save(db.clone()).await.unwrap_err();
    assert_eq!(refused.message, "Give the file a name that ends in .wav.");
    let refused = save(out.join("clip.mp3")).await.unwrap_err();
    assert_eq!(refused.message, "Give the file a name that ends in .wav.");
    assert!(!out.join("clip.mp3").exists());
    assert_eq!(std::fs::read(&db).unwrap(), b"the database");

    save(out.join("clip.WAV")).await.unwrap();
    assert_eq!(
        std::fs::read(out.join("clip.WAV")).unwrap(),
        std::fs::read(s.file(&started.id).await).unwrap()
    );
}

/// Task RW4 (S-3): *Save as…*'s check of the place chosen asks the disk, which can wait on a
/// slow or sleeping drive. It runs off the async runtime's threads, with the copy, so the rest
/// of the app goes on meanwhile: here the test, on the runtime's only thread, lets a check that
/// waits as such a drive would go on, and the copy is made.
#[tokio::test(flavor = "current_thread")]
async fn save_as_checks_the_place_chosen_without_holding_the_apps_async_thread() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let mut s = setup().await;
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.until_ended(&started.id).await;
    let out = s.scratch.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let chosen = out.join("On a slow drive.wav");

    let (go, wait) = std::sync::mpsc::channel::<()>();
    let (asked, mut checking) = tokio::sync::mpsc::unbounded_channel::<()>();
    let let_go = Arc::new(AtomicBool::new(false));
    // A check that waits, as a slow drive does, until the test lets it go; then the export's.
    let check = {
        let let_go = let_go.clone();
        move |path: &str, ext: &str, forbidden: &[PathBuf]| {
            let _ = asked.send(());
            let_go.store(
                wait.recv_timeout(Duration::from_secs(5)).is_ok(),
                Ordering::SeqCst,
            );
            crate::artifacts::export_target(path, ext, forbidden)
        }
    };
    let saving = tokio::spawn({
        let clips = s.clips.clone();
        let (id, path) = (started.id.clone(), chosen.to_str().unwrap().to_owned());
        async move { clips.save_as_with(&id, &path, &[], check).await }
    });
    checking.recv().await.expect("the place is checked");
    let _ = go.send(());
    saving.await.unwrap().unwrap();
    assert!(
        let_go.load(Ordering::SeqCst),
        "the check held the async thread: nothing else could run while it waited"
    );
    assert_eq!(
        std::fs::read(&chosen).unwrap(),
        std::fs::read(s.file(&started.id).await).unwrap()
    );
}

#[tokio::test]
async fn deleting_a_clip_removes_its_row_and_its_file() {
    let mut s = setup().await;
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.until_ended(&started.id).await;
    let file = s.file(&started.id).await;
    assert!(file.exists());

    let deleted = s.clips.delete(&started.id).await.unwrap();
    assert_eq!(deleted.sound, VoiceClipSound::Removed);
    assert!(s.row(&started.id).await.is_none());
    assert!(!file.exists());
    // Gone already, or never there: nothing to do.
    let again = s.clips.delete(&started.id).await.unwrap();
    assert_eq!(again.sound, VoiceClipSound::NoSound);
    let never = s.clips.delete("no-such-clip").await.unwrap();
    assert_eq!(never.sound, VoiceClipSound::NoSound);
}

/// Task RW1: the row keeps the clip's file relative to the Voice folder, so a clip made before
/// the folder was changed has its sound in the earlier folder. Deleting it removes its row,
/// leaves that file where it is, and says so: nothing claims a removal that did not happen.
#[tokio::test]
async fn deleting_a_clip_made_in_an_earlier_voice_folder_says_its_sound_file_stayed_there() {
    let mut s = setup().await;
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.until_ended(&started.id).await;
    let file = s.file(&started.id).await;
    let elsewhere = s.scratch.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let mut prefs = prefs::load(&s.store).await;
    prefs.folder = Some(elsewhere.to_string_lossy().into_owned());
    prefs::save(&s.store, &prefs).await.unwrap();

    let deleted = s.clips.delete(&started.id).await.unwrap();
    assert_eq!(deleted.sound, VoiceClipSound::NotFound);
    assert!(
        s.row(&started.id).await.is_none(),
        "the row goes all the same"
    );
    assert!(file.exists(), "the earlier folder is not touched");
}

/// Chooses `drive`/voice as the Voice folder, as Settings would (it is there then), and takes
/// the drive out: the folder is gone, as on a drive that is not connected now.
async fn choose_a_folder_on_a_drive_then_take_it_out(s: &Setup, drive: &Path) -> PathBuf {
    let chosen = drive.join("voice");
    std::fs::create_dir_all(&chosen).unwrap();
    let mut prefs = prefs::load(&s.store).await;
    prefs.folder = Some(chosen.to_string_lossy().into_owned());
    prefs::save(&s.store, &prefs).await.unwrap();
    std::fs::remove_dir_all(drive).unwrap();
    chosen
}

/// Review round 3 (R3-17): a Voice folder the person chose on a drive that is not connected
/// now is not made again on the disk the app runs from. A clip is refused at once, with words
/// that say so, and nothing is recorded or made.
#[tokio::test]
async fn a_clip_is_refused_when_the_chosen_voice_folder_is_not_there() {
    let s = setup().await;
    let drive = s.scratch.path().join("usb-stick-7");
    let chosen = choose_a_folder_on_a_drive_then_take_it_out(&s, &drive).await;

    let err = s
        .clips
        .start("Hello.", "kokoro", &VoiceChoice::Default)
        .await
        .unwrap_err();
    assert_eq!(err.code, errors::FOLDER_MISSING);
    assert_eq!(err.message, "The Voice folder is not there.");
    assert_eq!(
        err.next_step,
        "Connect its drive, or choose another folder in Settings, then Voice."
    );
    assert!(
        !err.details.contains("usb-stick-7"),
        "no path in the details"
    );
    assert!(s.store.voice_clips(None, 10).await.unwrap().is_empty());
    assert!(s.speaker.asked().is_empty());
    assert!(!chosen.exists() && !drive.exists(), "nothing is made again");
}

/// Review round 3 (R3-17): the drive taken out while a clip is made: the clip fails with the
/// same words when its sound is to be written, and the folder is not made again.
#[tokio::test]
async fn a_clip_whose_chosen_voice_folder_goes_while_it_is_made_fails_and_writes_nothing() {
    let mut s = setup().await;
    let drive = s.scratch.path().join("usb-stick-7");
    let chosen = drive.join("voice");
    std::fs::create_dir_all(&chosen).unwrap();
    let mut prefs = prefs::load(&s.store).await;
    prefs.folder = Some(chosen.to_string_lossy().into_owned());
    prefs::save(&s.store, &prefs).await.unwrap();
    let go = Arc::new(Notify::new());
    s.speaker.answer([Answer::Hold(go.clone())]);
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.speaker.until_asked(1).await;
    std::fs::remove_dir_all(&drive).unwrap();
    go.notify_one();

    let ended = s.until_ended(&started.id).await.pop().unwrap();
    assert_eq!(ended.state, VoiceClipState::Failed);
    assert_eq!(
        ended.error.as_ref().map(|e| e.code.as_str()),
        Some(errors::FOLDER_MISSING)
    );
    assert_eq!(s.row(&started.id).await.unwrap().file, None);
    assert!(!chosen.exists() && !drive.exists(), "nothing is made again");
}

/// Review round 3 (R3-17): the default Voice folder is the app's own, so it is made when it
/// is not there (a first clip, or one after the person removed it).
#[tokio::test]
async fn a_clip_makes_the_default_voice_folder_when_it_is_not_there() {
    let mut s = setup().await;
    std::fs::remove_dir_all(s.folder()).unwrap();
    let started = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    let ended = s.until_ended(&started.id).await.pop().unwrap();
    assert_eq!(ended.state, VoiceClipState::Done);
    assert!(s.file(&started.id).await.is_file());
}

#[tokio::test]
async fn deleting_a_clip_that_kept_no_sound_says_there_was_none() {
    let s = setup().await;
    let failed = clip_row(
        "kept-nothing",
        "2026-12-02T07:00:00.000Z",
        ClipState::Failed,
    );
    s.store.insert_voice_clip(failed).await.unwrap();
    let deleted = s.clips.delete("kept-nothing").await.unwrap();
    assert_eq!(deleted.sound, VoiceClipSound::NoSound);
    assert!(s.row("kept-nothing").await.is_none());
}

#[tokio::test]
async fn deleting_a_clip_whose_sound_file_cannot_be_removed_says_so() {
    let s = setup().await;
    let row = VoiceClipRow {
        file: Some("clips/2026-12/stuck.wav".into()),
        ..clip_row("stuck", "2026-12-02T07:00:00.000Z", ClipState::Done)
    };
    s.store.insert_voice_clip(row).await.unwrap();
    // Not a file that can be removed: a folder in its place.
    let in_place = s.folder().join("clips").join("2026-12").join("stuck.wav");
    std::fs::create_dir_all(&in_place).unwrap();

    let deleted = s.clips.delete("stuck").await.unwrap();
    assert_eq!(deleted.sound, VoiceClipSound::NotRemoved);
    assert!(s.row("stuck").await.is_none());
    assert!(in_place.exists());
}

#[tokio::test]
async fn deleting_a_clip_being_made_stops_it_and_leaves_no_file() {
    let mut s = setup().await;
    s.speaker
        .answer([Answer::Sound(PIECE_SECONDS), Answer::UntilCancelled]);
    let doomed = s
        .start("One. Two. Three.", "kokoro", VoiceChoice::Default)
        .await;
    s.speaker.until_asked(2).await;
    s.clips.delete(&doomed.id).await.unwrap();
    assert!(s.row(&doomed.id).await.is_none());

    // The next clip is made once the deleted one has let go.
    let next = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    let events = s.until_ended(&next.id).await;
    assert_eq!(events.last().unwrap().state, VoiceClipState::Done);
    assert!(
        events
            .iter()
            .all(|c| c.id != doomed.id || c.state == VoiceClipState::Working),
        "the deleted clip's card is not brought back"
    );
    assert!(s.row(&doomed.id).await.is_none());
    assert_eq!(s.clip_files(), [s.file(&next.id).await]);
}

#[tokio::test]
async fn bytes_gives_the_clip_s_sound_and_a_missing_file_says_so() {
    let mut s = setup().await;
    s.speaker.answer([Answer::UntilCancelled]);
    let working = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.speaker.until_asked(1).await;
    let not_yet = s.clips.bytes(&working.id).await.unwrap_err();
    assert_eq!(not_yet.code, "voice_clip_missing");
    s.clips.cancel(&working.id).await.unwrap();
    s.until_ended(&working.id).await;

    let done = s.start("Hello.", "kokoro", VoiceChoice::Default).await;
    s.until_ended(&done.id).await;
    let file = s.file(&done.id).await;
    assert_eq!(
        s.clips.bytes(&done.id).await.unwrap(),
        std::fs::read(&file).unwrap()
    );
    std::fs::remove_file(&file).unwrap();
    let missing = s.clips.bytes(&done.id).await.unwrap_err();
    assert_eq!(missing.code, "voice_clip_missing");
    assert_eq!(missing.message, "This clip's sound file could not be read.");
    // Task FW2: a clip made before the Voice folder changed stays in the old one.
    assert_eq!(
        missing.next_step,
        "If you changed the Voice folder in Settings, change it back. Or make the clip again."
    );
    assert_eq!(
        s.clips.bytes("no-such-clip").await.unwrap_err().code,
        "not_found"
    );
}

#[tokio::test]
async fn a_model_known_to_have_no_voices_needs_one_before_it_was_ever_loaded() {
    let mut s = setup().await;
    // Qwen3-TTS installed but never loaded: its voices are not known yet, and its family has
    // none of its own. Soprano not loaded yet has a voice of its own, so it speaks.
    let fresh = VoiceModelRow {
        voices: None,
        ..model("qwen-fresh", "Qwen3-TTS", "qwen3tts_gen", true)
    };
    s.store.insert_voice_model(fresh).await.unwrap();

    let refused = s
        .clips
        .start("Hello.", "qwen-fresh", &VoiceChoice::Default)
        .await
        .unwrap_err();
    assert_eq!(refused.code, "voice_needs_voice");
    assert!(s.speaker.asked().is_empty());
    assert!(s.clips.page(None).await.unwrap().clips.is_empty());

    let spoken = s.start("Hello.", "soprano", VoiceChoice::Default).await;
    let events = s.until_ended(&spoken.id).await;
    assert_eq!(events.last().unwrap().state, VoiceClipState::Done);
}

#[tokio::test]
async fn a_text_of_exactly_twenty_thousand_characters_makes_a_clip() {
    let mut s = setup().await;
    s.speaker.answer([Answer::UntilCancelled]);
    let longest: String = "Ça été. ".chars().cycle().take(MAX_CLIP_CHARS).collect();
    let started = s.start(&longest, "kokoro", VoiceChoice::Default).await;
    assert_eq!(started.state, VoiceClipState::Working);
    s.speaker.until_asked(1).await;
    s.clips.cancel(&started.id).await.unwrap();
    s.until_ended(&started.id).await;
}

#[tokio::test]
async fn a_clip_row_that_names_a_file_outside_clips_answers_as_a_missing_clip() {
    let s = setup().await;
    // A broken row: its file is a voice's reference recording, and another names a file in
    // the clips folder that is not a sound file.
    let reference = reference_path(&s.folder(), "mira");
    let odd = s.folder().join("clips").join("2026-12").join("notes.txt");
    std::fs::create_dir_all(odd.parent().unwrap()).unwrap();
    std::fs::write(&odd, b"not a clip").unwrap();
    for (id, file) in [
        ("odd-voice", "voices/mira/reference.wav"),
        ("odd-text", "clips/2026-12/notes.txt"),
    ] {
        let row = VoiceClipRow {
            file: Some(file.into()),
            ..clip_row(id, "2026-12-02T07:00:00.000Z", ClipState::Done)
        };
        s.store.insert_voice_clip(row).await.unwrap();
    }
    let out = s.scratch.path().join("out");
    std::fs::create_dir_all(&out).unwrap();

    for id in ["odd-voice", "odd-text"] {
        let bytes = s.clips.bytes(id).await.unwrap_err();
        assert_eq!(bytes.code, "voice_clip_missing", "{id}");
        let saved = out.join(format!("{id}.wav"));
        let save = s
            .clips
            .save_as(id, saved.to_str().unwrap(), &[])
            .await
            .unwrap_err();
        assert_eq!(save.code, "voice_clip_missing", "{id}");
        assert!(!saved.exists(), "nothing was copied for {id}");
        s.clips.delete(id).await.unwrap();
        assert!(s.row(id).await.is_none(), "{id}");
    }
    // Deleting the rows left the files they named alone.
    assert_eq!(std::fs::read(&reference).unwrap(), reference_of("mira"));
    assert_eq!(std::fs::read(&odd).unwrap(), b"not a clip");
}

#[tokio::test]
async fn a_page_holds_thirty_clips_newest_first_and_says_where_the_next_begins() {
    let s = setup().await;
    for n in 0..31 {
        let row = clip_row(
            &format!("clip-{n:02}"),
            &format!("2026-12-01T10:00:{n:02}.000Z"),
            ClipState::Done,
        );
        s.store.insert_voice_clip(row).await.unwrap();
    }
    let first = s.clips.page(None).await.unwrap();
    assert_eq!(first.clips.len(), 30);
    assert_eq!(first.clips[0].id, "clip-30");
    assert_eq!(first.clips[29].id, "clip-01");
    let next = first.next.expect("there is a next page");
    let second = s.clips.page(Some(&next)).await.unwrap();
    let ids: Vec<&str> = second.clips.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["clip-00"]);
    assert_eq!(second.next, None);

    let refused = s.clips.page(Some("not a mark")).await.unwrap_err();
    assert_eq!(refused.code, "bad_request");
}

#[tokio::test]
async fn a_clip_spoken_in_a_voice_that_was_deleted_says_so() {
    let s = setup().await;
    let kept = VoiceClipRow {
        voice_label: "Mira".into(),
        voice_ids_json: "[\"mira\"]".into(),
        ..clip_row("kept", "2026-12-01T10:00:01.000Z", ClipState::Done)
    };
    let gone = VoiceClipRow {
        voice_label: "Ada, Mira".into(),
        voice_ids_json: "[\"ada\",\"mira\"]".into(),
        ..clip_row("gone", "2026-12-01T10:00:00.000Z", ClipState::Done)
    };
    s.store.insert_voice_clip(kept).await.unwrap();
    s.store.insert_voice_clip(gone).await.unwrap();
    let page = s.clips.page(None).await.unwrap();
    let labels: Vec<&str> = page.clips.iter().map(|c| c.voice_label.as_str()).collect();
    assert_eq!(labels, ["Mira", VOICE_DELETED]);
    assert_eq!(VOICE_DELETED, "voice deleted");
}

#[test]
fn a_card_s_heading_is_the_first_line_with_words() {
    assert_eq!(
        first_line("\n\n   It was late.  \nThe door."),
        "It was late."
    );
    let long = "a".repeat(200);
    let heading = first_line(&long);
    assert_eq!(heading.chars().count(), FIRST_LINE_CHARS);
    assert!(heading.ends_with('…'));
    assert_eq!(first_line(&"b".repeat(FIRST_LINE_CHARS)), "b".repeat(120));
}

/// Review round 3 (R3-07): a long first line is cut between what a person sees as one
/// character, never inside an emoji joined from several (a family, a flag) or between a letter
/// and its accent.
#[test]
fn a_card_s_heading_is_never_cut_inside_an_emoji_or_an_accented_letter() {
    let before = "a".repeat(FIRST_LINE_CHARS - 2);
    for (what, joined) in [
        (
            "a family emoji",
            "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        ),
        ("a letter and its accent", "e\u{301}"),
        ("a flag", "\u{1F1EC}\u{1F1E7}"),
    ] {
        let heading = first_line(&format!("{before}{joined} and more words after it"));
        assert_eq!(heading, format!("{before}\u{2026}"), "{what}");
    }
    // One that fits is kept whole.
    let fits = format!(
        "{}e\u{301} more words after it",
        "a".repeat(FIRST_LINE_CHARS - 4)
    );
    assert_eq!(
        first_line(&fits),
        format!("{}e\u{301}\u{2026}", "a".repeat(FIRST_LINE_CHARS - 4))
    );
}

// ---- what is refused -----------------------------------------------------------------------

#[tokio::test]
async fn each_refusal_says_why_and_records_nothing() {
    let mut s = setup().await;
    let refused = async |text: &str, model: &str, voice: VoiceChoice| {
        s.clips.start(text, model, &voice).await.unwrap_err()
    };
    let cases = [
        (
            "  \n\t ",
            "kokoro",
            VoiceChoice::Default,
            "voice_text_empty",
        ),
        (
            "*** ...",
            "kokoro",
            VoiceChoice::Default,
            "voice_text_empty",
        ),
        (
            "Hello.",
            "no-such-model",
            VoiceChoice::Default,
            "voice_no_model",
        ),
        ("Hello.", "kokoro", own("mira"), "voice_not_cloning"),
        ("Hello.", "chatterbox", own("no-such-voice"), "not_found"),
        ("Hello.", "kokoro", built_in("zz_nobody"), "bad_request"),
        ("Hello.", "chatterbox", built_in("af_heart"), "bad_request"),
        ("Hello.", "qwen", VoiceChoice::Default, "voice_needs_voice"),
    ];
    for (text, model, voice, code) in cases {
        let error = refused(text, model, voice).await;
        assert_eq!(error.code, code, "{text:?} with {model}");
        assert!(!error.message.is_empty() && !error.next_step.is_empty());
    }
    let needs = refused("Hello.", "qwen", VoiceChoice::Default).await;
    assert_eq!(needs.message, "This model has no voices of its own.");
    assert_eq!(needs.next_step, "Pick a voice made from your audio.");
    // A clip's text is at most 20,000 characters (not bytes: each "é" is two).
    let too_long: String = "Ça été. "
        .chars()
        .cycle()
        .take(MAX_CLIP_CHARS + 1)
        .collect();
    let long = refused(&too_long, "kokoro", VoiceChoice::Default).await;
    assert_eq!(
        (
            long.code.as_str(),
            long.message.as_str(),
            long.next_step.as_str()
        ),
        (
            "voice_text_too_long",
            "This text is too long for one clip.",
            "Split it into clips of up to 20,000 characters."
        )
    );
    assert_eq!(MAX_CLIP_CHARS, 20_000);

    assert!(s.clips.page(None).await.unwrap().clips.is_empty());
    assert!(s.speaker.asked().is_empty());
    assert!(s.events.try_recv().is_err(), "no card was told anything");
}

// ---- with the real engine ------------------------------------------------------------------

/// Clips made by the pinned llama-server and real voice models, skipped without them as
/// `crates/runtime/tests/llama_voice.rs` is: `LLAMA_SERVER_BIN`, and `TEST_VOICE_GGUF` with
/// `TEST_VOICE_MMPROJ` for a voice model (CI's is Soprano; Kokoro has voices of its own). With
/// `TEST_CLONE_GGUF` and `TEST_CLONE_MMPROJ` naming a Chatterbox model, a voice made from the
/// first model's speech is cloned too. The servers run on the processor with one or two
/// threads, as the voice engine runs on a small machine, and stop when the test ends.
#[cfg(target_os = "linux")]
mod real_engine {
    use std::time::Instant;

    use runtime::llama::tts;

    use super::*;

    /// How long one request, or one clip, may take on a busy processor.
    const TIMEOUT: Duration = Duration::from_secs(1800);

    /// The clip: two sentences, so two requests.
    const TWO_SENTENCES: &str = "The first sentence is short. The second one follows it.";

    /// Speech of about ten seconds, from which a voice is made.
    const REFERENCE_TEXT: &str = "A voice is made from a recording of five to fifteen seconds \
        of clear speech. This one was spoken by another model, so that the test needs no \
        person's voice at all.";

    fn var(name: &str) -> Option<PathBuf> {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }

    /// A voice model's server, started as the app starts one, on the processor.
    async fn server(
        bin: &Path,
        backbone: &Path,
        mmproj: &Path,
        threads: u16,
    ) -> runtime::RunningServer {
        let dir = bin.parent().expect("a folder").to_path_buf();
        let layout = runtime::RuntimeLayout {
            installed_dir: None,
            packs_dir: dir.join("no-packs-here"),
            dev_override: Some(dir),
        };
        let backend = runtime::discover(&layout)
            .into_iter()
            .find(|b| b.kind == runtime::BackendKind::Cpu)
            .expect("the processor backend next to LLAMA_SERVER_BIN");
        let (tx, _rx) = mpsc::unbounded_channel();
        let spec = runtime::StartSpec {
            backend,
            launch: runtime::LaunchConfig {
                mmproj: Some(mmproj.to_path_buf()),
                device: None,
                gpu: runtime::GpuUse::Off,
                cache_ram_mib: 0,
                fine: runtime::FineLaunch {
                    threads: Some(threads),
                    ..runtime::FineLaunch::default()
                },
                ..runtime::LaunchConfig::new(
                    backbone.to_path_buf(),
                    4096,
                    runtime::free_loopback_port().expect("a port"),
                    runtime::random_api_key(),
                )
            },
            load_timeout: Duration::from_secs(300),
        };
        match runtime::start(spec, tx).await {
            Ok(server) => server,
            Err(e) => panic!("start failed: {e}\n{}", e.stderr_tail().join("\n")),
        }
    }

    /// The real engine, asked as the voice engine asks it: dropping the request cancels it.
    struct Real {
        url: String,
        key: String,
    }

    impl Real {
        fn of(server: &runtime::RunningServer) -> Arc<Self> {
            Arc::new(Self {
                url: server.base_url(),
                key: server.api_key().to_owned(),
            })
        }
    }

    #[async_trait]
    impl Speaker for Real {
        async fn speak(
            &self,
            _model: &VoiceModelRow,
            request: TtsRequest,
            cancel: CancellationToken,
        ) -> AppResult<Vec<u8>> {
            tokio::select! {
                spoken = tts::speak(&self.url, &self.key, &request, TIMEOUT) => {
                    spoken.map_err(AppError::internal)
                }
                () = cancel.cancelled() => Err(errors::cancelled(errors::why::BY_REQUEST)),
            }
        }
    }

    /// Makes a clip of `text` with `speaker` and returns how it ended, with its file's bytes.
    async fn clip(
        store: &Store,
        folder: &Path,
        speaker: Arc<Real>,
        (text, model, voice): (&str, &str, VoiceChoice),
    ) -> (VoiceClip, Vec<u8>) {
        let (tx, mut events) = mpsc::unbounded_channel();
        let clips = Clips::new(ClipDeps {
            store: store.clone(),
            speaker,
            sink: Arc::new(Events(tx)),
            default_folder: folder.to_path_buf(),
        });
        let started = clips.start(text, model, &voice).await.unwrap();
        let ended = tokio::time::timeout(TIMEOUT, async {
            loop {
                let clip = events.recv().await.expect("the events stopped");
                if clip.id == started.id && clip.state != VoiceClipState::Working {
                    return clip;
                }
            }
        })
        .await
        .expect("the clip ended in time");
        let error = ended
            .error
            .as_ref()
            .map(|e| (&e.code, &e.message, &e.details));
        assert_eq!(ended.state, VoiceClipState::Done, "{error:?}");
        let bytes = clips.bytes(&ended.id).await.unwrap();
        (ended, bytes)
    }

    fn seconds(pcm: &Pcm) -> f64 {
        pcm.samples.len() as f64 / f64::from(pcm.rate)
    }

    fn labelled(bytes: &[u8]) -> bool {
        wav::label(bytes) == Some((wav::SOFTWARE.to_owned(), wav::AI_COMMENT.to_owned()))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_clip_is_made_by_the_real_engine_and_carries_the_ai_label() {
        let (Some(bin), Some(backbone), Some(mmproj)) = (
            var("LLAMA_SERVER_BIN"),
            var("TEST_VOICE_GGUF"),
            var("TEST_VOICE_MMPROJ"),
        ) else {
            eprintln!(
                "skipping: set LLAMA_SERVER_BIN, TEST_VOICE_GGUF and TEST_VOICE_MMPROJ to run it"
            );
            return;
        };
        let scratch = Scratch::new();
        let folder = scratch.path().join("voice");
        let store = Store::open_in_memory().unwrap();

        let loading = Instant::now();
        let first = server(&bin, &backbone, &mmproj, 1).await;
        let loaded = loading.elapsed();
        let info = tts::speech_info(&first.base_url(), first.api_key())
            .await
            .expect("what the model can do");
        assert!(info.speaks);
        let row = VoiceModelRow {
            voices: Some(info.voices.clone()),
            ..model("first", "The test voice model", "test", false)
        };
        store.insert_voice_model(row).await.unwrap();
        // One of its own voices when it has some, as Kokoro does; else the one it has.
        let voice = info
            .voices
            .first()
            .map_or(VoiceChoice::Default, |name| built_in(name));

        let making = Instant::now();
        let (made, bytes) = clip(
            &store,
            &folder,
            Real::of(&first),
            (TWO_SENTENCES, "first", voice),
        )
        .await;
        let took = making.elapsed();
        assert_eq!((made.pieces_done, made.pieces_total), (2, 2));
        let pcm = wav::parse(&bytes).expect("the clip is a WAV file");
        assert!(seconds(&pcm) > 1.0, "{} s", seconds(&pcm));
        assert!(labelled(&bytes), "the clip's file carries the AI label");
        eprintln!(
            "real engine, one thread: loaded in {:.1} s; two sentences in the voice {:?} gave \
             {:.2} s of sound at {} Hz in {:.1} s",
            loaded.as_secs_f64(),
            info.voices.first(),
            seconds(&pcm),
            pcm.rate,
            took.as_secs_f64()
        );

        let (Some(clone_backbone), Some(clone_mmproj)) =
            (var("TEST_CLONE_GGUF"), var("TEST_CLONE_MMPROJ"))
        else {
            eprintln!(
                "not cloning: set TEST_CLONE_GGUF and TEST_CLONE_MMPROJ to a Chatterbox model"
            );
            return;
        };
        // A reference of 5 to 15 seconds, spoken by the first model.
        let spoken = tts::speak(
            &first.base_url(),
            first.api_key(),
            &TtsRequest {
                input: REFERENCE_TEXT.to_owned(),
                voice: info.voices.first().cloned(),
                seed: Some(1),
                ..TtsRequest::default()
            },
            TIMEOUT,
        )
        .await
        .expect("the reference speech");
        let mut reference = wav::parse(&spoken).unwrap();
        reference.samples.truncate(15 * reference.rate as usize);
        let reference_seconds = seconds(&reference);
        assert!(reference_seconds >= 5.0, "{reference_seconds} s");
        // The first server stops before the second starts.
        drop(first);

        let loading = Instant::now();
        let cloner = server(&bin, &clone_backbone, &clone_mmproj, 2).await;
        let loaded = loading.elapsed();
        let info = tts::speech_info(&cloner.base_url(), cloner.api_key())
            .await
            .expect("what the cloning model can do");
        assert!(info.speaks);
        let row = VoiceModelRow {
            voices: Some(info.voices),
            languages: vec!["en".into()],
            ..model("cloner", "The test cloning model", "chatterbox", true)
        };
        store.insert_voice_model(row).await.unwrap();
        store
            .insert_voice(voice_row("made", "Made", Some("en")))
            .await
            .unwrap();
        let path = reference_path(&folder, "made");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, wav::write(&reference)).unwrap();

        let making = Instant::now();
        let (made, bytes) = clip(
            &store,
            &folder,
            Real::of(&cloner),
            (
                "This sentence is spoken in a voice made from a recording.",
                "cloner",
                own("made"),
            ),
        )
        .await;
        let took = making.elapsed().as_secs_f64();
        assert_eq!((made.pieces_done, made.pieces_total), (1, 1));
        assert!(made.notes.is_empty(), "the piece was not cut short");
        let pcm = wav::parse(&bytes).expect("the clip is a WAV file");
        assert!(seconds(&pcm) > 1.0, "{} s", seconds(&pcm));
        assert!(labelled(&bytes), "the clip's file carries the AI label");
        eprintln!(
            "real engine, two threads: the cloning model loaded in {:.1} s; one sentence in a \
             voice made from {reference_seconds:.1} s of speech gave {:.2} s of sound at {} Hz \
             in {took:.1} s",
            loaded.as_secs_f64(),
            seconds(&pcm),
            pcm.rate,
        );
    }
}
