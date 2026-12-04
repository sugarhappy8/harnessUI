//! Contract tests for what Voice relies on in the pinned llama-server: a voice model (a
//! backbone file and its speech file, given as `--mmproj`) starts through the same
//! [`runtime::start`] as a chat model, `GET /v1/models` says that it speaks, `GET /props`
//! lists its built-in voices, and `POST /tts` answers a WAV file, a 400 for a request it
//! cannot use, a 401 for a wrong key and a 501 when the speech file was left out
//! (`crates/runtime/src/llama/tts.rs`; ARCHITECTURE.md 7.1: every llama.cpp bump passes the
//! contract tests).
//!
//! They read `LLAMA_SERVER_BIN` (the `llama-server` executable), `TEST_VOICE_GGUF` (the
//! backbone of a small voice model) and `TEST_VOICE_MMPROJ` (its speech file) and skip with a
//! note when one is unset, so a machine without them still passes. `scripts/fetch_test_voice.py`
//! fetches the pair CI uses: Soprano 1.1 80M, which speaks English with one fixed voice at
//! 32 kHz and cannot copy a voice. The numbers below (32000 Hz, a 1024-token context, no
//! voices) are that model's.
//!
//! Every server here runs on the processor, started with the app's own flags and nothing
//! added for speech. The one choice made here is a single processor thread (`-t 1`, Fine
//! control's field), for the time the test takes where the processor is shared. Measured on
//! 4 cores that had 14 to 23 programs wanting them: the test's sentence took 92 to 415
//! seconds in four runs with llama.cpp's own thread count (no `-t`), 4.5 seconds with two
//! threads and 0.5 to 2.2 seconds with one. The time limits are long all the same.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use runtime::llama::tts::{SpeechInfo, TtsError, TtsRequest, speak, speech_info};
use runtime::{
    Backend, BackendKind, FineLaunch, GpuUse, LaunchConfig, RunningServer, RuntimeLayout,
    StartSpec, discover, free_loopback_port, random_api_key, start,
};
use tokio::sync::mpsc::unbounded_channel;

const LOAD_TIMEOUT: Duration = Duration::from_secs(180);

/// How long one sentence may take (see the top of the file).
const SPEAK_TIMEOUT: Duration = Duration::from_secs(600);

/// The rate of the test model's sound (Soprano 1.1).
const RATE: u32 = 32_000;

/// The context the test model was trained with (Soprano 1.1): the server caps `-c` to it.
const TRAINED_CTX: u32 = 1024;

struct Paths {
    bin: PathBuf,
    backbone: PathBuf,
    speech_file: PathBuf,
}

fn env_paths(test: &str) -> Option<Paths> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    match (
        var("LLAMA_SERVER_BIN"),
        var("TEST_VOICE_GGUF"),
        var("TEST_VOICE_MMPROJ"),
    ) {
        (Some(bin), Some(backbone), Some(speech_file)) => Some(Paths {
            bin,
            backbone,
            speech_file,
        }),
        _ => {
            eprintln!(
                "skipping {test}: set LLAMA_SERVER_BIN, TEST_VOICE_GGUF and TEST_VOICE_MMPROJ to run it"
            );
            None
        }
    }
}

/// The CPU backend of the directory holding `LLAMA_SERVER_BIN`, found the way the app finds
/// a development runtime.
fn cpu_backend(bin: &Path) -> Backend {
    let dir = bin
        .parent()
        .expect("LLAMA_SERVER_BIN has a parent directory")
        .to_path_buf();
    let layout = RuntimeLayout {
        installed_dir: None,
        packs_dir: dir.join("no-packs-here"),
        dev_override: Some(dir),
    };
    discover(&layout)
        .into_iter()
        .find(|backend| backend.kind == BackendKind::Cpu)
        .unwrap_or_else(|| panic!("no CPU backend next to {}", bin.display()))
}

/// The server as the app starts it (the start-up check included), on the processor, with
/// the app's own arguments and nothing added for speech. One thread: see the top of the file.
async fn app_server(paths: &Paths, speech_file: Option<&Path>) -> RunningServer {
    let (tx, _rx) = unbounded_channel();
    let spec = StartSpec {
        backend: cpu_backend(&paths.bin),
        launch: LaunchConfig {
            mmproj: speech_file.map(Path::to_path_buf),
            device: None,
            gpu: GpuUse::Off,
            cache_ram_mib: 128,
            fine: FineLaunch {
                threads: Some(1),
                ..FineLaunch::default()
            },
            ..LaunchConfig::new(
                paths.backbone.clone(),
                2048,
                free_loopback_port().expect("free port"),
                random_api_key(),
            )
        },
        load_timeout: LOAD_TIMEOUT,
    };
    match start(spec, tx).await {
        Ok(server) => server,
        Err(error) => panic!("start failed: {error}\n{}", error.stderr_tail().join("\n")),
    }
}

fn say(text: &str) -> TtsRequest {
    TtsRequest {
        input: text.to_owned(),
        ..TtsRequest::default()
    }
}

/// A short mono 16-bit WAV file of silence, as a reference clip.
fn silent_wav() -> Vec<u8> {
    let samples = 1600_u32;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1_u16.to_le_bytes()); // one channel
    wav.extend_from_slice(&16_000_u32.to_le_bytes());
    wav.extend_from_slice(&32_000_u32.to_le_bytes()); // bytes a second
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples * 2).to_le_bytes());
    wav.resize(wav.len() + samples as usize * 2, 0);
    wav
}

fn seconds(sound: &voice::wav::Pcm) -> f64 {
    sound.samples.len() as f64 / f64::from(sound.rate)
}

/// The whole of what Voice does with one voice model: start it as the app starts any model,
/// ask whether it speaks, ask for a sentence, and read what the server says to a request it
/// cannot use.
#[tokio::test(flavor = "multi_thread")]
async fn a_voice_model_starts_through_the_apps_start_and_speaks() {
    let Some(paths) = env_paths("a_voice_model_starts_through_the_apps_start_and_speaks") else {
        return;
    };
    // `start` refuses a server whose `/props` has no context size or names another file: a
    // voice model passes both checks unchanged.
    let server = app_server(&paths, Some(&paths.speech_file)).await;
    assert_eq!(
        server.props().n_ctx,
        TRAINED_CTX,
        "a context larger than the model was trained with is capped"
    );
    let (url, key) = (server.base_url(), server.api_key().to_owned());

    let info = speech_info(&url, &key).await.expect("speech info");
    assert_eq!(
        info,
        SpeechInfo {
            speaks: true,
            voices: Vec::new()
        },
        "it speaks, with one fixed voice and no list of voices"
    );

    // A fixed seed, so that each machine gets the same sound every time: with the server's
    // own random one, a rare clip that runs on or stops at once would fail this now and then.
    let sentence = TtsRequest {
        seed: Some(1),
        ..say("Hello, this is a test.")
    };
    let asked = Instant::now();
    let wav = speak(&url, &key, &sentence, SPEAK_TIMEOUT)
        .await
        .expect("speech");
    let took = asked.elapsed();
    let sound = voice::wav::parse(&wav).expect("the answer is a WAV file");
    eprintln!(
        "llama_voice: {} Hz, {:.2} s of sound in {} bytes, answered in {:.1} s",
        sound.rate,
        seconds(&sound),
        wav.len(),
        took.as_secs_f64()
    );
    assert_eq!(sound.rate, RATE);
    assert!(
        (0.5..=10.0).contains(&seconds(&sound)),
        "one short sentence is between half a second and ten: {:.2} s",
        seconds(&sound)
    );
    assert!(
        sound.samples.iter().any(|s| s.unsigned_abs() > 1000),
        "the sound is not silence"
    );

    // `n_predict` is read: five frames of sound are much shorter than the sentence.
    let cut = speak(
        &url,
        &key,
        &TtsRequest {
            n_predict: Some(5),
            ..sentence.clone()
        },
        SPEAK_TIMEOUT,
    )
    .await
    .expect("speech cut short");
    let cut = voice::wav::parse(&cut).expect("the answer is a WAV file");
    assert_eq!(cut.rate, RATE);
    assert!(
        seconds(&cut) < 0.5 && cut.samples.len() < sound.samples.len(),
        "n_predict limits the sound: {:.2} s",
        seconds(&cut)
    );

    // What the server says to a request it cannot use is carried as it is.
    match speak(&url, &key, &say(""), SPEAK_TIMEOUT).await {
        Err(TtsError::Http {
            status: 400,
            message,
        }) => assert!(
            message.contains("\"input\" must be a non-empty string"),
            "{message}"
        ),
        other => panic!("an empty input must be HTTP 400: {other:?}"),
    }
    match speak(&url, "not-the-key", &say("Hello."), SPEAK_TIMEOUT).await {
        Err(TtsError::Http {
            status: 401,
            message,
        }) => assert_eq!(message, "Invalid API Key"),
        other => panic!("a wrong key must be HTTP 401: {other:?}"),
    }
    assert!(
        matches!(
            speech_info(&url, "not-the-key").await,
            Err(TtsError::Http { status: 401, .. })
        ),
        "a wrong key must be HTTP 401 for the questions too"
    );

    // A reference clip travels as a file: the server found it, and says this model cannot
    // copy a voice. (A model that can is too large for this test.)
    let with_clip = TtsRequest {
        speaker_ref_wav: Some(silent_wav()),
        speaker_ref_text: Some("Nothing.".to_owned()),
        seed: Some(1),
        n_predict: Some(5),
        ..say("Hello, this is a test.")
    };
    match speak(&url, &key, &with_clip, SPEAK_TIMEOUT).await {
        Err(TtsError::Http {
            status: 400,
            message,
        }) => assert!(message.contains("no voice encoder"), "{message}"),
        other => {
            panic!("a reference clip for a model that cannot copy must be HTTP 400: {other:?}")
        }
    }

    server.stop().await;
}

/// A voice model's backbone alone loads as a text model and looks healthy: only
/// `/v1/models` and the 501 of `/tts` say that it cannot speak.
#[tokio::test(flavor = "multi_thread")]
async fn without_its_speech_file_the_same_model_does_not_speak() {
    let Some(paths) = env_paths("without_its_speech_file_the_same_model_does_not_speak") else {
        return;
    };
    let server = app_server(&paths, None).await;
    let (url, key) = (server.base_url(), server.api_key().to_owned());

    let info = speech_info(&url, &key).await.expect("speech info");
    assert_eq!(
        info,
        SpeechInfo {
            speaks: false,
            voices: Vec::new()
        }
    );
    assert_eq!(
        speak(&url, &key, &say("Hello, this is a test."), SPEAK_TIMEOUT).await,
        Err(TtsError::NotSpeech)
    );

    server.stop().await;
}
