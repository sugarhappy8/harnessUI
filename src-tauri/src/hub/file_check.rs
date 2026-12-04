//! What the chat's model runner makes of one model file, judged from the file's own first
//! bytes (0.3.0 F7). One judge stands behind the click on Download, a row of a repository's
//! page, a row of Models → Installed, the chat's model list and the load itself, so that none
//! of them offers what another then refuses.
//!
//! Only the first [`FIRST_BYTES`] are read: a kind's name is the first key of a header and the
//! model's own keys follow it, before the tokenizer's lists, which is where a header grows to
//! megabytes (38 MB in one speech model, which takes 18 seconds to read whole). What those
//! bytes do not say is "not known", never an error and never "it opens".

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use models::arch::Why;
use models::summary::ModelSummary;
use serde::Serialize;

/// Bytes read from the start of a file to tell its kind and its layout.
pub(crate) const FIRST_BYTES: u64 = 64 * 1024;

/// How long a list (Models → Installed, the chat's model list) waits for its files' first bytes
/// before it shows without them. They are read once in a session, so this is the wait of the
/// first list after a start on a slow disk, at most.
pub(crate) const LIST_WAIT: Duration = Duration::from_millis(250);

/// What the chat's model runner makes of one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileCheck {
    /// Its kind is one the runner opens, and nothing in its layout says otherwise.
    Opens,
    /// A kind the runner has not learned: a newer version of the app may open it.
    UnknownKind,
    /// A picture or video model: Studio makes those, the chat does not.
    Picture,
    /// A speech or sound model Voice cannot run: it can't chat, and nothing in the app uses it.
    Speech,
    /// 0.3.0: a speech model of a family Voice runs (`models::arch::speech_why`): it can't
    /// chat, and Voice gets it.
    Voice,
    /// An early layout of a kind the runner knows: no update changes what the file holds.
    Layout,
}

impl FileCheck {
    /// Whether the chat may load the file.
    pub fn opens(self) -> bool {
        self == Self::Opens
    }

    /// Why no update would change it, for the words of the model's page (`Why`). `None` for a
    /// file that opens, and for a kind a newer version may bring.
    pub fn why(self) -> Option<Why> {
        match self {
            Self::Picture => Some(Why::Picture),
            Self::Speech => Some(Why::Speech),
            Self::Voice => Some(Why::Voice),
            Self::Layout => Some(Why::Layout),
            Self::Opens | Self::UnknownKind => None,
        }
    }
}

/// What a file's own header says about what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kind {
    /// Its `general.architecture`, trimmed. Never empty and never "unknown".
    pub name: String,
    /// It is in an early layout the runner cannot read (`models::summary::early_layout`).
    pub early_layout: bool,
    /// Every key of the model's own was in what was read: the whole metadata, or as far as
    /// the tokenizer's keys, which follow them. Only then is "nothing is wrong with its
    /// layout" a finding.
    pub whole: bool,
}

impl Kind {
    /// From a header read whole or from megabytes of it. `None`: it names no kind.
    pub fn of_summary(s: &ModelSummary) -> Option<Self> {
        Some(Self {
            name: named(&s.architecture)?,
            early_layout: s.older_layout,
            whole: true,
        })
    }

    /// From the first bytes of a file. `None`: they name no kind (the file has none, or it
    /// lies beyond these bytes), or they are not the start of a GGUF file.
    pub fn of_first_bytes(bytes: &[u8]) -> Option<Self> {
        let header = models::gguf::read_prefix(bytes).ok()?;
        // How many entries the file says it has (after the magic, the version and the tensor
        // count): all of them read means nothing lies beyond.
        let entries = bytes
            .get(16..24)
            .and_then(|b| <[u8; 8]>::try_from(b).ok())
            .map(u64::from_le_bytes);
        let all_read = entries == Some(header.metadata.len() as u64);
        let reached_tokenizer = header.metadata.keys().any(|k| k.starts_with("tokenizer."));
        Some(Self {
            name: named(header.architecture()?)?,
            early_layout: models::summary::early_layout(&header),
            whole: all_read || reached_tokenizer,
        })
    }

    /// What the runner makes of the file. With a development engine (`dev_engine`) a kind the
    /// list of the pinned build lacks may open. `None`: not known, because the keys that tell
    /// an early layout may lie beyond what was read.
    pub fn check(&self, dev_engine: bool) -> Option<FileCheck> {
        if let Some(why) = models::arch::speech_why(&self.name) {
            Some(if why == Why::Voice {
                FileCheck::Voice
            } else {
                FileCheck::Speech
            })
        } else if models::arch::is_diffusion(&self.name) {
            Some(FileCheck::Picture)
        } else if self.early_layout {
            Some(FileCheck::Layout)
        } else if !dev_engine && !models::arch::is_supported(&self.name) {
            Some(FileCheck::UnknownKind)
        } else {
            self.whole.then_some(FileCheck::Opens)
        }
    }
}

/// Whether a file of a kind the pinned build's list lacks may still open, on the engine a load
/// starts on: a development engine (`dev_engine`) may know more, and so may the ROCm build
/// (`backend`), which is newer than the list's. The one rule the chat's model list, the
/// Installed rows, a model's settings and the load share, each keyed on the backend its load
/// would start on, so none of them dims what another lets load (Task RW2).
pub(crate) fn newer_kinds_may_open(
    dev_engine: bool,
    backend: Option<runtime::BackendKind>,
) -> bool {
    dev_engine || backend == Some(runtime::BackendKind::Rocm)
}

/// A kind's name as a file gives it, when it gives one: a header without the key reads
/// "unknown", and an empty value is no value.
fn named(architecture: &str) -> Option<String> {
    let name = architecture.trim();
    (!name.is_empty() && name != "unknown").then(|| name.to_owned())
}

/// A file's size and modification time: what its remembered kind is good for.
type Stamp = (u64, Option<SystemTime>);

/// What is remembered of local files, by path: each file's stamp when it was read, and the
/// kind its first bytes gave (`None`: none).
type Remembered = HashMap<String, (Stamp, Option<Kind>)>;

/// The kinds of local files read in this session, by path. A file is read again only when its
/// size or modification time changed.
static LOCAL: LazyLock<Mutex<Remembered>> = LazyLock::new(Default::default);
/// Files remembered at most; past it the memory starts anew (a list of models is far shorter).
const LOCAL_MAX: usize = 512;

/// The kind of the model file at `path`, from its first bytes. `None`: there is no such file,
/// or its first bytes name no kind.
pub(crate) fn local_kind(path: &Path) -> Option<Kind> {
    let meta = std::fs::metadata(path).ok()?;
    let stamp: Stamp = (meta.len(), meta.modified().ok());
    let key = path.to_string_lossy().into_owned();
    if let Ok(known) = LOCAL.lock()
        && let Some((at, kind)) = known.get(&key)
        && *at == stamp
    {
        return kind.clone();
    }
    let mut first = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(FIRST_BYTES)
        .read_to_end(&mut first)
        .ok()?;
    let kind = Kind::of_first_bytes(&first);
    if let Ok(mut known) = LOCAL.lock() {
        if known.len() >= LOCAL_MAX && !known.contains_key(&key) {
            known.clear();
        }
        known.insert(key, (stamp, kind.clone()));
    }
    kind
}

/// [`local_kind`] of one file, read on a blocking thread as a list reads its files
/// ([`local_kinds`]), but waited for: the load needs the answer. The async worker that runs the
/// load does other work meanwhile.
pub(crate) async fn local_kind_off_thread(path: std::path::PathBuf) -> Option<Kind> {
    local_kind_off_thread_with(path, local_kind).await
}

/// [`local_kind_off_thread`] with the reader given (a slow one in tests).
async fn local_kind_off_thread_with(
    path: std::path::PathBuf,
    read: impl FnOnce(&Path) -> Option<Kind> + Send + 'static,
) -> Option<Kind> {
    tokio::task::spawn_blocking(move || read(&path))
        .await
        .ok()
        .flatten()
}

/// [`local_kind`] of each of `paths`, by path. The files are read on a blocking thread and
/// waited for at most `wait`: a list shows with what is known by then, and the rest is read
/// on in the background and known the next time the list is made.
pub(crate) async fn local_kinds(paths: Vec<String>, wait: Duration) -> HashMap<String, Kind> {
    local_kinds_with(paths, wait, |path| local_kind(Path::new(path))).await
}

/// [`local_kinds`] with the reader given (a slow one in tests).
async fn local_kinds_with(
    paths: Vec<String>,
    wait: Duration,
    read: impl Fn(&str) -> Option<Kind> + Send + 'static,
) -> HashMap<String, Kind> {
    if paths.is_empty() {
        return HashMap::new();
    }
    // Filled file by file, so what was read before the wait ran out is not lost.
    let found = Arc::new(Mutex::new(HashMap::new()));
    let fill = found.clone();
    let reading = tokio::task::spawn_blocking(move || {
        for path in paths {
            if let Some(kind) = read(&path)
                && let Ok(mut found) = fill.lock()
            {
                found.insert(path, kind);
            }
        }
    });
    // Past the wait the thread reads on by itself: `local_kind` remembers what it finds.
    let _ = tokio::time::timeout(wait, reading).await;
    found.lock().map(|f| f.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::gguf::testing::Writer;

    fn header_of(kind: &str) -> Writer {
        Writer::new()
            .str("general.architecture", kind)
            .u32(&format!("{kind}.block_count"), 8)
    }

    fn check(w: Writer, dev_engine: bool) -> Option<FileCheck> {
        Kind::of_first_bytes(&w.build()).and_then(|k| k.check(dev_engine))
    }

    /// The same verdicts as the click on Download gives (`hub::download_refusal`), from the
    /// file's first bytes.
    #[test]
    fn a_file_is_judged_by_its_own_first_bytes() {
        assert_eq!(check(header_of("qwen3"), false), Some(FileCheck::Opens));
        assert_eq!(
            check(header_of("inkling2_loop"), false),
            Some(FileCheck::Opens)
        );
        assert_eq!(
            check(header_of("futurearch"), false),
            Some(FileCheck::UnknownKind)
        );
        // A development engine may know a kind the list lacks.
        assert_eq!(check(header_of("futurearch"), true), Some(FileCheck::Opens));
        // Not for chat, whatever the runner knows (it opens kokoro and moshi) and whatever the
        // engine; a kind Voice runs is a voice model (0.3.0).
        for dev_engine in [false, true] {
            assert_eq!(
                check(header_of("kokoro"), dev_engine),
                Some(FileCheck::Voice)
            );
            assert_eq!(
                check(header_of("moshi"), dev_engine),
                Some(FileCheck::Speech)
            );
            assert_eq!(
                check(header_of("whisper"), dev_engine),
                Some(FileCheck::Speech)
            );
            assert_eq!(
                check(header_of("flux"), dev_engine),
                Some(FileCheck::Picture)
            );
            // An early Inkling 2 upload: the runner knows the name and cannot read the file.
            assert_eq!(
                check(
                    header_of("inkling2").u32("inkling2.num_loops", 2),
                    dev_engine
                ),
                Some(FileCheck::Layout)
            );
        }
        assert_eq!(check(header_of("inkling2"), false), Some(FileCheck::Opens));
    }

    /// The words of the model's page for each verdict: only what no update would change has a
    /// reason of its own.
    #[test]
    fn a_verdict_says_why_no_update_would_change_it() {
        assert_eq!(FileCheck::Speech.why(), Some(Why::Speech));
        assert_eq!(FileCheck::Voice.why(), Some(Why::Voice));
        assert_eq!(FileCheck::Picture.why(), Some(Why::Picture));
        assert_eq!(FileCheck::Layout.why(), Some(Why::Layout));
        assert_eq!(FileCheck::UnknownKind.why(), None);
        assert_eq!(FileCheck::Opens.why(), None);
        assert!(FileCheck::Opens.opens());
        assert!(!FileCheck::UnknownKind.opens() && !FileCheck::Layout.opens());
        assert!(!FileCheck::Voice.opens());
        assert_eq!(
            serde_json::to_value([
                FileCheck::Opens,
                FileCheck::UnknownKind,
                FileCheck::Picture,
                FileCheck::Speech,
                FileCheck::Voice,
                FileCheck::Layout
            ])
            .unwrap(),
            serde_json::json!([
                "opens",
                "unknownKind",
                "picture",
                "speech",
                "voice",
                "layout"
            ])
        );
    }

    /// What the first bytes do not say is not known: never an error, and never "it opens".
    #[test]
    fn what_the_first_bytes_do_not_say_is_not_known() {
        // No kind at all (a patch file, a picture file without metadata).
        let nameless = Writer::new().u32("general.file_type", 15).build();
        assert_eq!(Kind::of_first_bytes(&nameless), None);
        for empty in ["", "  ", "unknown"] {
            let w = Writer::new().str("general.architecture", empty);
            assert_eq!(Kind::of_first_bytes(&w.build()), None, "{empty:?}");
        }
        // Not a GGUF file, and a file cut before its first key.
        assert_eq!(Kind::of_first_bytes(b"not a model"), None);
        assert_eq!(
            Kind::of_first_bytes(&header_of("qwen3").build()[..20]),
            None
        );
        assert_eq!(Kind::of_first_bytes(&[]), None);

        // The kind is in the bytes, the rest of the model's own keys is not (a long text
        // before them): what the kind alone settles is said, "it opens" is not.
        let long = "x".repeat(4096);
        let cut = |kind: &str| {
            let bytes = header_of(kind)
                .str("general.description", &long)
                .u32(&format!("{kind}.num_loops"), 2)
                .str("tokenizer.ggml.model", "gpt2")
                .build();
            Kind::of_first_bytes(&bytes[..2048])
        };
        let known = cut("inkling2").expect("the kind is the first key");
        assert_eq!(
            (known.name.as_str(), known.early_layout, known.whole),
            ("inkling2", false, false)
        );
        assert_eq!(known.check(false), None);
        assert_eq!(cut("kokoro").unwrap().check(false), Some(FileCheck::Voice));
        assert_eq!(
            cut("futurearch").unwrap().check(false),
            Some(FileCheck::UnknownKind)
        );
        assert_eq!(cut("futurearch").unwrap().check(true), None);

        // Read as far as the tokenizer's keys, which follow the model's own: all of them were
        // seen, though the file goes on (the tokens, megabytes of them, are not read).
        let bytes = header_of("qwen3")
            .str("tokenizer.ggml.model", "gpt2")
            .str("tokenizer.chat_template", &long)
            .build();
        let kind = Kind::of_first_bytes(&bytes[..256]).unwrap();
        assert!(kind.whole);
        assert_eq!(kind.check(false), Some(FileCheck::Opens));
    }

    /// A header read whole (or megabytes of it, as the page and the click read it) is judged
    /// the same way.
    #[test]
    fn a_header_read_whole_is_judged_the_same_way() {
        let summary =
            |w: Writer| ModelSummary::from_header(&models::gguf::read_prefix(&w.build()).unwrap());
        let kind = Kind::of_summary(&summary(header_of(" qwen3 "))).unwrap();
        assert_eq!((kind.name.as_str(), kind.whole), ("qwen3", true));
        assert_eq!(kind.check(false), Some(FileCheck::Opens));
        let early = summary(header_of("inkling2").u32("inkling2.loop.core_start", 6));
        assert_eq!(
            Kind::of_summary(&early).unwrap().check(false),
            Some(FileCheck::Layout)
        );
        let nameless = summary(Writer::new().u32("general.file_type", 15));
        assert_eq!(Kind::of_summary(&nameless), None);
    }

    /// A folder of its own for one test's files, removed when the test ends.
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("file-check-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn file(&self, name: &str, bytes: &[u8]) -> std::path::PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A local file is read once: its kind is remembered by its path, its size and its
    /// modification time, and read again only when one of them changed.
    #[test]
    fn a_local_file_is_read_once_until_it_changes() {
        let dir = Scratch::new();
        let path = dir.file("model.gguf", &header_of("aaaa1").build());
        assert_eq!(local_kind(&path).unwrap().name, "aaaa1");
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
        // Other bytes of the same length, with the time put back: nothing says the file
        // changed, so it is not read again.
        std::fs::write(&path, header_of("bbbb1").build()).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(stamp).unwrap();
        drop(file);
        assert_eq!(local_kind(&path).unwrap().name, "aaaa1");
        // A new modification time: read again.
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(stamp + Duration::from_secs(5)).unwrap();
        drop(file);
        assert_eq!(local_kind(&path).unwrap().name, "bbbb1");
        // Another size: read again.
        std::fs::write(&path, header_of("cccccc1").build()).unwrap();
        assert_eq!(local_kind(&path).unwrap().name, "cccccc1");
        // A file that names no kind, one that is no model, one that is not there.
        let junk = dir.file("junk.gguf", b"not a model");
        assert_eq!(local_kind(&junk), None);
        assert_eq!(local_kind(&junk), None);
        assert_eq!(local_kind(&dir.0.join("gone.gguf")), None);
    }

    /// Only the first bytes are read: a file whose tokenizer lists run to megabytes costs no
    /// more than a small one, and its kind is still read.
    #[test]
    fn only_the_first_bytes_of_a_large_header_are_read() {
        let dir = Scratch::new();
        let tokens = "t".repeat(4 * 1024 * 1024);
        let bytes = header_of("kokoro")
            .str("tokenizer.ggml.model", "gpt2")
            .str("tokenizer.huge", &tokens)
            .build();
        assert!(bytes.len() as u64 > 8 * FIRST_BYTES);
        let path = dir.file("large.gguf", &bytes);
        let kind = local_kind(&path).expect("the kind is in the first bytes");
        assert_eq!(kind.check(false), Some(FileCheck::Voice));
        // The same bytes cut at the limit say the same: nothing past it was needed.
        assert_eq!(
            Kind::of_first_bytes(&bytes[..FIRST_BYTES as usize]),
            Some(kind)
        );
    }

    /// A list never waits for its files longer than it says: what is known by then is given,
    /// and a file that could not be read in time is simply not known (this time).
    #[tokio::test]
    async fn a_list_shows_with_what_is_known_in_time() {
        let kind = |name: &str| Kind {
            name: name.into(),
            early_layout: false,
            whole: true,
        };
        let started = std::time::Instant::now();
        let found = local_kinds_with(
            vec!["fast.gguf".into(), "none.gguf".into(), "slow.gguf".into()],
            Duration::from_millis(100),
            move |path| match path {
                "fast.gguf" => Some(kind("qwen3")),
                "none.gguf" => None,
                _ => {
                    std::thread::sleep(Duration::from_millis(1500));
                    Some(kind("kokoro"))
                }
            },
        )
        .await;
        assert!(started.elapsed() < Duration::from_millis(1000));
        assert_eq!(found.len(), 1);
        assert_eq!(found["fast.gguf"].name, "qwen3");
    }

    /// Fix round 1, item 6: the load's first check read the file's first bytes on the async
    /// worker that runs the command, so a slow disk held up the other work of that worker. They
    /// are read on a blocking thread, as a list reads them, and the worker goes on meanwhile.
    #[tokio::test(flavor = "current_thread")]
    async fn a_load_reads_the_first_bytes_off_the_callers_thread() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let ticks = Arc::new(AtomicUsize::new(0));
        let tick = ticks.clone();
        let other_work = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(10)).await;
                tick.fetch_add(1, SeqCst);
            }
        });
        let kind = local_kind_off_thread_with("slow.gguf".into(), |_| {
            std::thread::sleep(Duration::from_millis(300));
            Kind::of_first_bytes(&header_of("qwen3").build())
        })
        .await;
        other_work.abort();
        assert_eq!(kind.map(|k| k.name).as_deref(), Some("qwen3"));
        let ticks = ticks.load(SeqCst);
        assert!(
            ticks >= 5,
            "the worker did other work {ticks} times while the file was read"
        );
        // The real reader, on a file that is not there.
        assert_eq!(
            local_kind_off_thread("/nowhere/gone.gguf".into()).await,
            None
        );
    }

    /// The real reader: every file of a list in one go, and each remembered for the next.
    #[tokio::test]
    async fn the_files_of_a_list_are_read_off_the_callers_thread() {
        let dir = Scratch::new();
        let chat = dir.file("chat.gguf", &header_of("qwen3").build());
        let speech = dir.file("speech.gguf", &header_of("kokoro").build());
        let gone = dir.0.join("gone.gguf");
        let paths: Vec<String> = [&chat, &speech, &gone]
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        let found = local_kinds(paths.clone(), Duration::from_secs(20)).await;
        assert_eq!(found.len(), 2);
        assert_eq!(found[&paths[0]].check(false), Some(FileCheck::Opens));
        assert_eq!(found[&paths[1]].check(false), Some(FileCheck::Voice));
        assert!(!found.contains_key(&paths[2]));
    }
}
