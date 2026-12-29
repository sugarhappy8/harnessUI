use super::*;
use serde_json::json;
use store::{
    ArtifactAuthor, MessageId, MessageStatus, NewArtifact, NewAttachment, NewChat, NewMessage,
    NewSource,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("chat-export-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl ExportWords {
    fn for_tests() -> Self {
        Self {
            you: "You".into(),
            assistant: "Assistant".into(),
            thinking: "Thinking".into(),
            tool: "Tool".into(),
            sources: "Sources".into(),
            artifacts: "Artifacts".into(),
            model: "Model:".into(),
            started: "Started".into(),
            attached: "Attached:".into(),
            not_kept: "(no longer kept)".into(),
            picture_too_big: "Picture left out (too big):".into(),
            app_folder: "(the app's folder)".into(),
            untitled: "Chat".into(),
            all_folder: "harnessUI chats".into(),
            tool_names: HashMap::new(),
        }
    }
}

fn default_opts() -> ExportOptions {
    ExportOptions {
        attachments: true,
        reasoning: false,
        tools: false,
    }
}

async fn make_chat(store: &Store, title: &str, model_ref: Option<&str>) -> ChatId {
    store
        .create_chat(NewChat {
            title: title.into(),
            model_ref: model_ref.map(str::to_owned),
            system_prompt: Some("Secret system prompt that is never exported.".into()),
        })
        .await
        .unwrap()
}

async fn add_msg(
    store: &Store,
    chat_id: ChatId,
    parent_id: Option<MessageId>,
    role: Role,
    content: serde_json::Value,
    reasoning: Option<&str>,
) -> MessageId {
    let id = store
        .insert_message(NewMessage {
            chat_id,
            parent_id,
            role,
            content,
            reasoning: reasoning.map(str::to_owned),
            status: MessageStatus::Complete,
            model_ref: None,
            search_text: String::new(),
        })
        .await
        .unwrap();
    store.set_leaf(chat_id, id).await.unwrap();
    id
}

fn text_json(s: &str) -> serde_json::Value {
    json!([{ "type": "text", "text": s }])
}

fn web_source(url: &str, title: &str, site: &str) -> NewSource {
    NewSource {
        url: url.into(),
        title: title.into(),
        site: site.into(),
        snippet: String::new(),
        excerpt: String::new(),
        content_sha256: None,
        official: false,
        version_note: None,
        fetched_at: None,
        ..NewSource::default()
    }
}

// 1
#[tokio::test]
async fn markdown_has_title_date_model_and_messages_in_order() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(
        &store,
        "Trip plans",
        Some("local:/models/Qwen3-8B-Q4_K_M.gguf"),
    )
    .await;
    let m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        text_json("Plan Lisbon."),
        None,
    )
    .await;
    let _m2 = add_msg(
        &store,
        chat_id,
        Some(m1),
        Role::Assistant,
        text_json("Day 1: Alfama."),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Markdown,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let md = to_markdown(&chat, &path, &parts, &opts, &words);

    assert!(md.starts_with("# Trip plans\n\nStarted "));
    assert!(md.contains("· Model: Qwen3-8B-Q4_K_M.gguf\n"));
    assert!(!md.contains("local:/models/"));
    assert!(!md.contains("Secret system prompt"));
    let you_pos = md.find("**You**").unwrap();
    let asst_pos = md.find("**Assistant**").unwrap();
    assert!(you_pos < asst_pos);
    assert!(md.contains("Plan Lisbon."));
    assert!(md.contains("Day 1: Alfama."));
}

// 2
#[tokio::test]
async fn markdown_follows_the_shown_branch_only() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Branch test", None).await;
    let root = add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        text_json("Question"),
        None,
    )
    .await;
    let _old = add_msg(
        &store,
        chat_id,
        Some(root),
        Role::Assistant,
        text_json("Old branch answer"),
        None,
    )
    .await;
    let active = add_msg(
        &store,
        chat_id,
        Some(root),
        Role::Assistant,
        text_json("Shown branch answer"),
        None,
    )
    .await;
    store.set_leaf(chat_id, active).await.unwrap();

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Markdown,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let md = to_markdown(&chat, &path, &parts, &opts, &words);

    assert!(md.contains("Shown branch answer"));
    assert!(!md.contains("Old branch answer"));
}

// 3
#[tokio::test]
async fn markdown_links_attachments_by_relative_path() {
    let tmp = TempDir::new().unwrap();
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Trip plans", None).await;

    let src1 = tmp.path().join("src1.png");
    let src2 = tmp.path().join("src2.png");
    std::fs::write(&src1, b"png-one").unwrap();
    std::fs::write(&src2, b"png-two").unwrap();

    let a1 = store
        .insert_attachment(NewAttachment {
            chat_id,
            sha256: "aaa".into(),
            mime: "image/png".into(),
            file_name: "beach photo.png".into(),
            size_bytes: 7,
            bytes_path: src1.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();
    let a2 = store
        .insert_attachment(NewAttachment {
            chat_id,
            sha256: "bbb".into(),
            mime: "image/png".into(),
            file_name: "beach photo.png".into(),
            size_bytes: 7,
            bytes_path: src2.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();

    let content = json!([
        { "type": "text", "text": "Here are two photos." },
        { "type": "image", "attachment_id": a1.0 },
        { "type": "image", "attachment_id": a2.0 }
    ]);
    let _m1 = add_msg(&store, chat_id, None, Role::User, content, None).await;

    let out_dir = tmp.path().join("out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let target = out_dir.join("Trip plans.md");
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    export_chat_to(
        &store,
        &[],
        &tz,
        chat_id.0,
        ExportFormat::Markdown,
        &opts,
        &words,
        &target,
    )
    .await
    .unwrap();

    let md = std::fs::read_to_string(&target).unwrap();
    assert!(md.contains("[beach photo.png](<Trip plans files/beach photo.png>)"));
    assert!(md.contains("[beach photo.png](<Trip plans files/beach photo (2).png>)"));
    assert_eq!(
        std::fs::read(out_dir.join("Trip plans files/beach photo.png")).unwrap(),
        b"png-one"
    );
    assert_eq!(
        std::fs::read(out_dir.join("Trip plans files/beach photo (2).png")).unwrap(),
        b"png-two"
    );
}

// 4
#[tokio::test]
async fn thinking_and_tool_lines_appear_only_when_chosen() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Tools and thinking", None).await;
    let m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        text_json("Check files"),
        None,
    )
    .await;
    let m2 = add_msg(
        &store,
        chat_id,
        Some(m1),
        Role::Assistant,
        json!([
            { "type": "text", "text": "Checking now." },
            { "type": "tool_calls", "calls": [{ "id": "c1", "name": "read_file", "arguments": {}, "recovered": false }] }
        ]),
        Some("Let me think carefully."),
    )
    .await;
    let _m3 = add_msg(
        &store,
        chat_id,
        Some(m2),
        Role::Tool,
        json!([{
            "type": "tool_result",
            "result": {
                "callId": "c1",
                "name": "read_file",
                "status": { "kind": "ok" },
                "text": "[Shortened: 500 lines]\nFirst real line\nSecond line",
                "images": [],
                "notes": []
            }
        }]),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let mut words = ExportWords::for_tests();
    words
        .tool_names
        .insert("read_file".into(), "Read a file".into());

    let off = ExportOptions {
        attachments: false,
        reasoning: false,
        tools: false,
    };
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Markdown,
        &off,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let md_off = to_markdown(&chat, &path, &parts, &off, &words);
    assert!(!md_off.contains("Let me think carefully."));
    assert!(!md_off.contains("Read a file"));

    let on = ExportOptions {
        attachments: false,
        reasoning: true,
        tools: true,
    };
    let md_on = to_markdown(&chat, &path, &parts, &on, &words);
    assert!(md_on.contains("> **Thinking**\n> Let me think carefully."));
    assert!(md_on.contains("Tool: Read a file - First real line"));

    let html_on = to_html(&chat, &path, &parts, &on, &words);
    assert!(html_on.contains("<details class=\"thinking\" open><summary>Thinking</summary>"));
    assert!(html_on.contains("Let me think carefully."));
    assert!(html_on.contains("Tool: Read a file - First real line"));
}

// 5
#[tokio::test]
async fn html_escapes_raw_html() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "XSS test", None).await;
    let body = "Inline <script>alert(1)</script> and <img src=x onerror=alert(1)>.\n\n<div>one</div>\n<div>two</div>\n";
    let _m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::Assistant,
        text_json(body),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Html,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let html = to_html(&chat, &path, &parts, &opts, &words);

    assert!(!html.contains("<script"));
    assert!(!html.contains("<img"));
    assert!(!Regex::new(r"<[^>]*\bonerror=").unwrap().is_match(&html));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;"));
    assert!(html.contains(
        "<pre class=\"raw\">&lt;div&gt;one&lt;/div&gt;\n&lt;div&gt;two&lt;/div&gt;\n</pre>"
    ));
}

// 6
#[tokio::test]
async fn html_has_the_csp_meta_and_no_external_url_in_src_or_href_attributes_except_http_links() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "CSP check", None).await;
    let _ = store
        .record_sources(
            chat_id,
            "q".into(),
            vec![web_source("https://example.org/doc", "Docs", "example.org")],
        )
        .await
        .unwrap();
    let _m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::Assistant,
        text_json(
            "See [docs](https://example.org/doc) [1] and ![pic](https://evil.test/track.png).",
        ),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Html,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let html = to_html(&chat, &path, &parts, &opts, &words);

    assert!(html.starts_with(PAGE_HEAD));
    let src_re = Regex::new(r#"\bsrc="([^"]*)""#).unwrap();
    for cap in src_re.captures_iter(&html) {
        assert!(cap[1].starts_with("data:"), "unexpected src: {}", &cap[1]);
    }
    let href_re = Regex::new(r#"\bhref="([^"]*)""#).unwrap();
    for cap in href_re.captures_iter(&html) {
        let v = &cap[1];
        assert!(
            v.starts_with("#source-") || v.starts_with("http://") || v.starts_with("https://"),
            "unexpected href: {v}"
        );
    }
}

// 7
#[tokio::test]
async fn html_keeps_only_http_and_https_links() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Links", None).await;
    let md = concat!(
        "[js](javascript:alert(1)) ",
        "[f](file:///etc/passwd) ",
        "[d](data:text/html,hi) ",
        "[rel](/local/path) ",
        "![remote](https://ex.com/a.png) ",
        "![bad](javascript:alert(2)) ",
        "[y](https://ex.com/\"onmouseover=\"alert(1)) ",
        "[z](https://ex.com/a\">'onfocus=1)"
    );
    let _m1 = add_msg(&store, chat_id, None, Role::Assistant, text_json(md), None).await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Html,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let html = to_html(&chat, &path, &parts, &opts, &words);

    assert!(!html.contains("javascript:"));
    assert!(!html.contains("file:///"));
    assert!(!html.contains("<img"));
    assert!(html.contains("js"));
    assert!(html.contains("rel"));
    assert!(
        html.contains("<a href=\"https://ex.com/a.png\" rel=\"noopener noreferrer\">remote</a>")
    );
    assert!(html.contains("&quot;onmouseover=&quot;"));
    assert!(html.contains("&quot;&gt;&#39;onfocus=1"));
    assert!(!html.contains(" onmouseover="));
    assert!(!html.contains(" onfocus="));
}

// 8
#[tokio::test]
async fn html_embeds_pictures_as_data_urls() {
    let tmp = TempDir::new().unwrap();
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Pictures", None).await;

    let small_path = tmp.path().join("small.png");
    std::fs::write(&small_path, b"tiny-png").unwrap();

    // Two 18 MiB files: each fits PICTURE_MAX (20 MiB), together 36 MiB > PRINT_PICTURES_MAX (32 MiB).
    let big1 = tmp.path().join("big1.png");
    let big2 = tmp.path().join("big2.png");
    let chunk = vec![0u8; 18 * 1024 * 1024];
    std::fs::write(&big1, &chunk).unwrap();
    std::fs::write(&big2, &chunk).unwrap();

    let a_small = store
        .insert_attachment(NewAttachment {
            chat_id,
            sha256: "s1".into(),
            mime: "image/png".into(),
            file_name: "small.png".into(),
            size_bytes: 8,
            bytes_path: small_path.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();
    let a_big1 = store
        .insert_attachment(NewAttachment {
            chat_id,
            sha256: "b1".into(),
            mime: "image/png".into(),
            file_name: "big1.png".into(),
            size_bytes: chunk.len() as u64,
            bytes_path: big1.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();
    let a_big2 = store
        .insert_attachment(NewAttachment {
            chat_id,
            sha256: "b2".into(),
            mime: "image/png".into(),
            file_name: "big2.png".into(),
            size_bytes: chunk.len() as u64,
            bytes_path: big2.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();

    let _m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        json!([
            { "type": "text", "text": "Look" },
            { "type": "image", "attachment_id": a_small.0 },
            { "type": "image", "attachment_id": a_big1.0 },
            { "type": "image", "attachment_id": a_big2.0 }
        ]),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();

    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Html,
        &opts,
        PRINT_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let html = to_html(&chat, &path, &parts, &opts, &words);

    assert!(html.contains(&format!(
        "data:image/png;base64,{}",
        BASE64.encode(b"tiny-png")
    )));
    assert!(html.contains("alt=\"big1.png\""));
    assert!(html.contains("Picture left out (too big): big2.png"));
}

/// The app's folders are taken out of the page's text, and the pictures come out byte for
/// byte, each in its place: even one whose data happens to read like a folder.
#[tokio::test]
async fn pictures_are_put_in_whole_after_the_folders_are_taken_out() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Pictures", None).await;
    add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        json!([
            { "type": "text", "text": "See /AppData/x and /appdata/y" },
            { "type": "image", "attachment_id": 1 },
            { "type": "image", "attachment_id": 2 },
        ]),
        None,
    )
    .await;
    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let picture = |name: &str, data: &str| PartFile {
        name: name.into(),
        mime: "image/png".into(),
        src: PathBuf::new(),
        link: name.into(),
        data_url: Some(format!("data:image/png;base64,{data}")),
        too_big: false,
    };
    let parts = ExportParts {
        attachments: HashMap::from([
            (1, picture("one.png", "AAA/AppData/AAA")),
            (2, picture("two.png", "BBBB")),
        ]),
        artifacts: Vec::new(),
        sources: Vec::new(),
        files_folder: None,
        app_folders: vec!["/AppData".into()],
        tz: jiff::tz::TimeZone::UTC,
    };
    let words = ExportWords::for_tests();
    let html = to_html(&chat, &path, &parts, &default_opts(), &words);
    let one = html
        .find("src=\"data:image/png;base64,AAA/AppData/AAA\" alt=\"one.png\"")
        .expect("the first picture, unchanged");
    let two = html
        .find("src=\"data:image/png;base64,BBBB\" alt=\"two.png\"")
        .expect("the second");
    assert!(one < two);
    assert!(!html.contains("See /AppData"));
    assert!(html.ends_with("</html>\n"));
}

#[test]
fn folders_are_found_in_any_letter_case() {
    let replace =
        |text: &str, needle: &str| scrub_folders_with_case(text, &[needle.to_owned()], "#", true);
    assert_eq!(replace("a C:\\X c:\\x C:\\xy", "c:\\X"), "a # # #y");
    assert_eq!(replace("aaaa", "AA"), "##");
    assert_eq!(replace("/ÉTÉ/é", "/été"), "#/é");
    assert_eq!(replace("/İx/İ", "/i\u{307}x"), "#/İ");
    assert_eq!(replace("short", "longer than it"), "short");
    assert_eq!(replace("aab", "ab"), "a#");
}

/// The first line of a chat made by "Summarise and continue in a new chat" is the app's: no
/// export puts it in the person's mouth.
#[tokio::test]
async fn the_note_about_the_earlier_chat_is_not_the_persons() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Trip (continued)", None).await;
    let note = "This chat carries on from \u{201c}A <b> trip\u{201d}.";
    let first = add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        json!([{ "type": "text", "text": note, "carried_from": "A <b> trip" }]),
        None,
    )
    .await;
    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let parts = ExportParts {
        attachments: HashMap::new(),
        artifacts: Vec::new(),
        sources: Vec::new(),
        files_folder: None,
        app_folders: Vec::new(),
        tz: jiff::tz::TimeZone::UTC,
    };
    let (opts, words) = (default_opts(), ExportWords::for_tests());
    let path = store.current_path(chat_id).await.unwrap();
    let md = to_markdown(&chat, &path, &parts, &opts, &words);
    assert!(md.contains(&format!("*{note}*")), "{md}");
    assert!(!md.contains("**You**"));
    let html = to_html(&chat, &path, &parts, &opts, &words);
    assert!(html.contains("A &lt;b&gt; trip"), "{html}");
    assert!(!html.contains("class=\"role\""));

    // What the person then says is theirs.
    add_msg(
        &store,
        chat_id,
        Some(first),
        Role::User,
        text_json("Go"),
        None,
    )
    .await;
    let path = store.current_path(chat_id).await.unwrap();
    let md = to_markdown(&chat, &path, &parts, &opts, &words);
    assert_eq!(md.matches("**You**").count(), 1);
}

// 9
#[tokio::test]
async fn citations_link_to_the_source_list() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Citations", None).await;
    let _ = store
        .record_sources(
            chat_id,
            "q".into(),
            vec![
                web_source("https://one.example", "One", "one.example"),
                web_source("https://two.example", "Two", "two.example"),
            ],
        )
        .await
        .unwrap();
    let _m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::Assistant,
        text_json("As shown [2] here, unknown [9], mixed [1, 9], both [1, 2]."),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Html,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let html = to_html(&chat, &path, &parts, &opts, &words);

    assert!(html.contains("<a class=\"cite\" href=\"#source-2\">[2]</a>"));
    assert!(html.contains("<a class=\"cite\" href=\"#source-1\">[1]</a>"));
    assert!(html.contains("unknown [9]"));
    assert!(html.contains("mixed [1, 9]"));
    assert!(html.contains("<li id=\"source-1\">"));
    assert!(html.contains("<li id=\"source-2\">"));
}

// 10
#[test]
fn file_names_drop_forbidden_characters_and_number_clashes() {
    assert_eq!(
        file_stem("Trip: <Lisbon>/2026?*", "Chat"),
        "Trip Lisbon 2026"
    );
    assert_eq!(file_stem("CON", "Chat"), "CON_");
    assert_eq!(file_stem("con", "Chat"), "con_");
    assert_eq!(file_stem("", "Chat"), "Chat");
    assert_eq!(file_stem("   ...  ", "Chat"), "Chat");
    assert_eq!(file_stem(&"a".repeat(200), "Chat").chars().count(), 80);

    // Path traversal attempts never leave the folder.
    for bad in ["..", "../x", "a/b", "..\\x"] {
        let s = file_stem(bad, "Chat");
        assert!(!s.contains('/'), "{bad} -> {s}");
        assert!(!s.contains('\\'), "{bad} -> {s}");
        assert_ne!(s, "..", "{bad} -> {s}");
        let f = file_stem(bad, "harnessUI chats");
        assert!(!f.contains('/'));
        assert!(!f.contains('\\'));
        assert_ne!(f, "..");
    }

    let tmp = TempDir::new().unwrap();
    let first = unique_name(tmp.path(), "Note", "md");
    assert_eq!(first, tmp.path().join("Note.md"));
    std::fs::write(&first, "x").unwrap();
    let second = unique_name(tmp.path(), "Note", "md");
    assert_eq!(second, tmp.path().join("Note (2).md"));
    std::fs::write(&second, "y").unwrap();
    let third = unique_name(tmp.path(), "Note", "md");
    assert_eq!(third, tmp.path().join("Note (3).md"));
}

// 11
#[test]
fn export_folder_refuses_the_apps_own_folders() {
    let tmp = TempDir::new().unwrap();
    let forbidden = tmp.path().join("app-data");
    let inside = forbidden.join("sub");
    let ok_dir = tmp.path().join("exports");
    let a_file = tmp.path().join("plain.txt");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir_all(&ok_dir).unwrap();
    std::fs::write(&a_file, "hi").unwrap();

    let forb = std::slice::from_ref(&forbidden);
    assert!(export_folder("relative/path", forb).is_err());
    assert!(export_folder(&tmp.path().join("missing").display().to_string(), forb).is_err());
    assert!(export_folder(&a_file.display().to_string(), forb).is_err());
    assert!(export_folder(&forbidden.display().to_string(), forb).is_err());
    assert!(export_folder(&inside.display().to_string(), forb).is_err());
    assert!(export_folder(&ok_dir.display().to_string(), &[forbidden]).is_ok());
}

// 12
#[tokio::test]
async fn export_all_reports_a_failed_chat_and_saves_the_rest() {
    let tmp = TempDir::new().unwrap();
    let store = Store::open_in_memory().unwrap();

    let c1 = make_chat(&store, "First chat", None).await;
    add_msg(&store, c1, None, Role::User, text_json("Hi 1"), None).await;

    let c2 = make_chat(&store, "Broken chat", None).await;
    let missing_file = tmp.path().join("deleted-photo.png");
    let att = store
        .insert_attachment(NewAttachment {
            chat_id: c2,
            sha256: "dead".into(),
            mime: "image/png".into(),
            file_name: "deleted-photo.png".into(),
            size_bytes: 10,
            bytes_path: missing_file.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();
    add_msg(
        &store,
        c2,
        None,
        Role::User,
        json!([{ "type": "text", "text": "missing" }, { "type": "image", "attachment_id": att.0 }]),
        None,
    )
    .await;

    let c3 = make_chat(&store, "Third chat", None).await;
    add_msg(&store, c3, None, Role::User, text_json("Hi 3"), None).await;

    let out_parent = tmp.path().join("dest");
    std::fs::create_dir_all(&out_parent).unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let words = ExportWords::for_tests();
    let opts = default_opts();
    let mut events = Vec::new();

    let report = export_all_to(
        &store,
        &out_parent,
        &[],
        &tz,
        &words,
        ExportFormat::Markdown,
        &opts,
        |done, total| events.push((done, total)),
    )
    .await
    .unwrap();

    assert_eq!(report.saved, 2);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].chat_id, c2.0);
    assert_eq!(report.failed[0].title, "Broken chat");
    assert!(Path::new(&report.folder).is_dir());
    assert_eq!(events, vec![(0, 3), (1, 3), (2, 3), (3, 3)]);
}

// 13
#[tokio::test]
async fn no_export_contains_a_secret() {
    let tmp = TempDir::new().unwrap();
    let app_dir = tmp.path().join("AppDataDir");
    std::fs::create_dir_all(&app_dir).unwrap();
    let app_str = app_dir.display().to_string();

    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(
        &store,
        "Secrets",
        Some("local:/home/alice/models/Qwen3-8B.gguf"),
    )
    .await;
    let m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        text_json(&format!("Path is {app_str}/db.sqlite")),
        None,
    )
    .await;
    let m2 = add_msg(
        &store,
        chat_id,
        Some(m1),
        Role::Assistant,
        json!([{ "type": "text", "text": "Done." }, { "type": "tool_calls", "calls": [{ "id": "c1", "name": "mcp_run", "arguments": {}, "recovered": false }] }]),
        None,
    )
    .await;
    add_msg(
        &store,
        chat_id,
        Some(m2),
        Role::Tool,
        json!([{
            "type": "tool_result",
            "result": {
                "callId": "c1",
                "name": "mcp_run",
                "status": { "kind": "ok" },
                "text": format!("key=${{secret:api_key}} dir={app_str}/logs"),
                "images": [],
                "notes": []
            }
        }]),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = ExportOptions {
        attachments: false,
        reasoning: false,
        tools: true,
    };
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        std::slice::from_ref(&app_dir),
        &tz,
        &chat,
        ExportFormat::Markdown,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let md = to_markdown(&chat, &path, &parts, &opts, &words);

    assert!(md.contains("${secret:api_key}"));
    assert!(!md.contains(&app_str));
    assert!(md.contains("(the app's folder)"));
    assert!(md.contains("Model: Qwen3-8B.gguf"));
    assert!(!md.contains("/home/alice/models/"));

    // Verify case-insensitive Windows rule and case-sensitive Unix rule explicitly.
    let needles = vec![r"C:\Users\Alice\AppData\Local\harnessUI".to_owned()];
    let lower_text = r"file in c:\users\alice\appdata\local\harnessui\app.db";
    assert_eq!(
        scrub_folders_with_case(lower_text, &needles, "(the app's folder)", true),
        r"file in (the app's folder)\app.db"
    );
    assert_eq!(
        scrub_folders_with_case(lower_text, &needles, "(the app's folder)", false),
        lower_text
    );
}

// 14
#[tokio::test]
async fn tool_lines_use_the_plain_names_the_window_sent() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Tool names", None).await;
    let m1 = add_msg(
        &store,
        chat_id,
        None,
        Role::Assistant,
        json!([
            { "type": "text", "text": "Running tools." },
            { "type": "tool_calls", "calls": [
                { "id": "c1", "name": "read_file", "arguments": {}, "recovered": false },
                { "id": "c2", "name": "unknown_tool", "arguments": {}, "recovered": false },
                { "id": "c3", "name": "call_tool", "arguments": { "name": "mcp_search" }, "recovered": false }
            ]}
        ]),
        None,
    )
    .await;
    let m2 = add_msg(
        &store,
        chat_id,
        Some(m1),
        Role::Tool,
        json!([{ "type": "tool_result", "result": { "callId": "c1", "name": "read_file", "status": { "kind": "ok" }, "text": "ok1", "images": [], "notes": [] } }]),
        None,
    )
    .await;
    let m3 = add_msg(
        &store,
        chat_id,
        Some(m2),
        Role::Tool,
        json!([{ "type": "tool_result", "result": { "callId": "c2", "name": "unknown_tool", "status": { "kind": "ok" }, "text": "ok2", "images": [], "notes": [] } }]),
        None,
    )
    .await;
    add_msg(
        &store,
        chat_id,
        Some(m3),
        Role::Tool,
        json!([{ "type": "tool_result", "result": { "callId": "c3", "name": "call_tool", "status": { "kind": "ok" }, "text": "ok3", "images": [], "notes": [] } }]),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = ExportOptions {
        attachments: false,
        reasoning: false,
        tools: true,
    };
    let mut words = ExportWords::for_tests();
    words
        .tool_names
        .insert("read_file".into(), "Read a file".into());
    words
        .tool_names
        .insert("mcp_search".into(), "Docs search".into());
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Markdown,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let md = to_markdown(&chat, &path, &parts, &opts, &words);

    assert!(md.contains("Tool: Read a file - ok1"));
    assert!(md.contains("Tool: unknown_tool - ok2"));
    assert!(md.contains("Tool: Docs search - ok3"));
}

// 15
#[test]
fn export_words_that_are_too_long_are_refused() {
    let mut w = ExportWords::for_tests();
    assert!(w.validate().is_ok());

    w.you = "a".repeat(201);
    assert!(w.validate().is_err());

    let mut w2 = ExportWords::for_tests();
    for i in 0..4_001 {
        w2.tool_names.insert(format!("t{i}"), "ok".into());
    }
    assert!(w2.validate().is_err());
}

// 16
#[tokio::test]
async fn a_source_that_is_not_a_web_page_shows_title_and_site_only() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Sources test", None).await;
    let _ = store
        .record_sources(
            chat_id,
            "q".into(),
            vec![
                web_source("https://ex.com/a b\"><x", "Bad ] title\n<b>x</b>", "ex.com"),
                web_source("library:7#2", "notes.pdf", "Work"),
            ],
        )
        .await
        .unwrap();
    add_msg(
        &store,
        chat_id,
        None,
        Role::Assistant,
        text_json("Web [1] and library [2]."),
        None,
    )
    .await;

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Markdown,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();

    let md = to_markdown(&chat, &path, &parts, &opts, &words);
    assert!(
        md.contains(r#"[1] [Bad \] title \<b\>x\</b\>](<https://ex.com/a%20b"%3E%3Cx>)"#),
        "unexpected md:\n{md}"
    );
    assert!(md.contains("[2] notes.pdf - Work"));
    assert!(!md.contains("library:"));

    let html = to_html(&chat, &path, &parts, &opts, &words);
    assert!(html.contains("<a class=\"cite\" href=\"#source-2\">[2]</a>"));
    assert!(html.contains("<li id=\"source-2\">[2] notes.pdf - Work</li>"));
    assert!(!html.contains("library:"));
    assert!(!html.contains("<b>x</b>"));
    assert!(!html.contains("<x"));
    assert!(html.contains("href=\"https://ex.com/a b&quot;&gt;&lt;x\""));
}

// 17
#[test]
fn the_print_folder_is_never_inside_an_app_folder() {
    let tmp = TempDir::new().unwrap();
    let temp_dir = tmp.path().join("temp");
    let local_data = tmp.path().join("local-data");
    let mac_cache = tmp.path().join("mac-cache");

    // Mac-like layout: cache outside forbidden -> <cache>/exports
    assert_eq!(
        print_page_folder(
            Some(&mac_cache),
            &temp_dir,
            std::slice::from_ref(&local_data)
        ),
        mac_cache.join("exports")
    );
    // Windows-like layout: cache equals local_data -> <temp>/harnessui-export
    assert_eq!(
        print_page_folder(
            Some(&local_data),
            &temp_dir,
            std::slice::from_ref(&local_data)
        ),
        temp_dir.join("harnessui-export")
    );
    // No cache dir -> <temp>/harnessui-export
    assert_eq!(
        print_page_folder(None, &temp_dir, std::slice::from_ref(&local_data)),
        temp_dir.join("harnessui-export")
    );
}

// 18
#[test]
fn clearing_print_pages_deletes_only_chat_pages() {
    let tmp = TempDir::new().unwrap();
    let parent_db = tmp.path().join("app.db");
    let dir = tmp.path().join("exports");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&parent_db, "parent-db").unwrap();

    let p3 = dir.join("chat-3.html");
    let p12 = dir.join("chat-12.html");
    let keep_db = dir.join("app.db");
    let keep_notes = dir.join("chat-notes.html");
    let keep_sub = dir.join("chat-4.html");
    std::fs::write(&p3, "3").unwrap();
    std::fs::write(&p12, "12").unwrap();
    std::fs::write(&keep_db, "db").unwrap();
    std::fs::write(&keep_notes, "notes").unwrap();
    std::fs::create_dir_all(&keep_sub).unwrap();

    clear_print_pages(&dir).unwrap();

    assert!(!p3.exists());
    assert!(!p12.exists());
    assert!(keep_db.exists());
    assert!(keep_notes.exists());
    assert!(keep_sub.is_dir());
    assert!(parent_db.exists());
}

// Bonus artifact check: HTML & Mermaid artifacts stay code blocks, SVG becomes data: img.
#[tokio::test]
async fn artifacts_render_safely_in_html() {
    let store = Store::open_in_memory().unwrap();
    let chat_id = make_chat(&store, "Artifacts", None).await;
    add_msg(
        &store,
        chat_id,
        None,
        Role::User,
        text_json("Make an artifact"),
        None,
    )
    .await;
    store
        .create_artifact(NewArtifact {
            chat_id,
            title: "Widget".into(),
            kind: ArtifactKind::Html,
            content: "<script>alert(1)</script>".into(),
            author: ArtifactAuthor::Model,
            after_outside: false,
        })
        .await
        .unwrap();
    store
        .create_artifact(NewArtifact {
            chat_id,
            title: "Chart".into(),
            kind: ArtifactKind::Svg,
            content: "<svg><script>alert(2)</script></svg>".into(),
            author: ArtifactAuthor::Model,
            after_outside: false,
        })
        .await
        .unwrap();

    let chat = store.get_chat(chat_id).await.unwrap().unwrap();
    let path = store.current_path(chat_id).await.unwrap();
    let tz = jiff::tz::TimeZone::UTC;
    let opts = default_opts();
    let words = ExportWords::for_tests();
    let parts = load_parts(
        &store,
        &[],
        &tz,
        &chat,
        ExportFormat::Html,
        &opts,
        PAGE_PICTURES_MAX,
        None,
    )
    .await
    .unwrap();
    let html = to_html(&chat, &path, &parts, &opts, &words);

    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("data:image/svg+xml;base64,"));
}

#[test]
fn url_helpers_handle_multibyte_utf8_without_panicking_or_mojibake() {
    assert!(!is_http_url("ééééééé"));
    assert!(!is_http_url("日本語://a"));
    assert!(is_http_url("HTTPS://example.com/café"));
    assert!(is_http_url("  http://example.com  "));
    assert_eq!(
        encode_md_url("https://example.com/café <1>"),
        "https://example.com/café%20%3C1%3E"
    );
}
