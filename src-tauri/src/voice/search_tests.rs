//! Voice's search, a repository's page and its download, against a Hugging Face on this
//! computer (`models::sd::testing::serve` behind `HfClient::for_test`): no test reaches the
//! network. Each test has a server of its own, so the session's caches (kept by endpoint) are
//! its own too.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use models::gguf::testing::Writer;
use models::hf::HfClient;
use models::voice::{CantRun, VoiceVerdict};
use serde_json::{Value, json};
use store::{Store, VoiceFile, VoiceModelRow, VoiceSource};

use super::*;
use crate::studio::test_support::Scratch;
use crate::voice::dto::PairFit;

/// A long wait: every read is answered by then.
const WAIT: Duration = Duration::from_secs(10);
const GB: u64 = 1_000_000_000;

/// A speech mmproj's header, of family `projector`.
fn speech(projector: &str) -> Vec<u8> {
    Writer::new()
        .str("general.type", "mmproj")
        .bool("clip.has_gen_audio_encoder", true)
        .str("clip.gen.audio.projector_type", projector)
        .build()
}

/// A vision mmproj's header: no speech part.
fn vision() -> Vec<u8> {
    Writer::new()
        .str("general.type", "mmproj")
        .bool("clip.has_vision_encoder", true)
        .build()
}

/// What the fake serves for one file of a repository.
#[derive(Clone)]
enum Serve {
    Bytes(Vec<u8>),
    /// A refusal: the status and, for 401/403, Hugging Face's `GatedRepo` code.
    Status(u16),
}

#[derive(Clone)]
struct Repo {
    id: String,
    commit: String,
    gated: bool,
    tag: Option<&'static str>,
    downloads: u64,
    licence: Option<&'static str>,
    languages: Vec<&'static str>,
    /// Path, size and whether it has a SHA-256.
    files: Vec<(String, u64, bool)>,
    served: BTreeMap<String, Serve>,
}

impl Repo {
    fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            commit: format!("{:0>40}", id.len()),
            gated: false,
            tag: Some("text-to-speech"),
            downloads: 100,
            licence: Some("apache-2.0"),
            languages: vec!["en"],
            files: Vec::new(),
            served: BTreeMap::new(),
        }
    }

    fn commit(mut self, commit: &str) -> Self {
        self.commit = commit.into();
        self
    }

    fn downloads(mut self, n: u64) -> Self {
        self.downloads = n;
        self
    }

    fn tag(mut self, tag: Option<&'static str>) -> Self {
        self.tag = tag;
        self
    }

    fn gated(mut self) -> Self {
        self.gated = true;
        self
    }

    /// A file of `size` bytes, served as `serve`.
    fn file(mut self, path: &str, size: u64, serve: Serve) -> Self {
        self.files.push((path.into(), size, true));
        self.served.insert(path.into(), serve);
        self
    }

    /// A file listed without a SHA-256.
    fn unchecked(mut self, path: &str, size: u64) -> Self {
        self.files.push((path.into(), size, false));
        self
    }

    fn sha(&self, path: &str) -> String {
        sha2::Sha256::digest(path.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn listing(&self) -> Value {
        let siblings: Vec<Value> = self
            .files
            .iter()
            .map(|(path, size, sha)| {
                if *sha {
                    json!({"rfilename": path, "size": size,
                           "lfs": {"size": size, "sha256": self.sha(path)}})
                } else {
                    json!({"rfilename": path, "size": size})
                }
            })
            .collect();
        let mut tags = vec![json!("gguf")];
        if let Some(l) = self.licence {
            tags.push(json!(format!("license:{l}")));
        }
        json!({
            "id": self.id,
            "sha": self.commit,
            "gated": if self.gated { json!("auto") } else { json!(false) },
            "downloads": self.downloads,
            "likes": 2,
            "lastModified": "2026-11-20T10:00:00.000Z",
            "tags": tags,
            "pipeline_tag": self.tag,
            "cardData": {"language": self.languages},
            "siblings": siblings,
        })
    }

    /// The repository as a search answer gives it: file names only.
    fn search_item(&self) -> Value {
        let mut item = self.listing();
        item["siblings"] = self
            .files
            .iter()
            .map(|(path, ..)| json!({"rfilename": path}))
            .collect();
        item
    }
}

fn reply(status: &str, extra: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\n{extra}content-type: {content_type}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn refusal(status: u16) -> Vec<u8> {
    let extra = match status {
        401 | 403 => "x-error-code: GatedRepo\r\n",
        404 => "x-error-code: EntryNotFound\r\n",
        429 => "retry-after: 30\r\n",
        _ => "",
    };
    reply(&format!("{status} X"), extra, "text/plain", b"")
}

/// A Hugging Face on this computer for `repos`: the search (each tag answers its repositories,
/// most downloaded first; no tag answers none), each listing (latest, or by its commit), and
/// each file's `HEAD` and ranged `GET`. It keeps every request line.
struct Hf {
    url: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Hf {
    async fn new(repos: Vec<Repo>) -> Self {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let lines = seen.clone();
        let url = models::sd::testing::serve(move |line, headers| {
            lines.lock().unwrap().push(line.trim_end().to_owned());
            let target = line.split_whitespace().nth(1).unwrap_or_default();
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            if path == "/api/models" {
                let tag = query
                    .split('&')
                    .find_map(|p| p.strip_prefix("pipeline_tag="));
                let mut found: Vec<&Repo> = repos
                    .iter()
                    .filter(|r| tag.is_some() && r.tag == tag)
                    .collect();
                found.sort_by_key(|r| std::cmp::Reverse(r.downloads));
                let items: Vec<Value> = found.iter().map(|r| r.search_item()).collect();
                return reply("200 OK", "", "application/json", Value::Array(items).to_string().as_bytes());
            }
            if let Some(rest) = path.strip_prefix("/api/models/") {
                let (id, revision) = match rest.split_once("/revision/") {
                    Some((id, rev)) => (id, Some(rev)),
                    None => (rest, None),
                };
                return match repos
                    .iter()
                    .find(|r| r.id == id && revision.is_none_or(|rev| rev == r.commit))
                {
                    Some(r) => reply("200 OK", "", "application/json", r.listing().to_string().as_bytes()),
                    None => reply("404 X", "x-error-code: RepoNotFound\r\n", "text/plain", b""),
                };
            }
            let Some(repo) = repos.iter().find(|r| path.starts_with(&format!("/{}/", r.id))) else {
                return refusal(404);
            };
            let rest = &path[repo.id.len() + 2..];
            let Some(file) = rest.strip_prefix(&format!("resolve/{}/", repo.commit)) else {
                return refusal(404);
            };
            let bytes = match repo.served.get(file) {
                Some(Serve::Bytes(bytes)) => bytes,
                Some(Serve::Status(status)) => return refusal(*status),
                None => return refusal(404),
            };
            if line.starts_with("HEAD") {
                return format!(
                    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n",
                    bytes.len()
                )
                .into_bytes();
            }
            let last = headers
                .iter()
                .find_map(|h| h.to_ascii_lowercase().strip_prefix("range: bytes=0-").map(str::to_owned))
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(usize::MAX - 1);
            let end = (last + 1).min(bytes.len());
            let mut out = format!(
                "HTTP/1.1 206 Partial Content\r\nconnection: close\r\ncontent-length: {end}\r\ncontent-range: bytes 0-{}/{}\r\n\r\n",
                end.saturating_sub(1),
                bytes.len()
            )
            .into_bytes();
            out.extend_from_slice(&bytes[..end]);
            out
        })
        .await;
        Self { url, seen }
    }

    fn client(&self) -> HfClient {
        HfClient::for_test(&self.url)
    }

    fn requests(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    /// The header reads asked for (each starts with a `HEAD` on `resolve`).
    fn reads(&self) -> usize {
        self.requests()
            .iter()
            .filter(|l| l.starts_with("HEAD") && l.contains("/resolve/"))
            .count()
    }

    fn searches(&self) -> usize {
        self.requests()
            .iter()
            .filter(|l| l.starts_with("GET /api/models?"))
            .count()
    }
}

/// Kokoro as ggml-org publishes it: one backbone, one speech mmproj.
fn kokoro() -> Repo {
    Repo::new("ggml-org/Kokoro-82M-GGUF")
        .downloads(500)
        .file(
            "Kokoro-82M-F32.gguf",
            61_774_240,
            Serve::Bytes(Writer::new().str("general.architecture", "kokoro").build()),
        )
        .file(
            "mmproj-Kokoro-82M-F16.gguf",
            208_456_512,
            Serve::Bytes(speech("kokoro")),
        )
}

fn result<'a>(results: &'a [VoiceSearchResult], repo: &str) -> &'a VoiceSearchResult {
    results.iter().find(|r| r.repo == repo).unwrap()
}

fn cant(reason: CantRun) -> VoiceVerdict {
    VoiceVerdict::CantRun {
        reason,
        projector: None,
    }
}

// ---- search ------------------------------------------------------------------------------------

/// A result's verdict is read from its smallest mmproj's first 64 KiB: Kokoro works and was
/// tried; ZONOS3 should work and was not tried; a repository whose only mmproj sees pictures
/// has no speech part; one with no mmproj has none either, and nothing is read for it.
#[tokio::test]
async fn each_result_says_what_its_smallest_mmproj_says() {
    let zonos = Repo::new("o/Zonos3-GGUF")
        .downloads(300)
        .file("zonos3-Q8_0.gguf", 10, Serve::Bytes(Vec::new()))
        .file("mmproj-zonos3-F32.gguf", 0, Serve::Status(500))
        .file(
            "mmproj-zonos3-Q8_0.gguf",
            0,
            Serve::Bytes(speech("zonos3_gen")),
        );
    let pictures = Repo::new("o/Vision-GGUF")
        .downloads(200)
        .tag(Some("text-to-audio"))
        .file("vision-Q4_K_M.gguf", 10, Serve::Bytes(Vec::new()))
        .file("mmproj-vision-F16.gguf", 0, Serve::Bytes(vision()));
    let audio_cpp = Repo::new("o/AudioCpp-GGUF").downloads(100).file(
        "talker-Q8_0.gguf",
        10,
        Serve::Bytes(Vec::new()),
    );
    let hf = Hf::new(vec![kokoro(), zonos, pictures, audio_cpp]).await;
    let found = search(&hf.client(), &RateLimit::new(), "", WAIT)
        .await
        .unwrap();
    let repos: Vec<&str> = found.iter().map(|r| r.repo.as_str()).collect();
    assert_eq!(
        repos,
        [
            "ggml-org/Kokoro-82M-GGUF",
            "o/Zonos3-GGUF",
            "o/Vision-GGUF",
            "o/AudioCpp-GGUF"
        ]
    );
    assert_eq!(
        result(&found, "ggml-org/Kokoro-82M-GGUF").verdict,
        Some(VoiceVerdict::Works {
            family: "kokoro".into(),
            family_name: "Kokoro".into(),
            clones: false,
            tried: true,
        })
    );
    // The Q8_0 copy is smaller than the F32 one (which would fail): it is the one read.
    assert_eq!(
        result(&found, "o/Zonos3-GGUF").verdict,
        Some(VoiceVerdict::Works {
            family: "zonos3_gen".into(),
            family_name: "ZONOS3".into(),
            clones: false,
            tried: false,
        })
    );
    assert_eq!(
        result(&found, "o/Vision-GGUF").verdict,
        Some(cant(CantRun::NoSpeechPart))
    );
    assert_eq!(
        result(&found, "o/AudioCpp-GGUF").verdict,
        Some(cant(CantRun::NoSpeechPart))
    );
    // One read each for the three with an mmproj, of 64 KiB at the commit the search named.
    assert_eq!(hf.reads(), 3);
    let ranged: Vec<String> = hf
        .requests()
        .into_iter()
        .filter(|l| l.starts_with("GET") && l.contains("/resolve/"))
        .collect();
    assert_eq!(ranged.len(), 3);
    assert!(ranged.iter().any(|l| l.contains(&format!(
        "/ggml-org/Kokoro-82M-GGUF/resolve/{}/mmproj-Kokoro-82M-F16.gguf",
        kokoro().commit
    ))));
    let kokoro = result(&found, "ggml-org/Kokoro-82M-GGUF");
    assert_eq!(kokoro.licence.as_deref(), Some("apache-2.0"));
    assert_eq!(kokoro.updated.as_deref(), Some("2026-11-20T10:00:00.000Z"));
    assert_eq!(kokoro.downloads, 500);
    assert!(!kokoro.gated);
}

/// Searching again reads nothing again: the verdicts are kept by repository, commit and file.
#[tokio::test]
async fn a_second_search_reads_nothing_again() {
    let hf = Hf::new(vec![kokoro()]).await;
    let client = hf.client();
    let first = search(&client, &RateLimit::new(), "", WAIT).await.unwrap();
    assert_eq!(hf.reads(), 1);
    let second = search(&client, &RateLimit::new(), "", WAIT).await.unwrap();
    assert_eq!(hf.reads(), 1);
    assert_eq!(first, second);
    assert_eq!(hf.searches(), 4);
}

/// A gated repository is not read without a token: its verdict is unknown, and `gated` lets
/// the webview show the gate line. A file Hugging Face refuses could not be read; one that
/// failed or was not answered in time is unknown.
#[tokio::test]
async fn gated_refused_and_failed_reads() {
    let gated = Repo::new("o/Gated-TTS-GGUF")
        .gated()
        .downloads(400)
        .file("tts-Q8_0.gguf", 10, Serve::Bytes(Vec::new()))
        .file("mmproj-tts-F16.gguf", 0, Serve::Bytes(speech("kokoro")));
    let refused = Repo::new("o/Refused-GGUF")
        .downloads(300)
        .file("tts-Q8_0.gguf", 10, Serve::Bytes(Vec::new()))
        .file("mmproj-tts-F16.gguf", 0, Serve::Status(401));
    let failing = Repo::new("o/Failing-GGUF")
        .downloads(200)
        .file("tts-Q8_0.gguf", 10, Serve::Bytes(Vec::new()))
        .file("mmproj-tts-F16.gguf", 0, Serve::Status(500));
    let garbage = Repo::new("o/Garbage-GGUF")
        .downloads(100)
        .file("tts-Q8_0.gguf", 10, Serve::Bytes(Vec::new()))
        .file(
            "mmproj-tts-F16.gguf",
            0,
            Serve::Bytes(b"not a model file".to_vec()),
        );
    let hf = Hf::new(vec![gated, refused, failing, garbage]).await;
    let found = search(&hf.client(), &RateLimit::new(), "", WAIT)
        .await
        .unwrap();
    let gated = result(&found, "o/Gated-TTS-GGUF");
    assert!(gated.gated);
    assert_eq!(gated.verdict, None);
    assert!(
        !hf.requests()
            .iter()
            .any(|l| l.contains("/o/Gated-TTS-GGUF/resolve/")),
        "{:?}",
        hf.requests()
    );
    assert_eq!(
        result(&found, "o/Refused-GGUF").verdict,
        Some(cant(CantRun::NotRead))
    );
    assert_eq!(result(&found, "o/Failing-GGUF").verdict, None);
    assert_eq!(
        result(&found, "o/Garbage-GGUF").verdict,
        Some(cant(CantRun::NotRead))
    );
}

/// Nothing is read after the wait: with none left, every verdict is unknown, but the results
/// are there.
#[tokio::test]
async fn nothing_is_read_after_the_wait() {
    let hf = Hf::new(vec![kokoro()]).await;
    let found = search(&hf.client(), &RateLimit::new(), "", Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].verdict, None);
    assert_eq!(hf.reads(), 0);
}

/// While Hugging Face limits this network nothing is read, though the search still asks; a
/// refusal for too many requests stops the reads after it, and at most four are asked at once.
#[tokio::test]
async fn a_rate_limit_stops_the_reads() {
    let hf = Hf::new(vec![kokoro()]).await;
    let limit = RateLimit::new();
    let _ = limit.noted::<()>(Err(HfError::RateLimited(30)));
    let found = search(&hf.client(), &limit, "", WAIT).await.unwrap();
    assert_eq!(found[0].verdict, None);
    assert_eq!(hf.reads(), 0);
    assert_eq!(hf.searches(), 2);

    let busy: Vec<Repo> = (0..10)
        .map(|i| {
            Repo::new(&format!("o/Busy-{i}"))
                .downloads(100 - i)
                .file("m-Q8_0.gguf", 10, Serve::Bytes(Vec::new()))
                .file("mmproj-m-F16.gguf", 0, Serve::Status(429))
        })
        .collect();
    let hf = Hf::new(busy).await;
    let limit = RateLimit::new();
    let found = search(&hf.client(), &limit, "", WAIT).await.unwrap();
    assert_eq!(found.len(), 10);
    assert!(found.iter().all(|r| r.verdict.is_none()));
    assert_eq!(hf.reads(), READS_AT_ONCE);
    assert_eq!(READS_AT_ONCE, 4);
    assert!(limit.limits(tokio::time::Instant::now()));
}

/// A refused search is Hugging Face's error, so the webview offers Try again.
#[tokio::test]
async fn a_refused_search_is_an_error() {
    let url = models::sd::testing::serve(|_, _| refusal(429)).await;
    let limit = RateLimit::new();
    let e = search(&HfClient::for_test(&url), &limit, "", WAIT)
        .await
        .unwrap_err();
    assert!(matches!(e, HfError::RateLimited(30)), "{e:?}");
    assert!(limit.limits(tokio::time::Instant::now()));
    assert_eq!(hf_error(e).code, "hf_rate_limited");
}

/// A voice repository whose speech part is not named an mmproj.
fn codec(id: &str, serve: Serve) -> Repo {
    Repo::new(id)
        .file(
            "codec-Q8_0.gguf",
            GB / 10,
            match &serve {
                Serve::Bytes(_) => Serve::Bytes(speech("kokoro")),
                refused => refused.clone(),
            },
        )
        .file("talker-Q8_0.gguf", GB, serve)
}

/// A speech part under another name that was not read is not "no speech part": not asked, limited
/// or failed is unknown, refused could not be read. Only files that were read and are none say so.
#[tokio::test]
async fn an_unread_speech_part_under_another_name_is_not_said_to_be_missing() {
    let failing = codec("o/Failing-Codec-GGUF", Serve::Status(500));
    let refused = codec("o/Refused-Codec-GGUF", Serve::Status(401));
    // Its terms were not accepted: the page shows the gate line only for "could not be read".
    let terms = codec("o/Terms-Codec-GGUF", Serve::Status(403));
    let works = codec(
        "o/Works-Codec-GGUF",
        Serve::Bytes(Writer::new().str("general.architecture", "llama").build()),
    );
    let none = Repo::new("o/None-Codec-GGUF")
        .file("a-Q8_0.gguf", 10, Serve::Bytes(b"no header".to_vec()))
        .file("b-Q8_0.gguf", 10, Serve::Bytes(vision()));
    let hf = Hf::new(vec![failing, refused, terms, works, none]).await;
    let page = Page::new();
    let found = search(&hf.client(), &RateLimit::new(), "", WAIT)
        .await
        .unwrap();
    assert_eq!(result(&found, "o/Failing-Codec-GGUF").verdict, None);
    assert_eq!(
        result(&found, "o/Refused-Codec-GGUF").verdict,
        Some(cant(CantRun::NotRead))
    );
    assert!(matches!(
        result(&found, "o/Works-Codec-GGUF").verdict,
        Some(VoiceVerdict::Works { .. })
    ));
    assert_eq!(
        result(&found, "o/None-Codec-GGUF").verdict,
        Some(cant(CantRun::NoSpeechPart))
    );
    for (repo, reason) in [
        ("o/Failing-Codec-GGUF", CantRun::NotRead),
        ("o/Refused-Codec-GGUF", CantRun::NotRead),
        ("o/Terms-Codec-GGUF", CantRun::NotRead),
        ("o/None-Codec-GGUF", CantRun::NoSpeechPart),
    ] {
        let detail = page.open(&hf, repo, None).await.unwrap();
        assert_eq!(detail.verdict, cant(reason), "{repo}");
    }

    let hf = Hf::new(vec![codec("o/Works-Codec-GGUF", Serve::Status(500))]).await;
    let found = search(&hf.client(), &RateLimit::new(), "", Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(found[0].verdict, None);
    assert_eq!(hf.reads(), 0);
}

// ---- a repository's page -----------------------------------------------------------------------

/// A repository with three sizes of one model and one speech mmproj (and one that sees
/// pictures).
fn qwen() -> Repo {
    Repo::new("o/Qwen3-TTS-GGUF")
        .downloads(900)
        .file("qwen3-tts-F16.gguf", 4 * GB, Serve::Bytes(Vec::new()))
        .file("qwen3-tts-Q4_K_M.gguf", GB, Serve::Bytes(Vec::new()))
        .file("qwen3-tts-Q8_0.gguf", 2 * GB, Serve::Bytes(Vec::new()))
        .file(
            "mmproj-qwen3-tts-F16.gguf",
            GB / 2,
            Serve::Bytes(speech("qwen3tts_gen")),
        )
        .file("mmproj-vision-F16.gguf", GB / 4, Serve::Bytes(vision()))
}

struct Page {
    store: Store,
    _dir: Scratch,
}

impl Page {
    fn new() -> Self {
        Self {
            store: Store::open_in_memory().unwrap(),
            _dir: Scratch::new(),
        }
    }

    async fn open(&self, hf: &Hf, repo: &str, memory: Option<u64>) -> AppResult<VoiceRepoDetail> {
        repo_detail(
            &hf.client(),
            &RateLimit::new(),
            &self.store,
            repo,
            memory,
            WAIT,
        )
        .await
    }
}

/// Every backbone with the speech mmproj, smallest first, each sized against the computer's
/// memory as the voice engine sizes a model; the picked pair is the smallest that fits
/// comfortably; the licence and the pinned commit come with them.
#[tokio::test]
async fn a_page_lists_the_pairs_and_picks_one_for_this_computer() {
    let hf = Hf::new(vec![qwen()]).await;
    let page = Page::new();
    let detail = page
        .open(&hf, "o/Qwen3-TTS-GGUF", Some(16 * GB))
        .await
        .unwrap();
    assert_eq!(detail.repo, "o/Qwen3-TTS-GGUF");
    assert_eq!(detail.revision, qwen().commit);
    assert!(!detail.gated);
    assert_eq!(
        detail.verdict,
        VoiceVerdict::Works {
            family: "qwen3tts_gen".into(),
            family_name: "Qwen3-TTS".into(),
            clones: false,
            tried: true,
        }
    );
    let pairs: Vec<(&str, &str, u64, &str, PairFit)> = detail
        .pairs
        .iter()
        .map(|p| {
            (
                p.backbone.as_str(),
                p.mmproj.as_str(),
                p.size_bytes,
                p.label.as_str(),
                p.fit,
            )
        })
        .collect();
    // 16 GB less the 2 GB the fit check keeps: 1.5 GB of files need 5.04 GB, with the 1 GB
    // spare 6.04 GB (comfortable); 2.5 GB need 8.04 GB, 9.04 with the spare (comfortable);
    // 4.5 GB need 14.04 GB, more than 13 GB of room but less than 16 (tight).
    assert_eq!(
        pairs,
        [
            (
                "qwen3-tts-Q4_K_M.gguf",
                "mmproj-qwen3-tts-F16.gguf",
                3 * GB / 2,
                "Q4_K_M",
                PairFit::Comfortable
            ),
            (
                "qwen3-tts-Q8_0.gguf",
                "mmproj-qwen3-tts-F16.gguf",
                5 * GB / 2,
                "Q8_0",
                PairFit::Comfortable
            ),
            (
                "qwen3-tts-F16.gguf",
                "mmproj-qwen3-tts-F16.gguf",
                9 * GB / 2,
                "F16",
                PairFit::Tight
            ),
        ]
    );
    assert_eq!(detail.chosen, Some(0));
    let licence = detail.licence.unwrap();
    assert_eq!(licence.id, "apache-2.0");
    assert!(detail.pairs.iter().all(|p| p.installed_id.is_none()));
    // Every mmproj was read, each by its own header.
    assert_eq!(hf.reads(), 2);
}

/// On a small computer the smallest pair is tight or too big: the smallest that fits at all is
/// picked, and with nothing that fits, the smallest; without a memory figure each is unknown.
#[tokio::test]
async fn a_small_computer_gets_the_smallest_pair() {
    let hf = Hf::new(vec![qwen()]).await;
    let page = Page::new();
    let detail = page
        .open(&hf, "o/Qwen3-TTS-GGUF", Some(6 * GB))
        .await
        .unwrap();
    let fits: Vec<PairFit> = detail.pairs.iter().map(|p| p.fit).collect();
    assert_eq!(fits, [PairFit::Tight, PairFit::TooBig, PairFit::TooBig]);
    assert_eq!(detail.chosen, Some(0));
    let detail = page
        .open(&hf, "o/Qwen3-TTS-GGUF", Some(2 * GB))
        .await
        .unwrap();
    assert!(detail.pairs.iter().all(|p| p.fit == PairFit::TooBig));
    assert_eq!(detail.chosen, Some(0));
    let detail = page.open(&hf, "o/Qwen3-TTS-GGUF", None).await.unwrap();
    assert!(detail.pairs.iter().all(|p| p.fit == PairFit::Unknown));
    assert_eq!(detail.chosen, Some(0));
}

/// Two speech mmprojs make two pairs of each backbone, labelled with both quantizations; the
/// first speech mmproj (`classify`'s order: F16 before Q8_0) is the picked one's.
#[tokio::test]
async fn two_speech_parts_make_two_pairs_each() {
    let repo = Repo::new("o/Two-GGUF")
        .file("two-Q8_0.gguf", GB, Serve::Bytes(Vec::new()))
        .file(
            "mmproj-two-Q8_0.gguf",
            GB / 10,
            Serve::Bytes(speech("chatterbox")),
        )
        .file(
            "mmproj-two-F16.gguf",
            GB / 5,
            Serve::Bytes(speech("chatterbox")),
        );
    let hf = Hf::new(vec![repo]).await;
    let detail = Page::new()
        .open(&hf, "o/Two-GGUF", Some(32 * GB))
        .await
        .unwrap();
    let labels: Vec<&str> = detail.pairs.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["Q8_0 · Q8_0", "Q8_0 · F16"]);
    let picked = &detail.pairs[detail.chosen.unwrap()];
    assert_eq!(picked.mmproj, "mmproj-two-F16.gguf");
}

/// A gated repository without a token is not read: its page says it could not be read, with
/// `gated` set and no pair; a listing Hugging Face refuses is its gated error.
#[tokio::test]
async fn a_gated_page_says_it_could_not_be_read() {
    let hf = Hf::new(vec![qwen().gated()]).await;
    let detail = Page::new()
        .open(&hf, "o/Qwen3-TTS-GGUF", Some(16 * GB))
        .await
        .unwrap();
    assert!(detail.gated);
    assert_eq!(detail.verdict, cant(CantRun::NotRead));
    assert!(detail.pairs.is_empty());
    assert_eq!(detail.chosen, None);
    assert_eq!(hf.reads(), 0);

    let url = models::sd::testing::serve(|_, _| refusal(401)).await;
    let e = repo_detail(
        &HfClient::for_test(&url),
        &RateLimit::new(),
        &Store::open_in_memory().unwrap(),
        "o/private",
        None,
        WAIT,
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "hf_needs_token");
}

/// The page's verdict when no pair works: a speech part with no model file to go with it; a
/// speech part that makes songs; an mmproj not read in time; none with a speech part.
#[tokio::test]
async fn a_page_says_why_voice_cant_run_it() {
    let no_backbone = Repo::new("o/OnlyMmproj-GGUF").file(
        "mmproj-tts-F16.gguf",
        GB / 10,
        Serve::Bytes(speech("kokoro")),
    );
    let songs = Repo::new("o/Songs-GGUF")
        .file("songs-Q8_0.gguf", GB, Serve::Bytes(Vec::new()))
        .file(
            "mmproj-songs-F16.gguf",
            GB / 10,
            Serve::Bytes(speech("yue2_gen")),
        );
    let failing = Repo::new("o/Failing-GGUF")
        .file("tts-Q8_0.gguf", GB, Serve::Bytes(Vec::new()))
        .file("mmproj-tts-F16.gguf", GB / 10, Serve::Status(500));
    let chat = Repo::new("o/Chat-GGUF").file("chat-Q4_K_M.gguf", GB, Serve::Bytes(Vec::new()));
    let hf = Hf::new(vec![no_backbone, songs, failing, chat]).await;
    let page = Page::new();
    let verdict = |detail: VoiceRepoDetail| {
        assert!(detail.pairs.is_empty() || matches!(detail.verdict, VoiceVerdict::Works { .. }));
        detail.verdict
    };
    assert_eq!(
        verdict(page.open(&hf, "o/OnlyMmproj-GGUF", None).await.unwrap()),
        VoiceVerdict::CantRun {
            reason: CantRun::NoBackbone,
            projector: Some("kokoro".into()),
        }
    );
    assert_eq!(
        verdict(page.open(&hf, "o/Songs-GGUF", None).await.unwrap()),
        VoiceVerdict::CantRun {
            reason: CantRun::Songs,
            projector: Some("yue2_gen".into()),
        }
    );
    assert_eq!(
        verdict(page.open(&hf, "o/Failing-GGUF", None).await.unwrap()),
        cant(CantRun::NotRead)
    );
    assert_eq!(
        verdict(page.open(&hf, "o/Chat-GGUF", None).await.unwrap()),
        cant(CantRun::NoSpeechPart)
    );
}

/// Each pair names the model installed from exactly it (Task WW1, R2-14): a model from the
/// repository made of other files names no pair, and a pair installed that is not the one
/// picked names its own model while the others name none, so they keep Download.
#[tokio::test]
async fn each_pair_names_the_model_installed_from_exactly_it() {
    let hf = Hf::new(vec![qwen()]).await;
    let page = Page::new();
    let row = |id: &str, repo: &str| VoiceModelRow {
        id: id.into(),
        catalog_id: None,
        name: "Qwen3 TTS Q8_0".into(),
        family: "qwen3tts_gen".into(),
        clones: true,
        tried: true,
        voices: None,
        default_voice: None,
        languages: vec![],
        size_bytes: 1,
        source: VoiceSource::Search,
        repo: Some(repo.into()),
        revision: Some("a".repeat(40)),
        backbone: VoiceFile {
            path: "o/b.gguf".into(),
            size: 1,
            sha256: "a".repeat(64),
            local: false,
        },
        mmproj: VoiceFile {
            path: "o/m.gguf".into(),
            size: 1,
            sha256: "b".repeat(64),
            local: false,
        },
        licence_json: None,
        added_at: "2026-12-01T00:00:00.000Z".into(),
    };
    page.store
        .insert_voice_model(row("repo:other", "x/Other"))
        .await
        .unwrap();
    page.store
        .insert_voice_model(row("repo:older", "o/qwen3-tts-gguf"))
        .await
        .unwrap();
    let detail = page
        .open(&hf, "o/Qwen3-TTS-GGUF", Some(16 * GB))
        .await
        .unwrap();
    let installed = |detail: &VoiceRepoDetail| -> Vec<Option<String>> {
        detail
            .pairs
            .iter()
            .map(|p| p.installed_id.clone())
            .collect()
    };
    assert_eq!(installed(&detail), [None, None, None]);
    // The Q8_0 pair installed, while the page picks Q4_K_M.
    let other = repo_model_id(
        "o/Qwen3-TTS-GGUF",
        "qwen3-tts-Q8_0.gguf",
        "mmproj-qwen3-tts-F16.gguf",
    );
    page.store
        .insert_voice_model(row(&other, "o/Qwen3-TTS-GGUF"))
        .await
        .unwrap();
    let detail = page
        .open(&hf, "o/Qwen3-TTS-GGUF", Some(16 * GB))
        .await
        .unwrap();
    assert_eq!(detail.chosen, Some(0));
    assert_eq!(installed(&detail), [None, Some(other.clone()), None]);
    let picked = repo_model_id(
        "o/Qwen3-TTS-GGUF",
        "qwen3-tts-Q4_K_M.gguf",
        "mmproj-qwen3-tts-F16.gguf",
    );
    let mut chosen = row(&picked, "o/Qwen3-TTS-GGUF");
    chosen.added_at = "2026-11-01T00:00:00.000Z".into();
    page.store.insert_voice_model(chosen).await.unwrap();
    let detail = page
        .open(&hf, "o/Qwen3-TTS-GGUF", Some(16 * GB))
        .await
        .unwrap();
    assert_eq!(installed(&detail), [Some(picked), Some(other), None]);
}

// ---- download ----------------------------------------------------------------------------------

struct Downloads {
    models: PathBuf,
    _dir: Scratch,
}

impl Downloads {
    fn new() -> Self {
        let dir = Scratch::new();
        let models = dir.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        Self { models, _dir: dir }
    }

    async fn plan(&self, hf: &Hf, pick: Pick<'_>) -> AppResult<PlannedDownload> {
        plan_repo_download(&hf.client(), &RateLimit::new(), &self.models, &[], &pick).await
    }
}

fn pick<'a>(repo: &'a str, revision: &'a str, backbone: &'a str, mmproj: &'a str) -> Pick<'a> {
    Pick {
        repo,
        revision,
        backbone,
        mmproj,
    }
}

/// The picked pair downloads as one group pinned to the page's commit, each file checked by its
/// size and SHA-256 and placed as a chat download is; the model it adds is a searched one.
#[tokio::test]
async fn a_download_is_one_group_pinned_to_the_commit() {
    let repo = qwen();
    let hf = Hf::new(vec![repo.clone()]).await;
    let d = Downloads::new();
    let planned = d
        .plan(
            &hf,
            pick(
                &repo.id,
                &repo.commit,
                "qwen3-tts-Q8_0.gguf",
                "mmproj-qwen3-tts-F16.gguf",
            ),
        )
        .await
        .unwrap();
    let files: Vec<(&str, &str, u64, Option<String>, PathBuf)> = planned
        .files
        .iter()
        .map(|(spec, dest)| {
            (
                spec.path.as_str(),
                spec.commit.as_str(),
                spec.size,
                spec.sha256.clone(),
                dest.clone(),
            )
        })
        .collect();
    assert_eq!(
        files,
        [
            (
                "qwen3-tts-Q8_0.gguf",
                repo.commit.as_str(),
                2 * GB,
                Some(repo.sha("qwen3-tts-Q8_0.gguf")),
                d.models
                    .join("o")
                    .join("Qwen3-TTS-GGUF")
                    .join("qwen3-tts-Q8_0.gguf"),
            ),
            (
                "mmproj-qwen3-tts-F16.gguf",
                repo.commit.as_str(),
                GB / 2,
                Some(repo.sha("mmproj-qwen3-tts-F16.gguf")),
                d.models
                    .join("o")
                    .join("Qwen3-TTS-GGUF")
                    .join("mmproj-qwen3-tts-F16.gguf"),
            ),
        ]
    );
    let voice = planned.meta.voice.as_ref().unwrap();
    assert_eq!(
        voice.voice_model_id,
        repo_model_id(&repo.id, "qwen3-tts-Q8_0.gguf", "mmproj-qwen3-tts-F16.gguf")
    );
    assert!(voice.voice_model_id.starts_with("repo:"));
    assert_eq!(voice.voice_model_id.len(), "repo:".len() + 16);
    assert_eq!(voice.source, VoiceSource::Search);
    assert_eq!(voice.catalog_id, None);
    assert_eq!(voice.name, "Qwen3 TTS Q8_0");
    assert_eq!(voice.languages, ["en"]);
    assert_eq!(voice.revision, repo.commit);
    assert!(
        voice
            .licence_json
            .as_deref()
            .unwrap()
            .contains("apache-2.0")
    );
    // It adds no chat model and no catalog entry of the chat's.
    assert!(planned.meta.model_files.is_empty());
    assert_eq!(planned.meta.catalog_id, None);
    assert_eq!(planned.meta.commit, repo.commit);
}

/// A download is refused before it starts: a version that is not a commit, files that are not
/// a backbone and an mmproj of the repository, a file with no checksum, an mmproj whose header
/// says it makes songs.
#[tokio::test]
async fn a_download_that_cannot_be_checked_or_run_is_refused() {
    let songs = Repo::new("o/Songs-GGUF")
        .commit(&"b".repeat(40))
        .file("songs-Q8_0.gguf", GB, Serve::Bytes(Vec::new()))
        .file(
            "mmproj-songs-F16.gguf",
            GB / 10,
            Serve::Bytes(speech("yue2_gen")),
        );
    let unchecked = Repo::new("o/Unchecked-GGUF")
        .commit(&"c".repeat(40))
        .unchecked("tts-Q8_0.gguf", GB)
        .file(
            "mmproj-tts-F16.gguf",
            GB / 10,
            Serve::Bytes(speech("kokoro")),
        );
    let repo = qwen();
    let hf = Hf::new(vec![repo.clone(), songs, unchecked]).await;
    let d = Downloads::new();
    let code = |r: AppResult<PlannedDownload>| r.err().map(|e| e.code);
    let (b, m) = ("qwen3-tts-Q8_0.gguf", "mmproj-qwen3-tts-F16.gguf");
    assert_eq!(
        code(d.plan(&hf, pick(&repo.id, "main", b, m)).await).as_deref(),
        Some("bad_request")
    );
    assert_eq!(
        code(
            d.plan(&hf, pick(&repo.id, &repo.commit, "missing-Q8_0.gguf", m))
                .await
        )
        .as_deref(),
        Some("voice_pair_not_found")
    );
    // An mmproj is not a backbone, and a backbone is not an mmproj.
    assert_eq!(
        code(d.plan(&hf, pick(&repo.id, &repo.commit, m, m)).await).as_deref(),
        Some("voice_pair_not_found")
    );
    assert_eq!(
        code(d.plan(&hf, pick(&repo.id, &repo.commit, b, b)).await).as_deref(),
        Some("voice_pair_not_found")
    );
    assert_eq!(
        code(
            d.plan(
                &hf,
                pick(
                    "o/Unchecked-GGUF",
                    &"c".repeat(40),
                    "tts-Q8_0.gguf",
                    "mmproj-tts-F16.gguf"
                )
            )
            .await
        )
        .as_deref(),
        Some("voice_no_checksum")
    );
    let e = d
        .plan(
            &hf,
            pick(
                "o/Songs-GGUF",
                &"b".repeat(40),
                "songs-Q8_0.gguf",
                "mmproj-songs-F16.gguf",
            ),
        )
        .await
        .err()
        .unwrap();
    assert_eq!(e.code, "voice_cant_run");
    assert_eq!(
        e.message,
        "Voice can't run this model: it makes songs, not speech."
    );
}

/// Every pair a page offers can be downloaded, one whose speech part is not named an mmproj too;
/// a file that is no speech part cannot take its place.
#[tokio::test]
async fn a_speech_part_under_another_name_downloads() {
    let repo = codec(
        "o/Codec-TTS-GGUF",
        Serve::Bytes(Writer::new().str("general.architecture", "llama").build()),
    );
    let hf = Hf::new(vec![repo.clone()]).await;
    let page = Page::new()
        .open(&hf, &repo.id, Some(16 * GB))
        .await
        .unwrap();
    let [pair] = page.pairs.as_slice() else {
        panic!("{:?}", page.pairs)
    };
    assert_eq!(
        (pair.backbone.as_str(), pair.mmproj.as_str()),
        ("talker-Q8_0.gguf", "codec-Q8_0.gguf")
    );
    let d = Downloads::new();
    let plan = |b, m| d.plan(&hf, pick(&repo.id, &repo.commit, b, m));
    assert!(plan(&pair.backbone, &pair.mmproj).await.is_ok());
    let code = |r: AppResult<PlannedDownload>| r.err().map(|e| e.code);
    assert_eq!(
        code(plan(&pair.mmproj, &pair.backbone).await).as_deref(),
        Some("voice_cant_run")
    );
    assert_eq!(
        code(plan(&pair.mmproj, &pair.mmproj).await).as_deref(),
        Some("voice_pair_not_found")
    );
}

/// A page's listing is reused by the download of its pair: the listing is not asked again.
#[tokio::test]
async fn the_download_reuses_the_pages_listing() {
    let repo = qwen();
    let hf = Hf::new(vec![repo.clone()]).await;
    let page = Page::new();
    page.open(&hf, &repo.id, Some(16 * GB)).await.unwrap();
    let listings = || {
        hf.requests()
            .iter()
            .filter(|l| l.contains("/api/models/"))
            .count()
    };
    assert_eq!(listings(), 1);
    let reads = hf.reads();
    Downloads::new()
        .plan(
            &hf,
            pick(
                &repo.id,
                &repo.commit,
                "qwen3-tts-Q8_0.gguf",
                "mmproj-qwen3-tts-F16.gguf",
            ),
        )
        .await
        .unwrap();
    assert_eq!(listings(), 1);
    assert_eq!(hf.reads(), reads);
}

/// 0.3.0 (Task VB): a gated repository's download is refused as the Models screens refuse
/// one, before anything starts: without a token (401) it needs one, and with a token whose
/// account has not accepted the terms (403) it needs the terms accepted.
#[tokio::test]
async fn a_gated_download_needs_a_token_or_the_terms_first() {
    for (status, code) in [(401, "hf_needs_token"), (403, "hf_needs_terms")] {
        let url = models::sd::testing::serve(move |_, _| refusal(status)).await;
        let d = Downloads::new();
        let commit = "d".repeat(40);
        let e = plan_repo_download(
            &HfClient::for_test(&url),
            &RateLimit::new(),
            &d.models,
            &[],
            &pick(
                "o/Gated-TTS-GGUF",
                &commit,
                "tts-Q8_0.gguf",
                "mmproj-tts-F16.gguf",
            ),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(e.code, code, "{status}");
        assert_eq!(std::fs::read_dir(&d.models).unwrap().count(), 0);
    }
}

#[test]
fn names_and_ids() {
    assert_eq!(
        model_name("ggml-org/Kokoro-82M-GGUF", "F32"),
        "Kokoro 82M F32"
    );
    assert_eq!(model_name("o/voice_model.gguf", "Q8_0"), "voice model Q8_0");
    assert_eq!(model_name("o/Plain", "Q4_K_M"), "Plain Q4_K_M");
    // The same pair of the same repository (any case) is one model; another pair is another.
    assert_eq!(
        repo_model_id("O/R", "b.gguf", "m.gguf"),
        repo_model_id("o/r", "b.gguf", "m.gguf")
    );
    assert_ne!(
        repo_model_id("o/r", "b.gguf", "m.gguf"),
        repo_model_id("o/r", "c.gguf", "m.gguf")
    );
}
