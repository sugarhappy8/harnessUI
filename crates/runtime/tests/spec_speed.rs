//! [0.5.0 D1.2] Ignored speed benchmark comparing plain `llama-server` vs `--spec-type ngram-mod`.
//!
//! Run on quiet hardware (Windows PC with RX 9070 XT on Vulkan, or Mac with M5 on Metal):
//!
//! ```text
//! LLAMA_SERVER_BIN=/path/to/llama-server \
//! TEST_GGUF=/path/to/model.gguf \
//! SPEC_BACKEND=metal \
//! cargo test -p runtime --test spec_speed -- --ignored --nocapture
//! ```
//!
//! Each `(mode, workload)` combination starts a fresh `llama-server` per run so the n-gram table
//! (which persists across requests inside one process; see `docs/dev/0.5.0/d1-faster-replies.md`
//! §1) starts empty on every measured run. Prints a Markdown results table ready to paste into
//! `docs/dev/0.5.0/d1-faster-replies.md` §2.

use std::path::{Path, PathBuf};
use std::time::Duration;

use runtime::llama::server::loopback_client_builder;
use runtime::{
    Backend, BackendKind, GpuUse, LaunchConfig, MODEL_ALIAS, RuntimeLayout, Speculation, StartSpec,
    discover, free_loopback_port, random_api_key, start,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::unbounded_channel;

const PASSAGE: &str = include_str!("fixtures/spec_passage.txt");
const LOAD_TIMEOUT: Duration = Duration::from_secs(180);
const DEFAULT_RUNS: usize = 3;
const DEFAULT_MAX_TOKENS: u32 = 256;

#[derive(Debug, Clone, Copy)]
struct RunSample {
    tokens_per_sec: f64,
    predicted_n: u64,
    draft_n: u64,
    draft_accepted: u64,
}

fn median(mut values: Vec<f64>) -> f64 {
    assert!(!values.is_empty(), "median requires at least one sample");
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2.0
    }
}

fn median_u64(mut values: Vec<u64>) -> u64 {
    assert!(!values.is_empty(), "median requires at least one sample");
    values.sort_unstable();
    values[values.len() / 2]
}

fn speedup_pct(plain: f64, ngram: f64) -> f64 {
    if plain <= 0.0 {
        return 0.0;
    }
    ((ngram - plain) / plain) * 100.0
}

fn parse_backend_kind(raw: &str) -> BackendKind {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cpu" => BackendKind::Cpu,
        "vulkan" => BackendKind::Vulkan,
        "metal" => BackendKind::Metal,
        "rocm" => BackendKind::Rocm,
        "cuda" => BackendKind::Cuda,
        other => {
            panic!("unsupported SPEC_BACKEND={other:?}; use cpu, vulkan, metal, rocm, or cuda")
        }
    }
}

fn pick_backend(bin: &Path) -> Backend {
    let dir = bin
        .parent()
        .expect("LLAMA_SERVER_BIN has a parent directory")
        .to_path_buf();
    let layout = RuntimeLayout {
        installed_dir: None,
        packs_dir: dir.join("no-packs-here"),
        dev_override: Some(dir),
    };
    let found = discover(&layout);
    if let Ok(wanted) = std::env::var("SPEC_BACKEND") {
        let kind = parse_backend_kind(&wanted);
        return found
            .into_iter()
            .find(|b| b.kind == kind)
            .unwrap_or_else(|| panic!("no {kind} backend next to {}", bin.display()));
    }
    // Default: prefer a GPU backend when present, otherwise CPU.
    for preferred in [
        BackendKind::Metal,
        BackendKind::Vulkan,
        BackendKind::Rocm,
        BackendKind::Cuda,
        BackendKind::Cpu,
    ] {
        if let Some(b) = found.iter().find(|b| b.kind == preferred) {
            return b.clone();
        }
    }
    panic!("no backend discovered next to {}", bin.display());
}

fn gpu_use_for(backend: &Backend) -> GpuUse {
    match std::env::var("SPEC_GPU_USE")
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("off") => GpuUse::Off,
        Some("all") => GpuUse::All,
        _ if backend.kind == BackendKind::Cpu => GpuUse::Off,
        _ => GpuUse::All,
    }
}

fn build_launch(model: PathBuf, gpu: GpuUse, speculation: Speculation) -> LaunchConfig {
    let ctx = std::env::var("SPEC_CTX")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(8192);
    let device = std::env::var("SPEC_DEVICE")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    LaunchConfig {
        model,
        mmproj: None,
        ctx,
        device,
        gpu,
        cache_ram_mib: 128,
        reasoning_budget: None,
        port: free_loopback_port().expect("free loopback port"),
        api_key: random_api_key(),
        hip_visible_devices: None,
        speculation,
        ..LaunchConfig::default()
    }
}

fn parse_spec_mode() -> (Speculation, &'static str) {
    let mode = std::env::var("SPEC_MODE")
        .unwrap_or_else(|_| "ngram".to_owned())
        .trim()
        .to_ascii_lowercase();
    match mode.as_str() {
        "ngram" | "ngram-mod" => (Speculation::Ngram, "ngram-mod"),
        "mtp" | "draft-mtp" => {
            let file = std::env::var_os("SPEC_MTP_FILE")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from);
            (Speculation::Mtp { file }, "draft-mtp")
        }
        other => panic!("unsupported SPEC_MODE={other:?}; use ngram or mtp"),
    }
}

fn plain_prompt_body(max_tokens: u32) -> Value {
    json!({
        "model": MODEL_ALIAS,
        "temperature": 0.0,
        "seed": 42,
        "cache_prompt": false,
        "max_tokens": max_tokens,
        "messages": [
            {
                "role": "system",
                "content": "You are a concise technical writer. Answer directly without preamble."
            },
            {
                "role": "user",
                "content": "Write a clear, original explanation of how a B-tree balances insertions and splits leaf nodes in a relational database index, covering node capacity, median promotion, and range scans."
            }
        ]
    })
}

fn rewrite_prompt_body(max_tokens: u32) -> Value {
    json!({
        "model": MODEL_ALIAS,
        "temperature": 0.0,
        "seed": 42,
        "cache_prompt": false,
        "max_tokens": max_tokens,
        "messages": [
            {
                "role": "system",
                "content": "You are a careful copy editor. Preserve structure and wording except for the requested edit. Output only the revised text."
            },
            {
                "role": "user",
                "content": format!(
                    "Rewrite sections 1 and 2 of the manual below, renaming 'Harbor Dispatch Queue' to 'Dockside Transfer Queue' and keeping every other sentence as close to the original as possible:\n\n{PASSAGE}"
                )
            }
        ]
    })
}

async fn run_one(
    backend: &Backend,
    model: &Path,
    gpu: GpuUse,
    speculation: Speculation,
    body: &Value,
) -> RunSample {
    let (tx, _rx) = unbounded_channel();
    let launch = build_launch(model.to_path_buf(), gpu, speculation);
    let api_key = launch.api_key.clone();
    let spec = StartSpec {
        backend: backend.clone(),
        launch,
        load_timeout: LOAD_TIMEOUT,
    };
    let server = match start(spec, tx).await {
        Ok(s) => s,
        Err(err) => panic!(
            "llama-server failed to start: {err}\n{}",
            err.stderr_tail().join("\n")
        ),
    };

    let client = loopback_client_builder()
        .timeout(Duration::from_secs(300))
        .build()
        .expect("loopback http client");
    let url = format!("{}/v1/chat/completions", server.base_url());
    let resp = client
        .post(&url)
        .bearer_auth(&api_key)
        .json(body)
        .send()
        .await
        .expect("POST /v1/chat/completions");
    let status = resp.status();
    let reply: Value = resp.json().await.expect("JSON response");
    server.stop().await;
    assert!(status.is_success(), "HTTP {status}: {reply}");

    let timings = &reply["timings"];
    let tps = timings["predicted_per_second"]
        .as_f64()
        .unwrap_or_else(|| panic!("missing timings.predicted_per_second: {reply}"));
    let predicted_n = timings["predicted_n"].as_u64().unwrap_or(0);
    let draft_n = timings["draft_n"].as_u64().unwrap_or(0);
    let draft_accepted = timings["draft_n_accepted"].as_u64().unwrap_or(0);
    RunSample {
        tokens_per_sec: tps,
        predicted_n,
        draft_n,
        draft_accepted,
    }
}

async fn measure_workload(
    backend: &Backend,
    model: &Path,
    gpu: GpuUse,
    speculation: Speculation,
    body: &Value,
    runs: usize,
) -> RunSample {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        samples.push(run_one(backend, model, gpu, speculation.clone(), body).await);
    }
    RunSample {
        tokens_per_sec: median(samples.iter().map(|s| s.tokens_per_sec).collect()),
        predicted_n: median_u64(samples.iter().map(|s| s.predicted_n).collect()),
        draft_n: median_u64(samples.iter().map(|s| s.draft_n).collect()),
        draft_accepted: median_u64(samples.iter().map(|s| s.draft_accepted).collect()),
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "owner hardware benchmark: set LLAMA_SERVER_BIN and TEST_GGUF, run with --ignored --nocapture"]
async fn measure_ngram_speculation_speed() {
    let bin = PathBuf::from(
        std::env::var_os("LLAMA_SERVER_BIN").expect("set LLAMA_SERVER_BIN to llama-server"),
    );
    let gguf = PathBuf::from(
        std::env::var_os("TEST_GGUF").expect("set TEST_GGUF to the GGUF model to measure"),
    );
    let runs = std::env::var("SPEC_RUNS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or(DEFAULT_RUNS);
    let max_tokens = std::env::var("SPEC_MAX_TOKENS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&n| n >= 16)
        .unwrap_or(DEFAULT_MAX_TOKENS);
    let (spec_on, mode_label) = parse_spec_mode();

    let backend = pick_backend(&bin);
    let gpu = gpu_use_for(&backend);
    let model_name = gguf
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown.gguf");

    let plain_body = plain_prompt_body(max_tokens);
    let rewrite_body = rewrite_prompt_body(max_tokens);

    let plain_off =
        measure_workload(&backend, &gguf, gpu, Speculation::None, &plain_body, runs).await;
    let plain_on = measure_workload(&backend, &gguf, gpu, spec_on.clone(), &plain_body, runs).await;
    let rewrite_off =
        measure_workload(&backend, &gguf, gpu, Speculation::None, &rewrite_body, runs).await;
    let rewrite_on = measure_workload(&backend, &gguf, gpu, spec_on, &rewrite_body, runs).await;

    let plain_delta = speedup_pct(plain_off.tokens_per_sec, plain_on.tokens_per_sec);
    let rewrite_delta = speedup_pct(rewrite_off.tokens_per_sec, rewrite_on.tokens_per_sec);

    let accept_str = |s: RunSample| -> String {
        if s.draft_n == 0 {
            "—".to_owned()
        } else {
            format!(
                "{}/{} ({:.1}%)",
                s.draft_accepted,
                s.draft_n,
                (s.draft_accepted as f64 / s.draft_n as f64) * 100.0
            )
        }
    };

    println!();
    println!(
        "### Speculative decoding benchmark (`{model_name}`, mode `{mode_label}`, backend `{}`, {runs} independent runs/cell, max_tokens={max_tokens})",
        backend.kind
    );
    println!();
    println!(
        "| Workload | Plain (tok/s) | `{mode_label}` (tok/s) | Speedup | Predicted (plain / {mode_label}) | Draft acceptance (`{mode_label}`) |"
    );
    println!("|---|---:|---:|---:|---:|---:|");
    println!(
        "| Plain prompt | {:.1} | {:.1} | {:+.1}% | {} / {} | {} |",
        plain_off.tokens_per_sec,
        plain_on.tokens_per_sec,
        plain_delta,
        plain_off.predicted_n,
        plain_on.predicted_n,
        accept_str(plain_on),
    );
    println!(
        "| Rewrite 1,500-word passage | {:.1} | {:.1} | {:+.1}% | {} / {} | {} |",
        rewrite_off.tokens_per_sec,
        rewrite_on.tokens_per_sec,
        rewrite_delta,
        rewrite_off.predicted_n,
        rewrite_on.predicted_n,
        accept_str(rewrite_on),
    );
    println!();
    let meets_rule = rewrite_delta >= 15.0 && plain_delta >= 0.0;
    println!(
        "Decision-rule check on this machine (>= +15.0% on rewrite, >= 0.0% on plain): **{}**",
        if meets_rule {
            "PASS"
        } else {
            "DOES NOT MEET DEFAULT-ON BAR"
        }
    );
}

#[test]
fn spec_passage_fixture_is_around_1500_words() {
    let words = PASSAGE.split_whitespace().count();
    assert!(
        (1_300..=1_700).contains(&words),
        "expected ~1,500 words in spec_passage.txt, got {words}"
    );
}

#[test]
fn median_and_speedup_math() {
    assert!((median(vec![30.0, 10.0, 20.0]) - 20.0).abs() < 1e-9);
    assert!((median(vec![10.0, 20.0, 30.0, 40.0]) - 25.0).abs() < 1e-9);
    assert!((speedup_pct(100.0, 115.0) - 15.0).abs() < 1e-9);
    assert!((speedup_pct(100.0, 95.0) + 5.0).abs() < 1e-9);
}
