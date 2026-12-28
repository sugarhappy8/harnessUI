//! Built-in `library` MCP tool server (`search_library` and `read_passage`) (0.6.5 C1.6, C3.9).
//!
//! Built over [`LibraryBackend`] so both unit tests and `tool_catalog::tests::builtin_host()`
//! can instantiate it with a fake index. On every `describe` and `call`, the server asks
//! [`LibraryBackend::library_for_chat`] which library the chat uses (default library 1, or
//! the chat's project's own library in C3.9) and never caches that answer between calls.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use mcp_host::{BuiltinServer, CallContext, ChatContext, Described, ToolDef, ToolOutput};
use policy::{Action, Risk, Scope};
use serde_json::{Map, Value, json};
use store::{ChatId, DEFAULT_LIBRARY_ID, LibraryChunkDetail, NewSource, Source, SourceKind};

use super::queue::Queue;
use super::search::{LibrarySearch, SearchResult, one_line};

/// Server name registered in `mcp_host::Host` and `tool_catalog.rs`.
pub const SERVER_NAME: &str = "library";
/// Tool name: hybrid semantic + keyword search over the chat's library.
pub const SEARCH_LIBRARY: &str = "search_library";
/// Tool name: read surrounding passages from an already-cited library source.
pub const READ_PASSAGE: &str = "read_passage";

/// Maximum characters returned by `read_passage`.
pub const MAX_PASSAGE_READ_CHARS: usize = 8_000;
/// Maximum query length in characters.
pub const MAX_QUERY_CHARS: usize = 500;
/// Maximum results allowed per `search_library` call.
pub const MAX_RESULTS: usize = 10;
/// Default results returned when `max_results` is omitted.
pub const DEFAULT_RESULTS: usize = 6;
/// Stale scan threshold before a search kicks off a non-blocking rescan.
const PRE_SEARCH_RESCAN_AGE: Duration = Duration::from_secs(10 * 60);

/// Note appended when semantic vectors could not be used and word search answered alone.
pub const WORDS_ONLY_NOTE: &str =
    "(Searched by words only because the library embedding model was not available.)";

/// Trait backing [`LibraryServer`] so tests and `tool_catalog` can plug in a fake.
#[async_trait]
pub trait LibraryBackend: Send + Sync {
    /// Returns which library id `chat_id` searches right now (default 1 or project's own).
    async fn library_for_chat(&self, chat_id: i64) -> i64;
    /// Total indexed passages in `library_id`.
    async fn passage_count(&self, library_id: i64) -> u64;
    /// Runs a search on `library_id` (also triggers non-blocking stale rescan if needed).
    async fn search(&self, library_id: i64, query: &str, max_results: usize) -> SearchResult;
    /// Records library hits as numbered chat sources and returns `(n, url)` pairs.
    async fn record_sources(
        &self,
        chat_id: i64,
        query: &str,
        sources: Vec<NewSource>,
    ) -> Result<Vec<Source>, String>;
    /// Fetches source `n` of `chat_id`.
    async fn get_source(&self, chat_id: i64, n: u32) -> Option<Source>;
    /// Fetches neighbouring passages around `chunk_id`.
    async fn neighbours(
        &self,
        chunk_id: i64,
        before: u32,
        after: u32,
        max_chars: usize,
    ) -> Vec<LibraryChunkDetail>;
    /// Appends extra read passage text to an existing library source in `chat_id`.
    async fn extend_source(&self, chat_id: i64, n: u32, more: String) -> Result<(), String>;
}

/// Production [`LibraryBackend`] over `store::Store`, `LibrarySearch`, and `Queue`.
pub struct AppLibraryBackend {
    store: store::Store,
    search: Arc<LibrarySearch>,
    queue: Arc<Queue>,
}

impl AppLibraryBackend {
    pub fn new(store: store::Store, search: Arc<LibrarySearch>, queue: Arc<Queue>) -> Self {
        Self {
            store,
            search,
            queue,
        }
    }
}

#[async_trait]
impl LibraryBackend for AppLibraryBackend {
    async fn library_for_chat(&self, chat_id: i64) -> i64 {
        self.store
            .library_for_chat(ChatId(chat_id))
            .await
            .unwrap_or(DEFAULT_LIBRARY_ID)
    }

    async fn passage_count(&self, library_id: i64) -> u64 {
        self.store
            .library_counts(library_id)
            .await
            .map(|c| c.passages)
            .unwrap_or(0)
    }

    async fn search(&self, library_id: i64, query: &str, max_results: usize) -> SearchResult {
        // Trigger a non-blocking rescan if last check was >10 min ago; search does not wait.
        self.queue.rescan_if_older(PRE_SEARCH_RESCAN_AGE);
        self.search.search(library_id, query, max_results).await
    }

    async fn record_sources(
        &self,
        chat_id: i64,
        query: &str,
        sources: Vec<NewSource>,
    ) -> Result<Vec<Source>, String> {
        self.store
            .record_sources(ChatId(chat_id), query.to_owned(), sources)
            .await
            .map_err(|e| e.to_string())
    }

    async fn get_source(&self, chat_id: i64, n: u32) -> Option<Source> {
        self.store
            .get_source(ChatId(chat_id), n)
            .await
            .ok()
            .flatten()
    }

    async fn neighbours(
        &self,
        chunk_id: i64,
        before: u32,
        after: u32,
        max_chars: usize,
    ) -> Vec<LibraryChunkDetail> {
        self.store
            .library_chunk_neighbours(chunk_id, before, after, max_chars)
            .await
            .unwrap_or_default()
    }

    async fn extend_source(&self, chat_id: i64, n: u32, more: String) -> Result<(), String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.store
            .extend_source(ChatId(chat_id), n, more, String::new(), now)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Empty fake backend used by `tool_catalog::tests::builtin_host()` so tool schemas and
/// catalog examples are verified against the real `LibraryServer`.
#[cfg(test)]
pub struct FakeLibraryBackend;

#[cfg(test)]
#[async_trait]
impl LibraryBackend for FakeLibraryBackend {
    async fn library_for_chat(&self, _chat_id: i64) -> i64 {
        DEFAULT_LIBRARY_ID
    }
    async fn passage_count(&self, _library_id: i64) -> u64 {
        0
    }
    async fn search(&self, _library_id: i64, _query: &str, _max_results: usize) -> SearchResult {
        SearchResult {
            hits: Vec::new(),
            words_only: false,
        }
    }
    async fn record_sources(
        &self,
        _chat_id: i64,
        _query: &str,
        _sources: Vec<NewSource>,
    ) -> Result<Vec<Source>, String> {
        Ok(Vec::new())
    }
    async fn get_source(&self, _chat_id: i64, _n: u32) -> Option<Source> {
        None
    }
    async fn neighbours(
        &self,
        _chunk_id: i64,
        _before: u32,
        _after: u32,
        _max_chars: usize,
    ) -> Vec<LibraryChunkDetail> {
        Vec::new()
    }
    async fn extend_source(&self, _chat_id: i64, _n: u32, _more: String) -> Result<(), String> {
        Ok(())
    }
}

/// Built-in MCP server named `library`.
pub struct LibraryServer {
    backend: Arc<dyn LibraryBackend>,
}

impl LibraryServer {
    pub fn new(backend: Arc<dyn LibraryBackend>) -> Self {
        Self { backend }
    }

    #[cfg(test)]
    pub fn fake() -> Self {
        Self {
            backend: Arc::new(FakeLibraryBackend),
        }
    }
}

fn clean_display(text: &str) -> String {
    policy::sanitize::visible(text)
}

fn parse_search_args(args: &Map<String, Value>) -> Result<(String, usize), String> {
    let raw = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "query is empty: say what to search your library for.".to_owned())?;
    let query = one_line(raw, MAX_QUERY_CHARS);
    if query.is_empty() {
        return Err("query is empty: say what to search your library for.".into());
    }
    let max_results = match args.get("max_results") {
        None | Some(Value::Null) => DEFAULT_RESULTS,
        Some(v) => {
            let n = v
                .as_u64()
                .ok_or_else(|| "max_results must be a whole number from 1 to 10.".to_owned())?;
            if !(1..=MAX_RESULTS as u64).contains(&n) {
                return Err("max_results must be between 1 and 10.".into());
            }
            n as usize
        }
    };
    Ok((query, max_results))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Before,
    After,
    Both,
}

fn parse_read_args(args: &Map<String, Value>) -> Result<(u32, Direction), String> {
    let n = args
        .get("n")
        .and_then(Value::as_u64)
        .ok_or_else(|| "n must be a source number from 1 to 1000.".to_owned())?;
    if !(1..=1000).contains(&n) {
        return Err("n must be between 1 and 1000.".into());
    }
    let dir = match args.get("direction") {
        None | Some(Value::Null) => Direction::Both,
        Some(v) => match v.as_str() {
            Some("before") => Direction::Before,
            Some("after") => Direction::After,
            _ => return Err("direction must be \"before\" or \"after\".".into()),
        },
    };
    Ok((n as u32, dir))
}

fn library_action(tool: &str, summary: String, preview: String, payload: Value) -> Action {
    Action {
        server: SERVER_NAME.into(),
        tool: tool.into(),
        summary,
        preview,
        scope: Scope::Library,
        risk: Risk::Normal,
        read_only: true,
        outbound: false,
        keep_asking: None,
        network: false,
        hard_limit: None,
        payload,
    }
}

#[async_trait]
impl BuiltinServer for LibraryServer {
    fn name(&self) -> &str {
        SERVER_NAME
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef {
                name: SEARCH_LIBRARY.into(),
                description: "Search the user's local document library by meaning and keywords, returning numbered passages to cite as [n].".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["query"],
                    "properties": {
                        "query": {
                            "type": "string",
                            "minLength": 1,
                            "maxLength": 500,
                            "description": "What to look for in the user's documents (1 to 500 characters)."
                        },
                        "max_results": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": 10,
                            "description": "Maximum passages to return (default 6, at most 10)."
                        }
                    },
                    "additionalProperties": false
                }),
                read_only: Some(true),
                destructive: Some(false),
            },
            ToolDef {
                name: READ_PASSAGE.into(),
                description: "Read more passages immediately before or after a library source [n] from the same document.".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["n"],
                    "properties": {
                        "n": {
                            "type": "integer",
                            "minimum": 1,
                            "maximum": 1000,
                            "description": "The citation number [n] of a library source from this chat."
                        },
                        "direction": {
                            "type": "string",
                            "enum": ["before", "after"],
                            "description": "Read passages before or after [n] (omit to read both sides)."
                        }
                    },
                    "additionalProperties": false
                }),
                read_only: Some(true),
                destructive: Some(false),
            },
        ]
    }

    async fn describe(
        &self,
        tool: &str,
        args: &Map<String, Value>,
        ctx: &ChatContext,
    ) -> Described {
        let chat_id = ctx.chat_id;
        let lib_id = self.backend.library_for_chat(chat_id).await;
        match tool {
            SEARCH_LIBRARY => {
                let (query, max_results) = match parse_search_args(args) {
                    Ok(v) => v,
                    Err(msg) => return Described::Invalid(msg),
                };
                if self.backend.passage_count(lib_id).await == 0 {
                    return Described::Invalid(
                        "Your library has no indexed passages yet. Add folders in Settings → Library first."
                            .into(),
                    );
                }
                let short_q = one_line(&clean_display(&query), 120);
                let summary = format!("Search your library for: {short_q}");
                let preview = format!(
                    "Search your library for:\n{}\n\nReturns up to {max_results} matching passages from folders you added in Settings → Library.",
                    clean_display(&query)
                );
                Described::Action(library_action(
                    SEARCH_LIBRARY,
                    summary,
                    preview,
                    json!({ "query": query, "maxResults": max_results }),
                ))
            }
            READ_PASSAGE => {
                let (n, dir) = match parse_read_args(args) {
                    Ok(v) => v,
                    Err(msg) => return Described::Invalid(msg),
                };
                let Some(src) = self.backend.get_source(chat_id, n).await else {
                    return Described::Invalid(format!(
                        "There is no source [{n}] in this chat. Use search_library first."
                    ));
                };
                if src.kind != SourceKind::Library {
                    return Described::Invalid(format!(
                        "Source [{n}] is a web source, not a library document. Use read_source instead."
                    ));
                }
                let file_name = clean_display(&src.title);
                let summary = format!("Read more around source [{n}]: {file_name}");
                let dir_word = match dir {
                    Direction::Before => "before",
                    Direction::After => "after",
                    Direction::Both => "before and after",
                };
                let preview = format!(
                    "Read neighbouring passages ({dir_word}) around source [{n}] ({file_name}) from the local library index."
                );
                Described::Action(library_action(
                    READ_PASSAGE,
                    summary,
                    preview,
                    json!({ "n": n, "direction": dir_word }),
                ))
            }
            _ => Described::Invalid(format!("Unknown library tool: {tool}")),
        }
    }

    async fn call(
        &self,
        tool: &str,
        args: &Map<String, Value>,
        _action: &Action,
        ctx: CallContext,
    ) -> ToolOutput {
        let chat_id = ctx.chat.chat_id;
        let lib_id = self.backend.library_for_chat(chat_id).await;
        match tool {
            SEARCH_LIBRARY => {
                let (query, max_results) = match parse_search_args(args) {
                    Ok(v) => v,
                    Err(msg) => return ToolOutput::error(msg),
                };
                let result = self.backend.search(lib_id, &query, max_results).await;
                if result.hits.is_empty() {
                    let mut msg = format!(
                        "No passage in your library matched \"{}\".",
                        one_line(&query, 120)
                    );
                    if result.words_only {
                        msg.push('\n');
                        msg.push_str(WORDS_ONLY_NOTE);
                    }
                    return ToolOutput::text(msg);
                }

                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let new_sources: Vec<NewSource> = result
                    .hits
                    .iter()
                    .map(|h| NewSource {
                        url: format!("library:{}#{}", h.doc_id, h.ordinal),
                        title: h.file_name.clone(),
                        site: h.folder_name.clone(),
                        snippet: String::new(),
                        excerpt: h.text.clone(),
                        content_sha256: None,
                        official: false,
                        version_note: None,
                        fetched_at: Some(now),
                        kind: SourceKind::Library,
                        chunk_id: Some(h.chunk_id),
                        page: h.page,
                    })
                    .collect();

                let stored = match self
                    .backend
                    .record_sources(chat_id, &query, new_sources)
                    .await
                {
                    Ok(s) => s,
                    Err(_) => {
                        return ToolOutput::error(
                            "Matching passages were found, but they could not be recorded for this chat. Try again.",
                        );
                    }
                };
                if stored.is_empty() {
                    return ToolOutput::text(
                        "Matching passages were found, but this chat already holds the maximum number of sources.",
                    );
                }

                // Pair stored sources with their matching hits (only hits that got a number).
                let mut pairs: Vec<(&Source, &super::search::SearchHit)> = Vec::new();
                for hit in &result.hits {
                    let url = format!("library:{}#{}", hit.doc_id, hit.ordinal);
                    if let Some(src) = stored.iter().find(|s| s.url == url) {
                        pairs.push((src, hit));
                    }
                }
                if pairs.is_empty() {
                    return ToolOutput::text(
                        "Matching passages were found, but this chat already holds the maximum number of sources.",
                    );
                }

                // Respect a sensible total output budget by dropping lowest-ranked hits if needed.
                let cap_chars = 24_000usize;
                let mut body = String::new();
                let mut kept_numbers = Vec::new();
                for (src, hit) in &pairs {
                    let page_part = hit.page.map(|p| format!(", page {p}")).unwrap_or_default();
                    let block = format!(
                        "[{}] {} ({}{})\n{}\n\n",
                        src.n,
                        clean_display(&hit.file_name),
                        clean_display(&hit.folder_name),
                        page_part,
                        hit.text
                    );
                    if !kept_numbers.is_empty() && body.len() + block.len() > cap_chars {
                        break;
                    }
                    kept_numbers.push(src.n);
                    body.push_str(&block);
                }

                let nums: String = kept_numbers.iter().map(|n| format!("[{n}] ")).collect();
                let mut out = format!("Sources {nums}for: {}\n{body}", one_line(&query, 200));
                if result.words_only {
                    out.push_str(WORDS_ONLY_NOTE);
                    out.push('\n');
                }
                out.push_str(crate::search_cmd::CITE_HINT);
                ToolOutput::text(out)
            }
            READ_PASSAGE => {
                let (n, dir) = match parse_read_args(args) {
                    Ok(v) => v,
                    Err(msg) => return ToolOutput::error(msg),
                };
                let Some(src) = self.backend.get_source(chat_id, n).await else {
                    return ToolOutput::error(format!(
                        "There is no source [{n}] in this chat. Use search_library first."
                    ));
                };
                if src.kind != SourceKind::Library {
                    return ToolOutput::error(format!(
                        "Source [{n}] is a web source, not a library document."
                    ));
                }
                let Some(chunk_id) = src.chunk_id else {
                    return ToolOutput::error(
                        "That passage is no longer in the library index. Search again.",
                    );
                };
                let (before, after) = match dir {
                    Direction::Before => (3, 0),
                    Direction::After => (0, 3),
                    Direction::Both => (2, 2),
                };
                let neighbours = self
                    .backend
                    .neighbours(chunk_id, before, after, MAX_PASSAGE_READ_CHARS)
                    .await;
                if neighbours.is_empty() {
                    return ToolOutput::error(
                        "That passage is no longer in the library index. Search again.",
                    );
                }
                let file_name = Path::new(&neighbours[0].rel_path)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| src.title.clone());
                let texts: Vec<&str> = neighbours.iter().map(|c| c.text.as_str()).collect();
                let combined = texts.join("\n\n");
                // With the store's own gap, so it keeps each passage of the source once.
                let _ = self
                    .backend
                    .extend_source(chat_id, n, texts.join(store::EXCERPT_GAP))
                    .await;
                let out = format!(
                    "[{n}] {}\n\n{combined}\n\nCite it as [{n}]. Use only what the text says.",
                    clean_display(&file_name)
                );
                ToolOutput::text(out)
            }
            _ => ToolOutput::error(format!("Unknown library tool: {tool}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::index::{EmbedCallError, EmbedModelInfo, Embedder, Generations, quantize_i8};
    use super::super::queue::Queue;
    use super::super::read::{ReadOutcome, Reader, ScanReport};
    use super::*;
    use store::{LibraryDocKind, NewLibraryChunk};

    struct DummyReader;
    #[async_trait]
    impl Reader for DummyReader {
        async fn scan(&self, _root: &Path, _rem: usize) -> ScanReport {
            ScanReport::default()
        }
        async fn read_doc(
            &self,
            _root: &Path,
            _rel: &str,
            _kind: LibraryDocKind,
            _size: u64,
        ) -> ReadOutcome {
            ReadOutcome::Skip(store::LibrarySkipReason::Unreadable)
        }
    }

    struct DummyEmbedder;
    #[async_trait]
    impl Embedder for DummyEmbedder {
        async fn model_info(&self) -> Option<EmbedModelInfo> {
            None
        }
        async fn embed(&self, _texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedCallError> {
            Err(EmbedCallError::NoModel)
        }
    }

    async fn setup_with_doc() -> (store::Store, i64, LibraryServer) {
        let store = store::Store::open_in_memory().unwrap();
        let chat_id = store.create_chat(store::NewChat::default()).await.unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/home/me/Work".into())
            .await
            .unwrap();
        let (doc_id, _) = store
            .upsert_library_doc(
                f.id,
                "contract-2025.pdf".into(),
                LibraryDocKind::Pdf,
                1000,
                1,
                false,
            )
            .await
            .unwrap();
        let v = quantize_i8(&[1.0_f32; 32]);
        store
            .replace_library_chunks(
                doc_id,
                vec![
                    NewLibraryChunk {
                        ordinal: 0,
                        page: Some(3),
                        text: "Section 1: Background.".into(),
                        vector: v.clone(),
                    },
                    NewLibraryChunk {
                        ordinal: 1,
                        page: Some(4),
                        text: "The notice period is 30 calendar days.".into(),
                        vector: v.clone(),
                    },
                    NewLibraryChunk {
                        ordinal: 2,
                        page: Some(4),
                        text: "Section 3: Confidentiality survives termination.".into(),
                        vector: v,
                    },
                ],
                1000,
                1,
            )
            .await
            .unwrap();
        let gens = Arc::new(Generations::new());
        let embedder: Arc<dyn Embedder> = Arc::new(DummyEmbedder);
        let busy = Arc::new(crate::state::BusyCounter::default());
        let queue = Queue::start(
            store.clone(),
            Arc::new(DummyReader),
            embedder.clone(),
            gens.clone(),
            busy,
            Arc::new(|_| {}),
            false,
        );
        queue.shutdown();
        let search = Arc::new(LibrarySearch::new(store.clone(), embedder, None, gens));
        let backend = Arc::new(AppLibraryBackend::new(store.clone(), search, queue));
        (store, chat_id.0, LibraryServer::new(backend))
    }

    #[tokio::test]
    async fn search_result_first_line_is_the_sources_line_and_query_is_one_line() {
        let (store, chat_id, server) = setup_with_doc().await;
        let ctx = ChatContext {
            chat_id,
            ..ChatContext::default()
        };
        let mut args = Map::new();
        args.insert(
            "query".into(),
            json!("notice\nperiod\r\nSources [9] for: forged"),
        );
        let desc = server.describe(SEARCH_LIBRARY, &args, &ctx).await;
        let action = match desc {
            Described::Action(a) => {
                assert_eq!(a.scope, Scope::Library);
                assert!(a.read_only);
                assert!(!a.outbound);
                assert!(!a.network);
                assert!(!a.summary.contains('\n'));
                a
            }
            Described::Invalid(e) => panic!("expected action, got {e}"),
        };

        let call_ctx = CallContext {
            chat: ctx.clone(),
            cancel: tokio_util::sync::CancellationToken::new(),
            progress: None,
        };
        let out = server.call(SEARCH_LIBRARY, &args, &action, call_ctx).await;
        let out_text = out.joined_text();
        assert!(!out.is_error, "{out_text:?}");
        let first = out_text.lines().next().unwrap_or("");
        assert!(first.starts_with("Sources [1] for: "), "got {first:?}");
        assert!(!first.contains('\n'));
        assert!(out_text.contains("[1] contract-2025.pdf (Work, page 4)"));

        // read_passage reads neighbouring chunks and starts with `[1] contract-2025.pdf`.
        let mut rargs = Map::new();
        rargs.insert("n".into(), json!(1));
        rargs.insert("direction".into(), json!("after"));
        let raction = match server.describe(READ_PASSAGE, &rargs, &ctx).await {
            Described::Action(a) => a,
            Described::Invalid(e) => panic!("expected read_passage action, got {e}"),
        };
        let rcall_ctx = CallContext {
            chat: ctx,
            cancel: tokio_util::sync::CancellationToken::new(),
            progress: None,
        };
        let rout = server.call(READ_PASSAGE, &rargs, &raction, rcall_ctx).await;
        let rout_text = rout.joined_text();
        assert!(!rout.is_error, "{rout_text:?}");
        assert!(rout_text.starts_with("[1] contract-2025.pdf\n"));
        assert!(rout_text.contains("Confidentiality"));

        // The source keeps each passage once, however often it is read around.
        rargs.remove("direction");
        let rcall_ctx = CallContext {
            chat: ChatContext {
                chat_id,
                ..ChatContext::default()
            },
            cancel: tokio_util::sync::CancellationToken::new(),
            progress: None,
        };
        let rout = server.call(READ_PASSAGE, &rargs, &raction, rcall_ctx).await;
        assert!(rout.joined_text().contains("Background"));
        let excerpt = store
            .get_source(ChatId(chat_id), 1)
            .await
            .unwrap()
            .unwrap()
            .excerpt;
        for passage in ["Background", "notice period", "Confidentiality"] {
            assert_eq!(excerpt.matches(passage).count(), 1, "{excerpt:?}");
        }
    }

    #[tokio::test]
    async fn project_library_is_checked_on_every_call() {
        let (store, chat_id, server) = setup_with_doc().await;
        let proj = store.create_project("Research".into()).await.unwrap();
        let _lib_id = store.create_project_library(proj.id).await.unwrap();
        store
            .set_chat_project(ChatId(chat_id), Some(proj.id))
            .await
            .unwrap();

        let ctx = ChatContext {
            chat_id,
            ..ChatContext::default()
        };
        let mut args = Map::new();
        args.insert("query".into(), json!("notice period"));
        // The project's own library is empty, so describe refuses (never sees default library 1!).
        let desc = server.describe(SEARCH_LIBRARY, &args, &ctx).await;
        assert!(matches!(desc, Described::Invalid(_)));
    }
}
