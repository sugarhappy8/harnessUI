//! Contract tests for what speaking instead of typing (0.4.0) relies on in the pinned
//! llama-server: a speech-to-text model (a model file and its audio part, given as `--mmproj`)
//! starts through the same [`runtime::start`] as a chat model, `GET /props` says it hears
//! (`modalities.audio`), and `POST /v1/audio/transcriptions` answers JSON with the text, a 401
//! for a wrong key, a 400 for another `response_format`, and the "does not support audio
//! input" refusal when the audio part was left out (`crates/runtime/src/llama/asr.rs`;
//! ARCHITECTURE.md 7.1: every llama.cpp bump passes the contract tests).
//!
//! They read `LLAMA_SERVER_BIN` (the `llama-server` executable), `TEST_ASR_GGUF` (the model
//! file) and `TEST_ASR_MMPROJ` (its audio part), and `TEST_ASR_WAV`, optional: a short WAV of
//! a known sentence whose words `TEST_ASR_WORDS` (comma-separated) must be in the text. Without
//! the first three they skip with a note, so a machine without them still passes.
//! `scripts/fetch_test_asr.py` fetches the pair the app's catalog pins: Qwen3-ASR 0.6B, Q8_0.
//!
//! Every server here runs on the processor with the app's own flags, the context the app's
//! dictation engine asks for (4096) and two threads.

use std::path::{Path, PathBuf};
use std::time::Duration;

use runtime::llama::asr::{AsrError, clean_transcript, transcribe};
use runtime::{
    Backend, BackendKind, FineLaunch, GpuUse, LaunchConfig, RunningServer, RuntimeLayout,
    StartSpec, discover, free_loopback_port, random_api_key, start,
};
use tokio::sync::mpsc::unbounded_channel;

const LOAD_TIMEOUT: Duration = Duration::from_secs(300);
const ASK_TIMEOUT: Duration = Duration::from_secs(300);

struct Paths {
    bin: PathBuf,
    model: PathBuf,
    audio_part: PathBuf,
}

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn env_paths(test: &str) -> Option<Paths> {
    match (
        var("LLAMA_SERVER_BIN"),
        var("TEST_ASR_GGUF"),
        var("TEST_ASR_MMPROJ"),
    ) {
        (Some(bin), Some(model), Some(audio_part)) => Some(Paths {
            bin,
            model,
            audio_part,
        }),
        _ => {
            eprintln!(
                "skipping {test}: set LLAMA_SERVER_BIN, TEST_ASR_GGUF and TEST_ASR_MMPROJ to run it"
            );
            None
        }
    }
}

/// The CPU backend of the directory holding `LLAMA_SERVER_BIN`.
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

async fn app_server(paths: &Paths, audio_part: Option<&Path>) -> RunningServer {
    let (tx, _rx) = unbounded_channel();
    let spec = StartSpec {
        backend: cpu_backend(&paths.bin),
        launch: LaunchConfig {
            mmproj: audio_part.map(Path::to_path_buf),
            device: None,
            gpu: GpuUse::Off,
            cache_ram_mib: 128,
            fine: FineLaunch {
                threads: Some(2),
                ..FineLaunch::default()
            },
            ..LaunchConfig::new(
                paths.model.clone(),
                4096,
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

/// A mono 16-bit WAV at 16 kHz of `seconds` of a quiet tone.
fn tone_wav(seconds: u32) -> Vec<u8> {
    let rate = 16_000_u32;
    let samples = rate * seconds;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples * 2).to_le_bytes());
    for i in 0..samples {
        let t = f64::from(i) / f64::from(rate);
        let sample = ((t * 440.0 * std::f64::consts::TAU).sin() * 3000.0) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

#[tokio::test]
async fn a_speech_model_hears_and_answers_json_text() {
    let Some(paths) = env_paths("a_speech_model_hears_and_answers_json_text") else {
        return;
    };
    let server = app_server(&paths, Some(&paths.audio_part)).await;
    let client = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("client");
    let props: serde_json::Value = client
        .get(format!("{}/props", server.base_url()))
        .bearer_auth(server.api_key())
        .send()
        .await
        .expect("props")
        .json()
        .await
        .expect("props json");
    assert_eq!(
        props.pointer("/modalities/audio").and_then(|v| v.as_bool()),
        Some(true),
        "{props}"
    );

    let (wav, words) = match var("TEST_ASR_WAV") {
        Some(path) => {
            let words = std::env::var("TEST_ASR_WORDS").unwrap_or_default();
            (std::fs::read(path).expect("TEST_ASR_WAV"), words)
        }
        None => (tone_wav(2), String::new()),
    };
    let text = transcribe(&server.base_url(), server.api_key(), &wav, ASK_TIMEOUT)
        .await
        .expect("a transcription");
    let said = clean_transcript(&text);
    eprintln!("the server's text: {text:?}; cleaned: {said:?}");
    assert!(
        !said.contains("<asr_text>") && !said.starts_with("language "),
        "the language part stays out of the text: {text:?}"
    );
    for word in words.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        assert!(
            said.to_lowercase().contains(&word.to_lowercase()),
            "{word:?} is in {said:?}"
        );
    }

    // A wrong key is refused.
    let refused = transcribe(&server.base_url(), "not-the-key", &wav, ASK_TIMEOUT).await;
    assert_eq!(refused, Err(AsrError::Unauthorized));

    // Another answer format is refused.
    let form = "--b\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\ntext\r\n\
                --b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\n\
                Content-Type: audio/wav\r\n\r\n";
    let mut body = form.as_bytes().to_vec();
    body.extend_from_slice(&wav);
    body.extend_from_slice(b"\r\n--b--\r\n");
    let status = client
        .post(format!("{}/v1/audio/transcriptions", server.base_url()))
        .bearer_auth(server.api_key())
        .header("content-type", "multipart/form-data; boundary=b")
        .body(body)
        .send()
        .await
        .expect("post")
        .status();
    assert!(status.is_client_error(), "{status}");
    server.stop().await;
}

#[tokio::test]
async fn without_its_audio_part_the_model_cannot_hear() {
    let Some(paths) = env_paths("without_its_audio_part_the_model_cannot_hear") else {
        return;
    };
    let server = app_server(&paths, None).await;
    let refused = transcribe(
        &server.base_url(),
        server.api_key(),
        &tone_wav(1),
        ASK_TIMEOUT,
    )
    .await;
    assert_eq!(refused, Err(AsrError::NoAudioInput));
    server.stop().await;
}

/// [0.5.0 D7.1] Spike: streams 16-bit mono 16 kHz PCM in 100 ms chunks at real-time pace to
/// `/v1/realtime?intent=transcription` with the per-launch key in the header and prints each
/// delta/outcome with elapsed time alongside the one-shot route.
#[tokio::test]
#[ignore = "D7.1 spike: set LLAMA_SERVER_BIN, TEST_ASR_GGUF, TEST_ASR_MMPROJ (and optional TEST_ASR_WAV)"]
async fn live_transcription_spike() {
    use runtime::llama::asr_live::{LiveEvent, LiveSession};
    let Some(paths) = env_paths("live_transcription_spike") else {
        return;
    };
    let server = app_server(&paths, Some(&paths.audio_part)).await;
    let wav = match var("TEST_ASR_WAV") {
        Some(path) => std::fs::read(path).expect("TEST_ASR_WAV"),
        None => tone_wav(2),
    };
    let t0 = std::time::Instant::now();
    let one_shot = transcribe(&server.base_url(), server.api_key(), &wav, ASK_TIMEOUT).await;
    eprintln!(
        "one-shot ({:.2}s): {:?}",
        t0.elapsed().as_secs_f64(),
        one_shot.as_deref().map(clean_transcript)
    );

    let pcm = wav.get(44..).unwrap_or(&wav);
    let (tx, mut rx) = unbounded_channel();
    let start = std::time::Instant::now();
    match LiveSession::connect(&server.base_url(), server.api_key(), tx).await {
        Ok(mut session) => {
            eprintln!("session.created at {:.3}s", start.elapsed().as_secs_f64());
            let mut first_word: Option<f64> = None;
            // 100 ms at 16 kHz, 16-bit mono = 3,200 bytes.
            for chunk in pcm.chunks(3_200) {
                if let Err(e) = session.append(chunk) {
                    eprintln!(
                        "append failed at {:.3}s: {e}",
                        start.elapsed().as_secs_f64()
                    );
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
                while let Ok(LiveEvent::Delta(d)) = rx.try_recv() {
                    if first_word.is_none() {
                        first_word = Some(start.elapsed().as_secs_f64());
                    }
                    eprintln!("delta at {:.3}s: {d:?}", start.elapsed().as_secs_f64());
                }
            }
            let result = session.commit().await;
            eprintln!(
                "commit at {:.3}s (first_word={first_word:?}): {result:?}",
                start.elapsed().as_secs_f64()
            );
        }
        Err(err) => {
            eprintln!(
                "live connect result at {:.3}s: {err}",
                start.elapsed().as_secs_f64()
            );
        }
    }
    server.stop().await;
}

/// [0.5.0 D7.1] Spike: verifies `/v1/realtime?intent=transcription` refuses connections without
/// the per-launch API key (HTTP 401).
#[tokio::test]
#[ignore = "D7.1 spike: set LLAMA_SERVER_BIN, TEST_ASR_GGUF, TEST_ASR_MMPROJ"]
async fn live_transcription_needs_the_key() {
    use runtime::llama::asr_live::{LiveError, LiveSession};
    let Some(paths) = env_paths("live_transcription_needs_the_key") else {
        return;
    };
    let server = app_server(&paths, Some(&paths.audio_part)).await;
    let (tx, _rx) = unbounded_channel();
    let err = LiveSession::connect(&server.base_url(), "wrong-key", tx)
        .await
        .expect_err("wrong key must be refused");
    assert_eq!(err, LiveError::Unauthorized);
    server.stop().await;
}
