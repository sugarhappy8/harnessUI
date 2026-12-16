//! End-to-end tests of MCP prompts and text resources through `Host` (0.6.5 C5.4a).
//!
//! This test target has `harness = false`, so this file's `main` doubles as the fake MCP
//! server started with [`FAKE_FLAG`]. Modes:
//! - `full`: declares `prompts` and `resources`, serves paged prompts/resources, hidden
//!   characters, oversized text, non-text prompt parts, blob resources, and `input_required`;
//! - `no-caps`: declares tools only (records if prompts/resources are ever requested);
//! - `slow`: declares `prompts` and `resources`, sleeps 8 s on every list call.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use mcp_host::{
    BuiltinServer, CallContext, ChatContext, Described, Host, HostError, HostOptions,
    MAX_LIST_DESCRIPTION_CHARS, MAX_LIST_NAME_CHARS, MAX_PREVIEW_BYTES, ServerConfig, ToolDef,
    ToolOutput,
};
use serde_json::{Map, Value};

const FAKE_FLAG: &str = "--mcp-host-prompts-fake-server";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(FAKE_FLAG) {
        fake::run(
            args.get(2).map(String::as_str).unwrap_or("full"),
            args.get(3).map(String::as_str),
        );
        return;
    }
    if args.iter().any(|a| a == "--list") {
        println!("prompts: test");
        return;
    }
    on_test_thread(run_all);
}

type Check = (&'static str, fn() -> Pin<Box<dyn Future<Output = ()>>>);

fn run_all() {
    let checks: &[Check] = &[
        (
            "a_server_without_the_prompts_capability_is_never_asked",
            || Box::pin(a_server_without_the_prompts_capability_is_never_asked()),
        ),
        ("lists_and_reads_prompts_with_paging_and_cleaning", || {
            Box::pin(lists_and_reads_prompts_with_paging_and_cleaning())
        }),
        ("resources_list_filter_and_text_vs_blob", || {
            Box::pin(resources_list_filter_and_text_vs_blob())
        }),
        ("invisible_and_control_characters_are_removed", || {
            Box::pin(invisible_and_control_characters_are_removed())
        }),
        ("text_over_64kb_is_cut_and_marked", || {
            Box::pin(text_over_64kb_is_cut_and_marked())
        }),
        ("input_required_prompt_is_refused", || {
            Box::pin(input_required_prompt_is_refused())
        }),
        ("a_built_in_or_unknown_server_name_is_refused", || {
            Box::pin(a_built_in_or_unknown_server_name_is_refused())
        }),
        ("a_slow_server_is_left_out_after_5_seconds", || {
            Box::pin(a_slow_server_is_left_out_after_5_seconds())
        }),
    ];
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    for &(name, make) in checks {
        eprint!("prompts: {name} ... ");
        runtime.block_on(make());
        eprintln!("ok");
    }
}

fn on_test_thread(f: fn()) {
    std::thread::Builder::new()
        .name("prompts-e2e".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(f)
        .expect("spawn test thread")
        .join()
        .expect("prompts test failed");
}

fn self_config(mode: &str, log_path: Option<&PathBuf>) -> ServerConfig {
    let exe = std::env::current_exe().expect("current_exe");
    let mut args = vec![FAKE_FLAG.to_owned(), mode.to_owned()];
    if let Some(path) = log_path {
        args.push(path.display().to_string());
    }
    ServerConfig::Stdio {
        command: exe.display().to_string(),
        args,
        env: BTreeMap::new(),
        cwd: None,
    }
}

fn new_host() -> Host {
    Host::new(HostOptions::default())
}

struct DummyBuiltin;

#[async_trait]
impl BuiltinServer for DummyBuiltin {
    fn name(&self) -> &str {
        "builtin_dummy"
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    async fn describe(
        &self,
        _tool: &str,
        _args: &Map<String, Value>,
        _chat: &ChatContext,
    ) -> Described {
        Described::Invalid("unused".into())
    }

    async fn call(
        &self,
        _tool: &str,
        _args: &Map<String, Value>,
        _action: &policy::Action,
        _ctx: CallContext,
    ) -> ToolOutput {
        ToolOutput::text("")
    }
}

async fn a_server_without_the_prompts_capability_is_never_asked() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let log = tmp.path().join("requests.log");
    let host = new_host();
    host.add_external("nocaps", self_config("no-caps", Some(&log)))
        .await
        .expect("add nocaps");
    assert!(host.prompts().await.is_empty());
    assert!(host.resources("").await.is_empty());
    let err = host
        .get_prompt("nocaps", "anything", BTreeMap::new())
        .await
        .expect_err("must refuse prompt call on no-caps server");
    assert!(matches!(err, HostError::Call(_)));
    let recorded = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        recorded.trim().is_empty(),
        "no-caps server should never receive prompts/resources requests, got: {recorded}"
    );
    host.shutdown().await;
}

async fn lists_and_reads_prompts_with_paging_and_cleaning() {
    let host = new_host();
    host.add_external("full", self_config("full", None))
        .await
        .expect("add full");

    let prompts = host.prompts().await;
    // Page 1 has 2 prompts, page 2 has 1 prompt -> 3 total.
    assert_eq!(prompts.len(), 3, "prompts: {prompts:?}");
    let p0 = prompts
        .iter()
        .find(|p| p.name == "greet")
        .expect("greet prompt");
    assert_eq!(p0.server, "full");
    assert_eq!(p0.arguments.len(), 1);
    assert_eq!(p0.arguments[0].name, "who");
    assert!(p0.arguments[0].required);

    let noisy = prompts
        .iter()
        .find(|p| p.name.starts_with("noisy"))
        .expect("noisy prompt");
    assert!(noisy.name.chars().count() <= MAX_LIST_NAME_CHARS);
    assert!(!noisy.name.contains('\u{202E}'));
    assert!(
        noisy
            .description
            .as_deref()
            .is_some_and(
                |d| d.chars().count() <= MAX_LIST_DESCRIPTION_CHARS && !d.contains('\u{200B}')
            )
    );

    let mut args = BTreeMap::new();
    args.insert("who".into(), "Ada".into());
    let res = host
        .get_prompt("full", "greet", args)
        .await
        .expect("get_prompt");
    assert!(!res.truncated);
    assert!(res.text.contains("user: Hello Ada"));
    assert!(res.text.contains("assistant: [Image omitted"));
    assert!(res.text.contains("assistant: [Embedded resource omitted"));

    host.shutdown().await;
}

async fn resources_list_filter_and_text_vs_blob() {
    let host = new_host();
    host.add_external("full", self_config("full", None))
        .await
        .expect("add full");

    let all = host.resources("").await;
    assert_eq!(all.len(), 2, "resources: {all:?}");
    let filtered = host.resources("readme").await;
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].uri, "memo://readme");

    let text = host
        .read_resource("full", "memo://readme")
        .await
        .expect("read text resource");
    assert!(!text.truncated);
    assert_eq!(text.text, "Project notes\nLine two");

    let blob_err = host
        .read_resource("full", "memo://binary")
        .await
        .expect_err("blob resource must be refused");
    assert!(
        blob_err.to_string().contains("not text"),
        "unexpected error: {blob_err}"
    );

    host.shutdown().await;
}

async fn invisible_and_control_characters_are_removed() {
    let host = new_host();
    host.add_external("full", self_config("full", None))
        .await
        .expect("add full");

    let res = host
        .get_prompt("full", "hidden", BTreeMap::new())
        .await
        .expect("hidden prompt");
    assert_eq!(res.text, "user: clean\ttext\nhere");

    host.shutdown().await;
}

async fn text_over_64kb_is_cut_and_marked() {
    let host = new_host();
    host.add_external("full", self_config("full", None))
        .await
        .expect("add full");

    let res = host
        .get_prompt("full", "huge", BTreeMap::new())
        .await
        .expect("huge prompt");
    assert!(res.truncated);
    assert!(res.text.len() <= MAX_PREVIEW_BYTES);

    host.shutdown().await;
}

async fn input_required_prompt_is_refused() {
    let host = new_host();
    host.add_external("full", self_config("modern", None))
        .await
        .expect("add modern");

    let err = host
        .get_prompt("full", "needs_input", BTreeMap::new())
        .await
        .expect_err("input_required must fail");
    assert!(
        err.to_string().contains("more input"),
        "unexpected error: {err}"
    );

    host.shutdown().await;
}

async fn a_built_in_or_unknown_server_name_is_refused() {
    let host = new_host();
    host.add_builtin(Arc::new(DummyBuiltin));
    assert!(host.prompts().await.is_empty());

    let builtin_err = host
        .get_prompt("builtin_dummy", "any", BTreeMap::new())
        .await
        .expect_err("builtin must be refused");
    assert!(matches!(builtin_err, HostError::NotFound(_)));

    let unknown_err = host
        .read_resource("no_such_server", "memo://x")
        .await
        .expect_err("unknown must be refused");
    assert!(matches!(unknown_err, HostError::NotFound(_)));

    host.shutdown().await;
}

async fn a_slow_server_is_left_out_after_5_seconds() {
    let host = new_host();
    host.add_external("full", self_config("full", None))
        .await
        .expect("add full");
    host.add_external("slow", self_config("slow", None))
        .await
        .expect("add slow");

    let start = Instant::now();
    let prompts = host.prompts().await;
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(8),
        "prompts() took too long waiting on slow server: {elapsed:?}"
    );
    assert!(prompts.iter().all(|p| p.server == "full"));
    assert_eq!(prompts.len(), 3);

    host.shutdown().await;
}

mod fake {
    use std::borrow::Cow;
    use std::path::PathBuf;
    use std::time::Duration;

    use rmcp::model::{
        ElicitRequest, ElicitRequestParams, ElicitationSchema, ErrorData, GetPromptRequestParams,
        GetPromptResponse, GetPromptResult, Implementation, InputRequest, InputRequiredResult,
        ListPromptsResult, ListResourcesResult, PaginatedRequestParams, Prompt, PromptArgument,
        PromptMessage, ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse,
        ReadResourceResult, Resource, ResourceContents, Role, ServerCapabilities, ServerConfig,
    };
    use rmcp::service::RequestContext;
    use rmcp::{RoleServer, ServerHandler, ServiceExt};

    pub fn run(mode: &str, log_path: Option<&str>) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async move {
            let server = Fake {
                mode: mode.to_owned(),
                log_path: log_path.map(PathBuf::from),
            };
            if let Ok(running) = server
                .serve((tokio::io::stdin(), tokio::io::stdout()))
                .await
            {
                let _ = running.waiting().await;
            }
        });
    }

    #[derive(Clone)]
    struct Fake {
        mode: String,
        log_path: Option<PathBuf>,
    }

    impl Fake {
        fn record(&self, method: &str) {
            if let Some(ref p) = self.log_path {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(p)
                {
                    let _ = writeln!(f, "{method}");
                }
            }
        }
    }

    impl ServerHandler for Fake {
        fn get_info(&self) -> ServerConfig {
            let caps = if self.mode == "no-caps" {
                ServerCapabilities::builder().enable_tools().build()
            } else {
                ServerCapabilities::builder()
                    .enable_prompts()
                    .enable_resources()
                    .build()
            };
            ServerConfig::new(caps).with_server_info(Implementation::new("fake-prompts", "1.0"))
        }

        fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
            if self.mode == "modern" {
                Cow::Owned(vec![ProtocolVersion::V_2026_07_28])
            } else {
                Cow::Borrowed(ProtocolVersion::KNOWN_VERSIONS)
            }
        }

        async fn list_prompts(
            &self,
            request: Option<PaginatedRequestParams>,
            _context: RequestContext<RoleServer>,
        ) -> Result<ListPromptsResult, ErrorData> {
            self.record("prompts/list");
            if self.mode == "slow" {
                tokio::time::sleep(Duration::from_secs(9)).await;
                return Ok(ListPromptsResult::default());
            }
            let cursor = request.and_then(|r| r.cursor);
            if cursor.as_deref() == Some("page2") {
                let noisy_name = format!("noisy\u{202E}{}", "x".repeat(250));
                let noisy_desc = format!("desc\u{200B}{}", "y".repeat(600));
                let p = Prompt::new(noisy_name, Some(noisy_desc), None);
                return Ok(ListPromptsResult::with_all_items(vec![p]));
            }
            let p1 = Prompt::new(
                "greet",
                Some("Greet someone"),
                Some(vec![
                    PromptArgument::new("who")
                        .with_description("Name to greet")
                        .with_required(true),
                ]),
            );
            let p2 = Prompt::new("hidden", Some("Has hidden chars"), None);
            let mut out = ListPromptsResult::with_all_items(vec![p1, p2]);
            out.next_cursor = Some("page2".into());
            Ok(out)
        }

        async fn get_prompt(
            &self,
            request: GetPromptRequestParams,
            _context: RequestContext<RoleServer>,
        ) -> Result<GetPromptResponse, ErrorData> {
            self.record("prompts/get");
            match request.name.as_str() {
                "greet" => {
                    let who = request
                        .arguments
                        .as_ref()
                        .and_then(|m| m.get("who"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("world");
                    let msgs = vec![
                        PromptMessage::new_text(Role::User, format!("Hello {who}")),
                        PromptMessage::new_image(Role::Assistant, b"png", "image/png", None, None),
                        PromptMessage::new_resource(
                            Role::Assistant,
                            "memo://x".into(),
                            Some("text/plain".into()),
                            Some("embedded".into()),
                            None,
                            None,
                            None,
                        ),
                    ];
                    Ok(GetPromptResult::new(msgs).into())
                }
                "hidden" => {
                    let msgs = vec![PromptMessage::new_text(
                        Role::User,
                        "clean\x00\u{200B}\u{202E}\u{FEFF}\ttext\r\nhere",
                    )];
                    Ok(GetPromptResult::new(msgs).into())
                }
                "huge" => {
                    let big = "a".repeat(80 * 1024);
                    let msgs = vec![PromptMessage::new_text(Role::User, big)];
                    Ok(GetPromptResult::new(msgs).into())
                }
                "needs_input" => {
                    let elicit = ElicitRequest::new(ElicitRequestParams::FormElicitationParams {
                        meta: None,
                        message: "Provide extra input".into(),
                        requested_schema: ElicitationSchema::builder().build_unchecked(),
                    });
                    let requests = std::collections::BTreeMap::from([(
                        "q".to_owned(),
                        InputRequest::Elicitation(elicit),
                    )]);
                    let req = InputRequiredResult::new(Some(requests), Some("state1".into()));
                    Ok(GetPromptResponse::InputRequired(req))
                }
                other => Err(ErrorData::invalid_params(
                    format!("unknown prompt {other}"),
                    None,
                )),
            }
        }

        async fn list_resources(
            &self,
            _request: Option<PaginatedRequestParams>,
            _context: RequestContext<RoleServer>,
        ) -> Result<ListResourcesResult, ErrorData> {
            self.record("resources/list");
            if self.mode == "slow" {
                tokio::time::sleep(Duration::from_secs(9)).await;
                return Ok(ListResourcesResult::default());
            }
            let r1 = Resource::new("memo://readme", "README")
                .with_description("Project notes")
                .with_mime_type("text/plain");
            let r2 = Resource::new("memo://binary", "Binary blob")
                .with_mime_type("application/octet-stream");
            Ok(ListResourcesResult::with_all_items(vec![r1, r2]))
        }

        async fn read_resource(
            &self,
            request: ReadResourceRequestParams,
            _context: RequestContext<RoleServer>,
        ) -> Result<ReadResourceResponse, ErrorData> {
            self.record("resources/read");
            match request.uri.as_str() {
                "memo://readme" => Ok(ReadResourceResult::new(vec![ResourceContents::text(
                    "Project notes\r\nLine two",
                    "memo://readme",
                )])
                .into()),
                "memo://binary" => {
                    Ok(
                        ReadResourceResult::new(vec![ResourceContents::BlobResourceContents {
                            uri: "memo://binary".into(),
                            mime_type: Some("application/octet-stream".into()),
                            blob: "AAAA".into(),
                            meta: None,
                        }])
                        .into(),
                    )
                }
                other => Err(ErrorData::invalid_params(
                    format!("unknown resource {other}"),
                    None,
                )),
            }
        }
    }
}
