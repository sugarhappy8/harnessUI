# harnessUI 0.5.0 - design: export a chat (C2 step 1)

The design block of C2 step 1: export one chat as Markdown, as a web page or as a PDF, and export
every chat at once. The release's short version is in docs/dev/0.5.0/design.md ("Part 3 - export
and small safe items", C2 step 1) and the build order in docs/dev/0.5.0/plan.md (C2.1-C2.3).
Step 2 (back up and restore) is built later in this same release from
docs/dev/0.5.0/added/backup-undo.md (tasks C2.5a to C2.5g, C2.6 and C2.7); nothing here designs
it. Step 1 only has to leave room for it (see "Room for step 2").

Line numbers below were read on `claude/0.5.0` at 93ab5de on 2026-12-10, re-read after merging
the release branch at 127dcee (the store, the preview harness and ArtifactsTab.tsx had moved), and
the ones a review found stale (design.md's B2.1 lines, Cargo.toml, src/lib/trustedTypes.ts, Voice's
caller of `export_target`) corrected in the second fix round. If a line has moved since, search
for the quoted code.

---

## Problem

A conversation can't leave the app. The only way to keep a chat outside harnessUI is to copy it
one message at a time. There is no Markdown file, no web page, no PDF, and no way to save every
chat at once, for example before trying the app on the other computer or before a reinstall.

## Today

- **Copying.** Each message has its own Copy button (`aria-label="Copy message"`,
  src/components/MessageItem.tsx:494). Nothing copies or saves a whole chat.
- **The chat list's rows** have Rename and Delete only (src/components/Sidebar.tsx:467 and :479).
- **Saving a file the app made** exists for artifacts: the panel's menu item *Save to file…*
  calls `save` from `@tauri-apps/plugin-dialog` with `defaultPath: fileName(artifact.title, ext)`
  and a filter for the kind, then `api.exportArtifact` (src/components/workbench/ArtifactsTab.tsx:
  529-535, `save` imported as `saveDialog`, :3). `fileName` (src/components/artifacts/when.ts:15-27)
  replaces control characters and
  `<>:"/\|?*` with a space, folds spaces, drops trailing dots and spaces, cuts to 80 characters,
  and falls back to "artifact". The Rust side is `export_artifact` (src-tauri/src/artifacts.rs:
  670-705), which takes its forbidden folders from `crate::permissions::forbidden_for_tools`
  (src-tauri/src/permissions.rs:161-166: local data, data, logs, the install folder and the
  browser's key stores, from `forbidden_folders`, :130-152) and checks the chosen path with
  `export_target(path, ext, forbidden)` (src-tauri/src/artifacts.rs:630-665): absolute, the right
  extension, an existing folder, not inside one of the app's folders, not onto a folder.
  `export_target` is already shared by Studio (src-tauri/src/studio/actions.rs:127) and Voice
  (src-tauri/src/voice/clips.rs:1360, `save_as_with(…, crate::artifacts::export_target)`); its test is
  `an_export_goes_only_where_a_document_of_its_kind_may_go` (src-tauri/src/artifacts.rs:789).
  `export_artifact` does not check the window (no `only_main_window`); new commands must.
- **What a chat is in the store.** `Chat` (crates/store/src/chats.rs:63-84) has `title`,
  `model_ref`, `system_prompt`, `leaf_message_id`, `created_at`, `updated_at`, `archived`.
  `Message` (:192-225) has `role`, `content` (a JSON array of parts), `reasoning`, `status`,
  `model_ref`, `created_at`. The branch being shown is `Store::current_path(chat_id)` (:764-766;
  the kit's :730 was the 0.4.1 line), which walks `leaf_message_id` up to the root (`path_to`,
  :632, called by `current_path`, :649). `Store::list_chats` (:701) with `include_archived: true,
  limit: 0` lists every chat as `ChatSummary` rows (:102), not `Chat`s; one `Chat` is
  `Store::get_chat(id)` (:695).
- **Content parts.** A user message's content is a text part then its attachment parts:
  `{"type":"image","attachment_id":n}` and `{"type":"document","attachment_id":n,"name":…}`
  (src-tauri/src/chat.rs:36-45, examples at :1284-1290). `text_of` (src-tauri/src/chat.rs:19-31)
  joins the text parts (and accepts a plain string). An assistant message's tool calls are a
  `{"type":"tool_calls","calls":[CallRecord]}` part (`tool_calls_of`, :337-357); a tool message
  carries one `{"type":"tool_result","result":ResultRecord}` part (`tool_result_of`, :359-375).
  `ResultRecord` (crates/agent/src/history.rs:95-115) has `call_id`, `name`, `status`, `text`,
  `images`, `notes`; the text a card shows is `crate::turns::shown_result_text`
  (src-tauri/src/turns.rs:2246-2252: the text, or the notes when the text is empty).
- **Attachments** are rows of `attachments` (crates/store/src/tools.rs:151-170: `file_name`,
  `mime`, `size_bytes`, `bytes_path`, an absolute path inside the app's data folder), listed per
  chat by `Store::attachments_for_chat` (:561).
- **Artifacts** belong to a chat, not to a branch: `Store::list_artifacts` (crates/store/src/
  artifacts.rs:392) and `Store::artifact_version(chat, id, None)` for the newest (:415). Kinds and
  their extensions: Markdown `md`, HTML `html`, SVG `svg`, Mermaid `mmd` (`extension`,
  src-tauri/src/artifacts.rs:615-622).
- **Sources** of web searches are numbered per chat (`Source`, crates/store/src/sources.rs:69-100,
  `n`, `url`, `title`, `site`); `Store::list_sources` (:370). An answer cites `[n]`; the webview
  finds citations with one pattern, a single `[n]` always and a list `[1, 2]` only when every
  number is a source (src/components/sources/citations.ts:13 and :23-35).
- **Plain tool names exist only in the webview.** `TOOL_NAMES` (src/lib/words.ts:2065) gives every
  built-in tool a plain name; `toolLook(name, title)` (:2160-2167) picks that name, else an MCP
  server's own title, else the raw name. MCP titles come from the `list_tool_titles` command
  (src-tauri/src/mcp_cmd.rs:1814) through `useToolTitles` (src/lib/toolTitles.ts:17-38). The Rust
  tool catalog's `Entry` (src-tauri/src/tool_catalog.rs:20-35) has `name`, `group`, `purpose`,
  `keywords`, `rank`, `examples`, and no plain name. src/lib/toolNames.test.ts keeps `TOOL_NAMES`
  in step with the catalog.
- **Model names.** A local chat's `model_ref` is `local:<absolute path of the .gguf>`
  (src-tauri/src/chat.rs:866; src-tauri/src/computer_cmd.rs:111), an endpoint's is
  `remote:<endpoint id>:<model id>`. The webview never shows a raw reference: `replyModelName`
  (src/components/ChatView.tsx:50-57) shows the list's name, else the file's name, else the id on
  the endpoint, else nothing.
- **Secrets.** MCP secrets are stored as `${secret:<name>}` placeholders and resolved only when a
  server starts (crates/mcp-host/src/secrets.rs:1-23). Nothing in a chat's rows is a resolved
  secret by design; an export reads rows only.
- **The chat header.** The System prompt button (src/components/ChatView.tsx:731-740,
  `aria-label="System prompt"`, class `PROMPT_BUTTON`, :133: an icon under the `@5xl` container
  width, icon and words above it) sits between ApprovalModeMenu (:730) and Panel (:741-750). Its
  dialog is controlled by `promptOpen` (:276) and drawn at :1001. B1.1's
  src/components/HeaderMoreMenu.tsx and src/store/header.ts do not exist yet; per
  docs/dev/0.5.0/chat-design.md (B1.1, :292 and :626), More appears only in the compact header
  (narrower than 56rem) and takes extra items through a `children` slot, while the wide header
  stays today's JSX. B2.1, in the same release (docs/dev/0.5.0/design.md:589-590, "More takes
  `items`; the wide header passes System prompt and Panel only"), then gives the wide header a More
  menu too, deletes the System prompt and Panel buttons from the row, and tests "no System prompt
  or Panel button" (design.md:600-601). The B2.0 design (branch `claude/0.5.0-B2.0-design`,
  65472c6, not merged yet) keeps `children` for other tasks' items, drawn in both layouts after
  Panel beside the chat, and names C2.2's Export chat… as one of them. In the plan
  (.cache/plan/tasks-all.json) C2.1 and C2.2 depend on B1.1; B2.1 depends on B1.1 and B3.1, and
  C2.2 does not depend on B2.1, so either may land first.
- **Settings → General** is `General()` (src/components/SettingsDialog.tsx:61-112): Theme, About,
  then Steps per turn, Same-call limit, Notifications, Default system prompt, Updates, Model
  catalog, each behind `ipc.isTauri()`.
- **The webview's rules that touch printing.** The app's Content-Security-Policy
  (src-tauri/tauri.conf.json:59) has `frame-src artifact://sandbox.localhost
  http://artifact.sandbox.localhost` and ends with `require-trusted-types-for 'script'`; it has no `trusted-types` directive, so a
  browser does not limit policy names or refuse a second policy of the same name. Writing a
  plain string to an HTML sink (`innerHTML`, and `iframe.srcdoc`) throws in Chromium (WebView2) and
  recent WebKit unless a policy makes it trusted; the app's only policy is the `default` one in
  src/lib/trustedTypes.ts:16-51, which lets exactly Radix Select's fixed style through.
  ARCHITECTURE.md says "one default Trusted Types policy" twice: in 13.2's CSP bullet (:1186) and
  in the D13 paragraph (:1354).
- **The tests' Trusted Types stand-in** (src/lib/testing/trustedTypes.ts, run for every test by
  src/lib/testing/enforceTrustedTypesSetup.ts) enforces only `innerHTML`, `outerHTML` and
  `insertAdjacentHTML` and says in its header that `srcdoc` is not covered (:5-10). Its
  `createPolicy` throws on a second policy of the same name (:42), and the object it returns gives
  back a plain string from `createHTML` (:44), so nothing in it can tell a policy's value from a
  string. Its `vet` (:53) lets every value that is not a string through unchecked.
- **The lint rule on HTML sinks** (eslint.config.js:8-12) bans `innerHTML`, `outerHTML` and
  `insertAdjacentHTML`; `srcdoc` is not in the list, and nothing in src/ sets it today.
- **words.test.ts** has one `describe` per release item (for example `[0.4.0 A3]` at
  src/lib/words.test.ts:2132 and `[0.5.0 B20.3]` at :2254) and no scan of the whole file: a new
  block is checked by nothing until its own `describe` is written.
- **Opening a file with the system** from Rust: `app.opener().open_path(…)`
  (src-tauri/src/skills_cmd.rs:398-403, src-tauri/src/logging.rs:74-82). The webview's own
  `open_url` is scoped to http(s), mailto, tel and two macOS panes
  (`open_url_scope_is_the_two_privacy_panes`, src-tauri/src/commands.rs:187).
- **The app's folders on each system.** `forbidden_folders` (src-tauri/src/permissions.rs:130-152)
  starts from `app_local_data_dir()`, `app_data_dir()` and `app_log_dir()`. Tauri's
  `app_cache_dir()` is `dirs::cache_dir()/<identifier>` (tauri 2.12.5, src/path/desktop.rs:278-284).
  On the Mac that is `~/Library/Caches/<identifier>`, outside every forbidden folder; on Linux
  `~/.cache/<identifier>`, outside too. On Windows `dirs::cache_dir()` *is* `data_local_dir()`
  (dirs 7.0.0, src/win.rs:7), so `app_cache_dir()` is `%LOCALAPPDATA%\<identifier>`, the same
  folder as `app_local_data_dir()`, which holds the database and is forbidden.
- **The store in tests.** `Store::open_in_memory()` (crates/store/src/actor.rs:104). `AppState`
  is built only in `run()` (src-tauri/src/lib.rs:696); there is no test constructor for it and no
  mock `AppHandle` in src-tauri/src, so a function a unit test calls must not take either.
- **Mac detection:** `isMac` (src/lib/shortcut.ts:13, B20.3).
- **Dependencies.** `jiff` (Cargo.toml:120, local time zones), `base64` (:113) and `zip` (:122) are
  in the workspace. `pulldown-cmark` is not.
- **Registration.** `only_main_window` (src-tauri/src/commands.rs:41-49);
  `commands_list_matches_capabilities` (:141); `tauri::generate_handler!` (src-tauri/src/lib.rs:198,
  `export_artifact` at :346); `count_chats` is the newest ipc example (src/lib/ipc.ts:87,
  src/lib/ipc.test.ts:132, e2e/preview/mock/ipc.ts:1196).
- **Preview.** Size loops use `TALK_SIZES` (e2e/preview/shoot.mjs:651); ids are added to
  `NOT_STUDIO` (:46) by prefix (as at :898 for `a6-`). A screen with `platform` gets an init script
  that sets `navigator.platform` (:1072-1076; B20.3's comment at :803-809). The mock answers
  `plugin:dialog|save` with a WAV path for every caller (e2e/preview/mock/ipc.ts:1014-1015) and
  `plugin:dialog|open` by its filters (:805).

## Design

### What the person sees

- **Export chat…** in the chat header's More menu once the header has one, after Panel beside the
  chat. Until then (in the wide header before B2.1), an icon button (a Download icon) right after
  System prompt, with the same look. Which of the two the person sees depends on which of B1.1 and
  B2.1 are in when C2.2 lands; see Placement for the three cases.
- It opens **Export this chat**, a small dialog:

  ```
  Export this chat ──────────────────────────── x
   Format
    (•) Markdown   A text file that most apps open.
    ( ) Web page   One file that opens in any browser, without the internet.
    ( ) PDF        Opens the page so you can print it. Choose Save as PDF there.
   [x] Include attached files and artifacts
   [ ] Include the model's thinking
   [ ] Include tool details    One line for each tool the model used.
                                         [Cancel] [Export…]
  ```

  - Markdown or Web page: **Export…** opens the system's save dialog with the chat's title as the
    name (`Trip plans.md`, `Trip plans.html`). After saving, the dialog stays open with a status
    line (`role="status"`) "Saved to <path>" above its buttons, and Cancel and Export… give way to
    one **Close**. The app has no shared toast (the only notice is Talk's own, src/store/talk.ts:
    416), so the line lives in the dialog. Cancelling the save dialog changes nothing. An error
    shows in the dialog with the app's ErrorBanner.
  - PDF: **Export…** opens the system's print dialog on Windows, and the dialog closes when the
    print dialog has. On the Mac, and on Windows when the webview cannot print, the app opens the
    page in the default browser and the dialog shows "Your browser opened the chat. Print it from
    there to save a PDF." with Close (see Print). The PDF hint is one line that is true both ways:
    the page opens (in the print dialog or in the browser) and the person picks Save as PDF.
- **Settings → General → Your chats and data**, right after About: **Export all chats…** and the
  hint "Saves every chat as a file you can open anywhere." It opens the same dialog titled
  **Export all chats**, with Markdown and Web page only (no PDF), the same three choices, and
  **Choose a folder…**. Then the system's folder picker. While it runs, the block shows
  "Saving chats: 12 of 40" and the button is off. At the end: "Saved 40 chats to <folder>." and, if
  some failed, "These could not be saved: Trip plans, Old notes." The chats that worked are saved.
- **Markdown file.** `# <title>`, a line "Started 2026-12-09 · Model: Qwen3-8B-Q4_K_M.gguf", then
  each message on the shown branch in order under `**You**` or `**Assistant**`, separated by a
  rule. With attached files on, a folder `<name> files` beside the `.md` holds the files attached in
  the chat and each artifact's newest version; the Markdown links to them by relative path
  (`[photo.png](<Trip plans files/photo.png>)`, the angle-bracket form, so spaces work). A
  "Sources" list at the end gives each cited web source as one line, `[n] [Title](<https://…>)`
  (the web page: `[n]` and the title as a link). A source that is not a web page (C1's library
  passages, address `library:<doc id>#<ordinal>`, title the file name, site the folder name;
  docs/dev/0.5.0/added/ask-my-folder.md:16 and :606) is `[n] Title - site`, with no address and no
  link, in both formats. The exact rules are under "What goes in" (Sources).
- **Web page.** One `.html` file, readable offline in any browser, light or dark with the system.
  Pictures sent in the chat are inside the file. Code blocks show their language name above them.
  `[n]` links to the numbered source list at the end. Thinking, when chosen, is an open
  `<details>` block. The page runs no script and loads nothing.

### Code: the export module (C2.1)

`src-tauri/src/chat_export.rs` (new file), with its tests in `src-tauri/src/chat_export_tests.rs`
(new file, the `voice/clips_tests.rs` pattern) if the module passes about 800 lines.

```rust
/// What the person ticked in the dialog.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions { pub attachments: bool, pub reasoning: bool, pub tools: bool }

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat { Markdown, Html }

/// The words the file holds, sent by the webview from src/lib/words.ts (EXPORT_WORDS.file)
/// with the plain tool names (see "Plain tool names"). Every field is checked for length.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportWords {
    pub you: String, pub assistant: String, pub thinking: String, pub tool: String,
    pub sources: String, pub artifacts: String, pub model: String, pub started: String,
    pub attached: String, pub not_kept: String, pub picture_too_big: String,
    pub app_folder: String, pub untitled: String, pub all_folder: String,
    /// Raw tool name -> the name its card shows. At most 4,000 entries of 200 characters.
    pub tool_names: HashMap<String, String>,
}

/// What the rows point to, loaded once per chat by `load_parts`, so the builders stay pure.
pub struct ExportParts {
    pub attachments: HashMap<i64, PartFile>,   // by attachment id
    pub artifacts: Vec<ArtifactFile>,          // newest version of each, oldest artifact first
    pub sources: Vec<SourceRef>,               // n, title, url, site
    pub files_folder: Option<String>,          // "<name> files" when files are written (Markdown)
    pub app_folders: Vec<String>,              // forbidden folders, to take out of any text
    pub tz: jiff::tz::TimeZone,                // the system's; UTC in tests
}
pub struct PartFile { pub name: String, pub mime: String, pub src: PathBuf,
    pub link: String /* unique name inside files_folder */, pub data_url: Option<String> }
pub struct ArtifactFile { pub title: String, pub kind: ArtifactKind, pub content: String,
    pub link: String }
/// `site` is the source's own `site` column: a web site's name, or a library passage's folder.
pub struct SourceRef { pub n: u32, pub title: String, pub url: String, pub site: String }

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportAllReport { pub folder: String, pub saved: u32, pub failed: Vec<FailedChat> }
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedChat { pub chat_id: i64, pub title: String }

/// Picture budgets: a saved web page, and the page sent to the webview for printing.
pub const PICTURE_MAX: u64 = 20 * 1024 * 1024;          // one picture, both
pub const PAGE_PICTURES_MAX: u64 = 200 * 1024 * 1024;   // a saved .html file
pub const PRINT_PICTURES_MAX: u64 = 32 * 1024 * 1024;   // export_chat_html's page (IPC, srcdoc)

// No Tauri type below this line: the tests call these on Store::open_in_memory().
pub async fn load_parts(store: &store::Store, forbidden: &[PathBuf], tz: &jiff::tz::TimeZone,
    chat: &store::Chat, format: ExportFormat, opts: &ExportOptions, pictures_max: u64,
    files_folder: Option<String>) -> AppResult<ExportParts>;
pub fn to_markdown(chat: &store::Chat, path: &[store::Message], parts: &ExportParts,
    opts: &ExportOptions, words: &ExportWords) -> String;
pub fn to_html(chat: &store::Chat, path: &[store::Message], parts: &ExportParts,
    opts: &ExportOptions, words: &ExportWords) -> String;
/// One chat into `target` (already checked by export_target): files folder first, then the file.
pub async fn export_chat_to(store: &store::Store, forbidden: &[PathBuf], tz: &jiff::tz::TimeZone,
    chat_id: i64, format: ExportFormat, opts: &ExportOptions, words: &ExportWords,
    target: &Path) -> AppResult<PathBuf>;
/// Every chat into a new dated folder inside `folder` (already checked by export_folder).
pub async fn export_all_to(store: &store::Store, folder: &Path, forbidden: &[PathBuf],
    tz: &jiff::tz::TimeZone, words: &ExportWords, format: ExportFormat, opts: &ExportOptions,
    progress: impl FnMut(u32, u32) + Send) -> AppResult<ExportAllReport>;
pub(crate) fn export_folder(path: &str, forbidden: &[PathBuf]) -> Result<PathBuf, String>;
pub(crate) fn file_stem(title: &str, untitled: &str) -> String;
pub(crate) fn unique_name(folder: &Path, stem: &str, ext: &str) -> PathBuf;
/// Where the browser-print page goes (see open_export_in_browser).
pub(crate) fn print_page_folder(cache: Option<&Path>, temp: &Path, forbidden: &[PathBuf]) -> PathBuf;
/// Deletes only the files named `chat-<digits>.html` directly inside `folder`.
pub(crate) fn clear_print_pages(folder: &Path) -> std::io::Result<()>;
pub const PAGE_HEAD: &str;    // the page's fixed first lines, CSP included (exact text below)
pub const PAGE_STYLE: &str;   // the one fixed <style> block
```

The kit's signatures gain `words` (the decision below) and `ExportParts` gains the time zone, the
files folder name and the app folders; the builders stay pure functions of rows. Tauri stays in
the four command handlers: each takes the store (`state.store`), the forbidden folders
(`crate::permissions::forbidden_for_tools(&app)`, turned into `PathBuf`s), the system's time zone
(`jiff::tz::TimeZone::system()`) and, for Export all, a closure that emits `export-progress`, and
calls the functions above. The tests pass `Store::open_in_memory()`, a temp folder as the only
forbidden folder, `TimeZone::UTC` and a closure that records its calls.

**What goes in, in order.**
- The messages of `store.current_path(chat.id)`: user and assistant messages, in order.
  System messages are never stored. An assistant message whose text is empty and that has no tool
  calls (a failed or empty reply) is left out. The chat's system prompt is not exported.
- A message's text is `crate::chat::text_of(&message.content)`. Its attachment parts become, with
  attached files on, a link to the copied file (Markdown) or the picture itself / the file's name
  (web page); with them off, a line "Attached: notes.txt". An attachment whose row is gone (the
  person removed it) is "Attached: notes.txt (no longer kept)". An attachment whose row is there
  but whose file can't be read fails the export (see Export all).
- Thinking (`message.reasoning`) only when chosen: a quoted block under `> **Thinking**`
  (Markdown) or `<details open><summary>Thinking</summary>…</details>` (web page; open, so a PDF
  prints it).
- Tool details only when chosen: for each `tool_result` part of a tool message on the path, one
  line, "Tool: <plain name> - <first line>", where the first line is the first line of
  `shown_result_text` that is not empty and does not start with `[Shortened:` (the rule of
  `TOOL_CARD.failureReason`, src/lib/words.ts), cut to 200 characters with "…". A `call_tool` call
  is named by the tool it calls (its `name` argument, from the assistant's `CallRecord`), as the
  card does. Tool messages are otherwise left out, and so are the pictures a tool returned.
- Artifacts, with attached files on: Markdown writes each newest version as
  `<files folder>/<artifact title>.<ext>` and lists them under "Artifacts" with links. The web page
  ends with an "Artifacts" section: a Markdown artifact is rendered through the same safe renderer;
  an SVG artifact is a picture (`<img src="data:image/svg+xml;base64,…">`, where an SVG runs no
  script); HTML and Mermaid artifacts are code blocks of their source, never live.
  - The files in `<name> files` are not made safe the way the web page is: an HTML or SVG
    artifact is written as the model wrote it (as *Save to file…* already does), so opening that
    `.html` or `.svg` in a browser runs its scripts there (a top-level SVG document runs its
    `<script>`, unlike an SVG drawn through `<img>`); C2.3's SECURITY.md line says so. Artifact text still has the
    app's folders replaced like all text. Attachments are copied byte for byte (`tokio::fs::copy`),
    never cleaned, under names that went through `file_stem` (and `unique_name` in the folder).
- Sources: the sources cited by the exported text, by number, at the end. A `[n]` with no stored
  source stays text. A source whose `url` starts with `http://` or `https://` (case-insensitive)
  is, in Markdown, exactly the line `[n] [Title](<url>)`, and on the web page
  `<li id="source-n">[n] <a href="url" rel="noopener noreferrer">Title</a></li>` (the address
  attribute-escaped, see Web page rules). Any other source (a `library:` address today, or
  anything later) is `[n] Title - site`: no address and no link in either format, and an empty site
  leaves out " - site". An empty title is the address (web) or the site (other).
  - Titles and sites come from web pages and file names, so before they are written each is made
    one line (every newline, carriage return and tab becomes a space, spaces folded, ends trimmed)
    and, in Markdown, `\`, `[`, `]`, `<` and `>` get a backslash in front, so a title cannot close
    the link or start markup of its own. In the Markdown address, a space, `<`, `>` and any
    control character are percent-encoded (`%20`, `%3C`, `%3E`, …), so the address cannot leave
    its angle brackets. On the web page they are escaped like all text. The rule reads only the start of the
  address, so it needs nothing from C1.3's schema; the `[n]` in the text still links to the list
  entry on the web page.

**The header line.** `# <title>`, then "<started> <date> · <model> <name>". The date is
`chat.created_at` in the system's time zone as `YYYY-MM-DD` (jiff). The model name follows
`replyModelName`'s rule without the list: for `local:<path>` the file's name (the last part of the
path), for `remote:<n>:<id>` the id, and for anything else nothing (the "· Model" part is left
out). The chat's `model_ref`, else the newest assistant message's. Never the raw reference, never a
path.

**Web page rules** (the release's review focus 4).
- `PAGE_HEAD` is a constant and ends after the referrer meta. Its exact text, five lines each
  ending in `\n`, is the one source for the Rust constant and printPage.ts's copy:

  ```html
  <!DOCTYPE html>
  <html lang="en">
  <meta charset="utf-8">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
  <meta name="referrer" content="no-referrer">
  ```

  Every page is `PAGE_HEAD`, then `<title>` with the chat's title (escaped, and cleaned of the
  app's folders like all text), then `PAGE_STYLE`, then `<body>`. `PAGE_STYLE` is a second constant
  (`<style>…</style>\n`, fixed): a 45rem column, system fonts, light and dark through
  `prefers-color-scheme`, code blocks in a frame, `@media print` with no page background. Only
  `PAGE_HEAD` is compared between Rust and TypeScript and required at the start of a printed page;
  the style can change without touching printPage.ts.
- Markdown to HTML with `pulldown-cmark` (new dependency, MIT; "turns the chat's Markdown into the
  exported web page; widely used"), `default-features = false, features = ["html"]`, with tables,
  strikethrough and task lists on (what remark-gfm gives the chat, src/components/Markdown.tsx:5).
- The event stream first goes through `pulldown_cmark::TextMergeStream` (pulldown-cmark splits one
  sentence into several `Text` events at brackets and other possible markup, so `[2]` would
  otherwise arrive as `[`, `2`, `]`), then is filtered before `pulldown_cmark::html::push_html`:
  - `Event::Html` and `Event::InlineHtml` become `Event::Text` (escaped), so model text can never
    become markup. A raw HTML block (`Start(Tag::HtmlBlock)` … `End(TagEnd::HtmlBlock)`, for which
    `push_html` writes no tag of its own) is wrapped in the module's fixed `<pre class="raw">` and
    `</pre>`, so its lines keep their breaks and read as the text the model wrote instead of
    running together.
  - A link is kept only when its address starts with `http://` or `https://` (case-insensitive);
    the writer emits its own `<a href="…" rel="noopener noreferrer">` for it. Any other link
    (`javascript:`, `file:`, `data:`, relative) is written as its text.
  - **Every value the module writes into an attribute is attribute-escaped**: a link's address, a
    source's address, the code block's class, the `#source-n` targets and `id`s, the `<img>` data
    URL and its `alt`. pulldown-cmark hands a link's address over as written (a `"` in
    `[y](https://ex.com/"onmouseover="alert(1))` arrives untouched in `dest_url`), so a hand-built
    `href="{url}"` would otherwise start a second attribute. One small local helper in
    chat_export.rs, `attr(s) -> String`, replaces `&` `<` `>` `"` `'` with `&amp;` `&lt;` `&gt;`
    `&quot;` `&#39;`, and every attribute the module writes goes through it; text between tags
    goes through the same five. (`pulldown-cmark-escape` is only a crate the `html` feature pulls
    in and is not re-exported; using it directly would be one more dependency with its own
    `cargo deny` and notices step, for ten lines.) The page's CSP would still stop an inline
    handler; the escaping is a layer of its own, and tests 7 and 16 check it.
  - An image in model text is never an `<img>`: with an http(s) address it becomes a link with its
    alt text, otherwise text. Only the app's own pictures (attachments, SVG artifacts) are `<img>`,
    and only with `data:` addresses.
  - A fenced code block becomes `<figure class="code"><figcaption>rust</figcaption><pre><code
    class="language-rust">`, the language escaped (and kept as letters, digits, `+ - . #` only in
    the class).
  - Citations: in `Event::Text` outside code and links, the citation pattern of citations.ts
    (`[n]`, and `[1, 2]` only when every number is a source) becomes
    `<a class="cite" href="#source-n">[n]</a>` for a known source; the list at the end has
    `id="source-n"`.
- Pictures: each picture attachment up to 20 MiB (`PICTURE_MAX`) is a `data:` URL; at most
  200 MiB of pictures in a saved page (`PAGE_PICTURES_MAX`) and 32 MiB in the page sent to the
  webview for printing (`PRINT_PICTURES_MAX`: it crosses IPC and becomes a `srcdoc` string, so a
  print page stays in the tens of MB). A picture past a limit is the line "Picture left out (too
  big): photo.png".
- Every piece of text that goes into the file (message text, thinking, tool lines, names, titles)
  first has each of the app's folders (`forbidden_for_tools`, as written and canonical, with `\`
  and `/`) replaced by "(the app's folder)". On Windows, where paths ignore case, the match ignores
  case too (`c:\users\…\appdata\local\<identifier>` is found as well as `C:\Users\…`); the
  rule takes an `ignore_case: bool` set from `cfg!(windows)` so test 13 can try both on any
  computer. The finished file is checked once more the same way before it is written.

**Markdown rules.** Message text is written as it is (it is already Markdown); nothing becomes
HTML, so a viewer's own rules apply. The header, labels and lists are Markdown the module writes.

**File names.**
- `file_stem(title, untitled)` follows `fileName` of src/components/artifacts/when.ts exactly
  (control characters and `<>:"/\|?*` to a space, spaces folded, trailing dots and spaces dropped,
  80 characters), then a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`,
  `LPT1`-`LPT9`, any case) gets `_` added, and an empty result is `untitled` ("Chat"). The kit's
  `_` replacement is not used: the app already names exported artifacts with spaces, and the save
  dialog's default name comes from that same TS function.
- `unique_name(folder, stem, ext)`: `stem.ext`, else `stem (2).ext`, `stem (3).ext`, …
- Single chat: the webview's save dialog proposes `fileName(chat.title, "md" | "html")`; the
  `<name> files` folder takes the chosen file's stem and is made unique the same way.
- Every name that comes from the webview or the store and becomes part of a path (`untitled`,
  `all_folder`, a chat title, an attachment's `file_name`, an artifact title) goes through
  `file_stem` first, not only the length check. `file_stem` turns `/` and `\` into spaces and drops
  trailing dots, so `..`, `../x` and `a/b` cannot leave the folder (`..` becomes empty, then
  `untitled`; test 10 has these cases; for `untitled` itself an empty result falls back to "Chat").
- Export all: the folder `<all_folder> YYYY-MM-DD` ("harnessUI chats 2026-12-10", made unique)
  inside the chosen folder; in it, one file per chat named `YYYY-MM-DD <stem>.<ext>` (the chat's
  start date), made unique, and its `<that name> files` folder when it has files.

**Paths.** The single file goes through `export_target(path, "md" | "html", forbidden)`
unchanged. `export_folder(path, forbidden)`, its new sibling in chat_export.rs, checks Export all's
folder: absolute, exists after `dunce::canonicalize`, is a folder, not inside one of `forbidden`
(the same messages as `export_target`: "Choose a folder to save the chats in.", "That folder does
not exist. Choose another one.", "That folder belongs to the app. Choose another one.").

### Plain tool names: the decision

There is no Rust table of plain names, and making one would put a second copy of `TOOL_NAMES`
in Rust, against the rule that words a person reads live in src/lib/words.ts. So **the webview
sends them**: `ExportWords.tool_names` is built by `exportWords()` in `src/lib/chatExport.ts` (new
file) from `TOOL_NAMES` and the MCP titles in `useToolTitles`, so each entry is exactly what
`toolLook(name, title).name` gives the card. Rust looks a tool up there and falls back to the raw
name. The rest of `ExportWords` (You, Assistant, Thinking, …) comes the same way from
`EXPORT_WORDS.file`, for the same reason: an exported file's words are words a person reads, and
they are not one of the two exceptions of the project rules (words before the webview exists,
words sent through the operating system). Rust checks the sizes (each label at most 200
characters, at most 4,000 tool names) and refuses anything bigger with a plain error. The words
are the app's own text from the main window; in the web page they are escaped like everything
else.

The release design's default (the raw name with the MCP title) is what a call with an empty
`tool_names` gives, so a test without the map still passes.

### Commands (C2.1)

Each in all seven places: the handler with `crate::commands::only_main_window(window.label())`,
src-tauri/commands.list, src-tauri/capabilities/main.json (`allow-export-chat`,
`allow-export-chat-html`, `allow-export-all-chats`, `allow-open-export-in-browser`),
`tauri::generate_handler!` in src-tauri/src/lib.rs, a wrapper in src/lib/ipc.ts with its types in
src/lib/types.ts and a case in src/lib/ipc.test.ts, and a case in e2e/preview/mock/ipc.ts. No
contract.json: export is neither Voice nor Connect.

| Command | Arguments | Result |
|---|---|---|
| `export_chat` | `chatId: number, format: "markdown" \| "html", options: ExportOptions, words: ExportWords, path: string` | `string`: where the file was written |
| `export_chat_html` | `chatId: number, options: ExportOptions, words: ExportWords` | `string`: the page, for printing |
| `export_all_chats` | `format: "markdown" \| "html", options: ExportOptions, words: ExportWords, folder: string` | `ExportAllReport { folder: string, saved: number, failed: { chatId: number, title: string }[] }` |
| `open_export_in_browser` | `chatId: number, options: ExportOptions, words: ExportWords` | `void` |

- Event `export-progress` `{ done: number, total: number }`, sent after each chat of Export all
  (and once with `done: 0` at the start). `src/lib/ipc.ts` gets `onExportProgress(handler)` like
  `onTurnRunning` (:154-156).
- Each handler is thin: `only_main_window`, the path check, then `export_chat_to` /
  `export_all_to` / `load_parts` + `to_html` with the store, forbidden folders and time zone taken
  from state as above. Everything the tests check is in those functions.
- `export_chat` (`export_chat_to`): `load_parts`, the builder, then the file
  (`tokio::fs::write`); for Markdown with attached files on, the files folder is made and the files
  are copied (`tokio::fs::copy` from
  `bytes_path`, the artifact texts written) before the `.md` is written, so a failure leaves no
  `.md` pointing at nothing. A missing file fails with the error `export_failed`, "A file attached
  to this chat could not be read: <name>.", next step "Turn off Include attached files and
  artifacts, then export again."
- `export_chat_html`: the page as a string, for printing. Pictures as data URLs, with
  `PRINT_PICTURES_MAX` (32 MiB) for the page.
- `export_all_chats` (`export_all_to`): `list_chats` with `include_archived: true, limit: 0` gives
  `ChatSummary` rows; for each id, `get_chat(id)` gives the `Chat` (a chat deleted meanwhile,
  `None`, is skipped and not counted) and `current_path(id)` its messages. One at a time, in the
  order of the chat list (newest first), archived chats included. A static `AtomicBool` lets
  only one run at a time ("An export of all chats is already running."). A chat that fails (an
  unreadable file, a write error) is added to `failed` and the
  next chat goes on; a failure to make the dated folder itself fails the command. The report's
  `folder` is the dated folder's path. With no chats it returns `saved: 0` (the webview says so).
- `open_export_in_browser`: used on the Mac for every PDF, and on Windows or Linux whenever
  `printHtml` answers `"unsupported"`. It writes the page to `<print folder>/chat-<id>.html`, then
  `app.opener().open_path(…)` opens it with the system's program for `.html` files. The page is the
  same one Web page writes (with the saved page's picture budget).
  - **The print folder is never inside an app folder, on any system.**
    `print_page_folder(cache, temp, forbidden)` returns `<cache>/exports` when `cache` (Tauri's
    `app_cache_dir()`) is given and is not inside or above any forbidden folder (the
    `overlaps` rule of src-tauri/src/permissions.rs), else `<temp>/harnessui-export`, where `temp`
    is `std::env::temp_dir()`. On the Mac and Linux that gives
    `~/Library/Caches/<identifier>/exports` and `~/.cache/<identifier>/exports`; on Windows, where
    `app_cache_dir()` is the local data
    folder that holds the database (see Today), it gives `%TEMP%\harnessui-export` (the user's own
    `%LOCALAPPDATA%\Temp`, outside `%LOCALAPPDATA%\<identifier>`). The rule is on the paths, not
    on the system's name, so a test covers both layouts on any computer. `overlaps` becomes
    `pub(crate)` for this. The folder is made with `create_dir_all`; on Unix its mode is then set
    to 0700, and a failure to set it (a folder someone else made, which can only happen in a shared
    `/tmp` when Linux has no cache folder) fails the command with "The page could not be saved for
    printing." rather than writing into it.
  - **Only old print pages are deleted.** Before writing, `clear_print_pages(folder)` deletes the
    files directly inside the folder whose names match `chat-<digits>.html`, and nothing else: no
    other file, no sub-folder, never the folder itself or anything above it. So at most one page is
    kept, and a wrong path can never take the database with it. A test puts `app.db` both in the
    folder and in the folder above it and checks both survive.
  - The page never names an app folder (the text rule above), and the browser's print footer shows
    the print folder's path, which is not an app folder either.

### Print to PDF (C2.2)

`src/lib/printPage.ts` (new file): `printHtml(html: string): Promise<"printed" | "unsupported">`.
- It makes an `<iframe sandbox="allow-same-origin allow-modals">` (no `allow-scripts`: nothing in
  it can run; `allow-modals` because `print()` is a modal), placed out of sight with
  `position: fixed; right: 0; bottom: 0; width: 0; height: 0; border: 0` (not `display: none`,
  which prints an empty page in Chromium), and sets its `srcdoc`.
- **Trusted Types** (a point the section misses): `srcdoc` is an HTML sink, so a plain string
  throws under the app's `require-trusted-types-for 'script'`. printPage.ts makes one named policy,
  `harnessui-export-print`, whose `createHTML` returns the page only when it starts with
  `PAGE_HEAD` exactly (the TS copy of the Rust constant, checked against chat_export.rs by a test,
  as toolNames.test.ts reads the catalog), and throws otherwise. Where the browser has no Trusted
  Types, the string is set as it is.
  - **The policy is made once and kept**: a module-level `let policy` filled on the first
    `printHtml` call. The app's CSP has no `trusted-types` directive, so a browser here would
    allow a second policy of the same name, but the test stand-in throws on one
    (src/lib/testing/trustedTypes.ts:42), and one policy for the app's life is the clean shape
    anyway. A test calls `printHtml` twice.
  - `srcdoc` is set as a property (`frame.srcdoc = trusted`), never with `setAttribute`.
  - The `default` policy of src/lib/trustedTypes.ts stays as it is. Its header comment says the app
    has a second, named policy for the print page (C2.2 changes only that comment there). The two
    ARCHITECTURE.md sentences that say "one default policy" (:1186 in 13.2 and
    :1354 in the D13 paragraph) are C2.3's, with the rest of ARCHITECTURE.md.
  - `srcdoc` joins the lint rule's sinks (eslint.config.js:8-12, "Never assign HTML strings; render
    React elements."), with one `// eslint-disable-next-line no-restricted-properties` in
    printPage.ts and a comment naming the policy. Nothing else in src/ sets it.
- **The tests' stand-in learns `srcdoc`** (src/lib/testing/trustedTypes.ts, part of C2.2), or the
  policy test proves nothing: today a plain string set on `srcdoc` passes with or without the
  policy (see Today).
  - `createPolicy(name, rules)` returns an object whose `createHTML(s)` gives a *trusted value*: a
    frozen object kept in a module `WeakSet`, whose `toString()` is the policy's result.
  - `HTMLIFrameElement.prototype.srcdoc` gets a setter like the others: a value in the
    trusted-value `WeakSet` is unwrapped to its string and set; anything else (a plain string, or
    any other object, which today's `vet` lets through because it checks only `typeof`, :53) goes
    through the `default` policy as on the other sinks (and so is refused for an export page,
    which the default policy does not allow), or throws the browser's TypeError when there is
    none, and is added to `violations`. Membership of the set is the test, not "not a string".
    `stop()` puts the real setter back.
  - `innerHTML`, `outerHTML` and `insertAdjacentHTML` accept a trusted value too (unwrapped), so
    the stand-in matches the browser for every sink it covers.
  - Its header comment lists `srcdoc` as covered. src/lib/trustedTypes.test.tsx gets two cases
    for it (below). GetModelsBlank.test.tsx (:143), which only checks that the default policy's
    `createHTML` throws, is unaffected.
- `frame-src` does not apply: a `srcdoc` frame is not fetched. The frame inherits the app's CSP,
  and the page's own CSP adds to it; both allow inline styles and `data:` pictures.
- It waits for the frame's `load`, calls `frame.contentWindow.print()`, and removes the frame on
  the frame window's `afterprint`, or after 60 seconds. It returns `"unsupported"` when `print` is
  missing or throws.
- **Where it is used.** Windows (and Linux): `printHtml`; on `"unsupported"` the dialog calls
  `openExportInBrowser` (which writes the print folder's page, as on the Mac) and shows the
  browser line. **The Mac goes to the browser at once**
  (`isMac`): WKWebView ignores `window.print()` without a native print delegate and does not throw,
  so `printHtml` can't tell that nothing happened. This is the safe default; the owner's hand check
  on the Mac decides whether a later release tries the frame there (see Risks).

### Placement of Export chat… (the decision)

B1.1 and B2.1 both change the header in this release, and C2.2 can land before, between or after
them. What C2.2 builds depends on what is merged when it starts; the trigger always sets
`exportOpen` (new state beside `promptOpen`, src/components/ChatView.tsx:276), and
`<ExportChatDialog open={exportOpen} …>` is drawn once, beside `<SystemPromptDialog>` (:1001),
whatever opens it. A More item is a `DropdownMenu.Item` "Export chat…" passed in HeaderMoreMenu's
`children` slot (B1.1's name for it, docs/dev/0.5.0/chat-design.md:292; not `items`, which is
B2.1's list of B1's own entries); it closes the menu and then sets `exportOpen` (the close-handler
pattern B1.1 uses for System prompt…, so the dialog keeps the focus).

- **(a) B1.1 not merged.** The icon button right after System prompt
  (src/components/ChatView.tsx:731-740), class `PROMPT_BUTTON`, icon `Download` from
  lucide-react, `aria-label` and `title` "Export chat…", the words shown at `@5xl` as System
  prompt's are. ChatView.test: `it("has Export chat… beside System prompt")`. The PR tells B1.1's
  builder to add the More item through `children` (case b).
- **(b) B1.1 merged, B2.1 not.** The compact header (under 56rem) gets the More item through
  `children`, after Panel beside the chat. The wide header, which B1.1 keeps as today's JSX, keeps
  the button of case (a) for now. ChatView.test: the button test of (a), plus
  `it("has Export chat… in More in the compact header")`.
- **(c) B2.1 merged.** A More item only, in both layouts (B2.1 draws `children` in both). No
  standalone button, and `PROMPT_BUTTON` is not reused (B2.1 deletes it with the System prompt
  button). ChatView.test: `it("More has Export chat… in both layouts")`, and B2.1's "no System
  prompt or Panel button" test stays as it is.
- **Who removes the button.** Whichever of C2.2, B1.1 and B2.1 lands last leaves the header in
  case (c)'s state once B2.1 is in: if C2.2 lands before B2.1, B2.1's builder deletes the Export
  chat… button with the System prompt and Panel buttons, keeps the More item (adding it to the wide
  call if it is not there), and replaces the button test with the More test. The PR that removes
  the button says so in one line. C2.2's PR names the case it built and what the later task must
  do.
- The compact header's rule (Allow all, Full access, Whole computer and the Cloud mark always
  visible) is untouched: Export chat… is none of them, and More is where an extra item belongs.
  In case (c) the wide header gains no control (one more item inside More), so B2.1's 72 px
  budget (80 px in the Linux probe) is not touched.

### Words in code, not in words.ts

Rust error messages stay in Rust as the rules allow ("A file attached to this chat could not be
read: <name>.", "An export of all chats is already running.", "Choose a folder to save the chats
in.", the size refusal "These export words are too long.", "The page could not be saved for
printing."). Everything else a person reads, in the
app and in the files, is in `EXPORT_WORDS`.

### Offline, no account, no telemetry

No export makes a network call. pulldown-cmark is a local library. The web page loads nothing
(`default-src 'none'`), runs nothing, and sends no referrer when a person clicks one of its http
links in a browser. `open_export_in_browser` opens a local file with the system's program.
ARCHITECTURE.md §13.6 gets no new row (C2.3 says so). Nothing is counted or reported. The only
new copy of chat text the app keeps itself is the one page in the print folder for printing
through the browser (always on the Mac, on Windows only when the webview cannot print), replaced
each time. SECURITY.md (C2.3) says where it is on each system:
`~/Library/Caches/<identifier>/exports` on the Mac, `%TEMP%\harnessui-export` on Windows,
`~/.cache/<identifier>/exports` on
Linux; outside the app's data folders everywhere.

### Room for step 2

Step 2 is built in this release from docs/dev/0.5.0/added/backup-undo.md. Step 1 keeps it easy:
- C2.6 puts **Back up my data…** and **Restore from a backup…** into the "Your chats and data"
  block of Settings → General (backup-undo.md:559 and :963). C2.2 makes that block a small
  component of its own, `YourChatsAndData` in src/components/SettingsDialog.tsx, with the export
  row as its first child and nothing after it that assumes it is last, so C2.6 adds its two rows
  without moving the export's.
- C2.6 adds its keys to `EXPORT_WORDS` under its own `// [0.5.0 C2.6]` comment
  (backup-undo.md:972-974). C2.2's block ends with the `file` object and has no test that counts
  its keys, so new keys don't break a step 1 test.
- One key collides: C2.6's new keys include `cancel: "Cancel"` (backup-undo.md:991), and step 1's
  block already has `cancel` and `close`. A second `cancel` in the same object literal is a
  TypeScript error (TS1117). C2.6 reuses step 1's `cancel` and `close` (same text) and adds only
  the keys step 1 lacks; the C2.6 builder is told so by this line, and C2.6's design should drop
  `cancel` from its list of new keys.
- C2.5a edits src-tauri/Cargo.toml and Cargo.lock after C2.1 (backup-undo.md:1140): C2.1 adds
  `pulldown-cmark` in one line of each and touches nothing else there.

## Words

New block in src/lib/words.ts, step 1 keys only. The backup and restore keys are C2.6's, added to
this block later in this release under their own comment (see Room for step 2).

```ts
/** [0.5.0 C2] Export a chat and export all chats (step 1). The `file` words are written into the
 *  exported files; the app sends them to chat_export.rs with each export. */
export const EXPORT_WORDS = {
  menuItem: "Export chat…",
  title: "Export this chat",
  titleAll: "Export all chats",
  format: "Format",
  markdown: "Markdown",
  markdownHint: "A text file that most apps open.",
  webPage: "Web page",
  webPageHint: "One file that opens in any browser, without the internet.",
  pdf: "PDF",
  pdfHint: "Opens the page so you can print it. Choose Save as PDF there.",
  attachments: "Include attached files and artifacts",
  reasoning: "Include the model's thinking",
  tools: "Include tool details",
  toolsHint: "One line for each tool the model used.",
  export: "Export…",
  chooseFolder: "Choose a folder…",
  cancel: "Cancel",
  close: "Close",
  saved: (path: string) => `Saved to ${path}`,
  browserOpened: "Your browser opened the chat. Print it from there to save a PDF.",
  sectionTitle: "Your chats and data",
  exportAll: "Export all chats…",
  exportAllHint: "Saves every chat as a file you can open anywhere.",
  exportingAll: (done: number, total: number) => `Saving chats: ${done} of ${total}`,
  exportedAll: (n: number, folder: string) =>
    n === 1 ? `Saved 1 chat to ${folder}.` : `Saved ${n} chats to ${folder}.`,
  exportAllFailed: (titles: string) => `These could not be saved: ${titles}.`,
  andMore: (n: number) => `and ${n} more`,
  noChats: "There are no chats to export yet.",
  file: {
    you: "You",
    assistant: "Assistant",
    thinking: "Thinking",
    tool: "Tool",
    sources: "Sources",
    artifacts: "Artifacts",
    model: "Model:",
    started: "Started",
    attached: "Attached:",
    notKept: "(no longer kept)",
    pictureTooBig: "Picture left out (too big):",
    appFolder: "(the app's folder)",
    untitled: "Chat",
    allFolder: "harnessUI chats",
  },
} as const;
```

- Cancel: SystemPromptDialog writes "Cancel" in its JSX (src/components/SystemPromptDialog.tsx:41);
  the new dialog takes it from `cancel: "Cancel"`, added to the block above `close`.
- Differences from the kit and the release design, on purpose: "Include attached files and
  artifacts" (the kit's "attachments" is not a plain word; the release design's "Include attached
  files" leaves out the artifacts the choice also covers); the kit's `browserOpened` (the release
  design's "choose Save as PDF" is not what Safari's menu says); the kit's `exportingAll`;
  three short format hints, one tools hint and `noChats` are new.
- `exportAllFailed` gets up to five titles joined with ", ", then `andMore(n)` past five ("Trip
  plans, Old notes, …, and 3 more"); the joining is `failedTitles()` in src/lib/chatExport.ts.
- `pdfHint` is one line, true on every system: on Windows the page opens in the print dialog, on
  the Mac (and where the webview cannot print) in the browser, and either way the person picks
  Save as PDF. No `isMac` choice is needed for it.
- words.test.ts gets its own `describe("[0.5.0 C2] the export words", …)` (no existing check
  scans the whole file; see Today): no "Ctrl+" in any value, every `file` label non-empty and at
  most 200 characters (Rust's limit, test 15), and the counted lines read plainly for 1, 2 and
  many: `exportingAll(1, 1)`, `exportingAll(12, 40)`, `exportedAll` for 1 ("Saved 1 chat to …"),
  2 and 40, `exportAllFailed` with one title and with two, `saved` with a path.

## Screens

Every screen at 1200x800, 1024x768 and 720x480, light and dark, with `--strict`, before (a
worktree of the release branch without C2.2) and after. New entries in e2e/preview/shoot.mjs, one
per size through `TALK_SIZES`, ids added to `NOT_STUDIO` with
`for (const screen of SCREENS) if (screen.id.startsWith("c2-")) NOT_STUDIO.add(screen.id);`:

- `c2-header-<size>`: the chat "Refactor the download queue" open, showing the case C2.2 built
  (Placement): in (a), the Export chat… button hovered (its tooltip); in (b), the same at 1200 and
  the compact header's More open with Export chat… at 1024 and 720 (under 56rem); in (c), More
  open with Export chat… at every size. In (a) and (b) the header must not gain a row at 1024 it
  did not have before (compare with the before shot); if it does, the PR says so as a known state
  until B2.1. In (c) the header's height is the before shot's.
- `c2-export-<size>`: Export this chat open over the same chat, defaults shown.
- `c2-export-pdf-<size>`: PDF chosen, as a Mac (`platform: "MacIntel"`, the init script a
  screen's `platform` gets, e2e/preview/shoot.mjs:1072-1076, as B20.3's `y20-shortcuts-mac-*`
  screens use), after Export…: the browser line in the dialog, and the PDF hint "Opens the page so
  you can print it. Choose Save as PDF there." above it, which must read true beside the browser
  line.
- `c2-data-<size>`: Settings → General scrolled to Your chats and data.
- `c2-data-running-<size>`: Export all running (`?export=slow`: the mock holds at 12 of 40).
- `c2-data-done-<size>`: Export all finished with one failed chat (the mock's default answer).

What to look at: at 720x480 the dialog fits with its buttons on screen (it is about 22rem high);
the format hints wrap under their radio, never beside it; in dark mode the radio and checkbox
marks keep the contrast of E1.3's borders; the progress and result lines wrap and do not push the
button off the block.

Mock (e2e/preview/mock/ipc.ts): `export_chat` returns the path it got; `export_chat_html` returns
`PAGE_HEAD` and a short body; `open_export_in_browser` returns null; `export_all_chats` emits
`export-progress` from 0 to 40 (every 50 ms; with `?export=slow`, stops at 12 and never resolves)
and resolves `{ folder: "/home/me/Documents/harnessUI chats 2026-12-10", saved: 39, failed:
[{ chatId: 7, title: "Trip plans" }] }`. `plugin:dialog|save` answers by its filter:
`/home/me/Documents/Refactor the download queue.md` (or `.html`) for the export filters, the WAV
path as now otherwise. `plugin:dialog|open` with `directory: true` answers `/home/me/Documents`.

## Tests

Write first, see them fail for the reason expected, then build.

**Rust, src-tauri/src/chat_export.rs (or chat_export_tests.rs)**, on `Store::open_in_memory()`
with `TimeZone::UTC`, a temp folder as the only forbidden folder and a fixed
`ExportWords::for_tests()`. They call the Tauri-free functions (`load_parts`, `to_markdown`,
`to_html`, `export_chat_to`, `export_all_to`, `export_folder`, `file_stem`, `unique_name`,
`print_page_folder`, `clear_print_pages`), never a command handler:
1. `markdown_has_title_date_model_and_messages_in_order`
2. `markdown_follows_the_shown_branch_only` (two branches; only the leaf's path appears)
3. `markdown_links_attachments_by_relative_path` (through `export_chat_to` into a temp folder: a
   name with spaces; the angle-bracket link; a clash numbered " (2)"; the files are there)
4. `thinking_and_tool_lines_appear_only_when_chosen`
5. `html_escapes_raw_html` (`<script>alert(1)</script>` and `<img src=x onerror=alert(1)>` appear
   as text; the output has no `<script` and no `onerror=` attribute; a raw HTML block of two lines,
   `<div>one</div>` then `<div>two</div>`, appears as escaped text inside one `<pre class="raw">`)
6. `html_has_the_csp_meta_and_no_external_url_in_src_or_href_attributes_except_http_links`
   (the output starts with `PAGE_HEAD`; every `src` is `data:`; every `href` is `#source-n` or
   http(s))
7. `html_keeps_only_http_and_https_links` (`javascript:`, `file:`, `data:` and relative links
   become text; a Markdown image from model text becomes a link or text, never `<img>`; a link
   `[y](https://ex.com/"onmouseover="alert(1))` and one whose address holds `">` and `'` each stay
   inside one `href`, written with `&quot;`, `&gt;` and `&#39;`, and the output has no
   `onmouseover=` and no `onfocus=` attribute and no `<a` other than the module's own)
8. `html_embeds_pictures_as_data_urls` (and a picture over the limit becomes the "too big" line;
   with `PRINT_PICTURES_MAX` the second of two 20 MiB pictures is left out)
9. `citations_link_to_the_source_list` (a known `[2]` links, also in the middle of a sentence,
   "as shown [2] here", which pulldown-cmark splits into several text events without
   `TextMergeStream`; `[9]` with no source stays text; a `[1, 9]` list stays text)
10. `file_names_drop_forbidden_characters_and_number_clashes` (the cases of when.ts's `fileName`,
    plus `CON`, an empty title, a title of 200 characters, and `..`, `../x`, `a/b` as a title and
    as `all_folder`: none leaves the folder)
11. `export_folder_refuses_the_apps_own_folders` (the pattern of
    `an_export_goes_only_where_a_document_of_its_kind_may_go`: relative, missing, a file, inside
    the forbidden folder)
12. `export_all_reports_a_failed_chat_and_saves_the_rest` (`export_all_to`, three chats, one
    with an attachment whose file was deleted: two files saved, one failed with its id and title,
    the dated folder named; the progress closure got (0, 3) then (1, 3), (2, 3), (3, 3))
13. `no_export_contains_a_secret` (a tool result with `${secret:api_key}` keeps the placeholder; a
    tool line and a message naming the app data folder's path show "(the app's folder)"; with
    `ignore_case` on, the same path in another case (all lower case) is replaced too, and with it
    off it is left, so the Windows rule is tried on any computer; a `local:<path>` model shows the
    file's name only)
14. `tool_lines_use_the_plain_names_the_window_sent` (new: a name in `tool_names` is used; a name
    not in it shows raw; `call_tool` shows the tool it called)
15. `export_words_that_are_too_long_are_refused` (new: a label of 201 characters, 4,001 tool names)
16. `a_source_that_is_not_a_web_page_shows_title_and_site_only` (new: a source with address
    `library:7#2`, title `notes.pdf`, site `Work`: both formats show `[n] notes.pdf - Work`, the
    output holds no `library:`, and the web page has no link for it; the `[n]` in the text still
    links to the list entry. Beside it, a web source with title `Bad ] title` then a newline then
    `<b>x</b>`, and address `https://ex.com/a b"><x`: the Markdown list holds exactly the one line
    `[1] [Bad \] title \<b\>x\</b\>](<https://ex.com/a%20b"%3E%3Cx>)`; the web page's entry has
    one `href` with the address attribute-escaped, no `<b>` tag and no `<x` tag)
17. `the_print_folder_is_never_inside_an_app_folder` (new: a Mac-like layout, cache outside the
    forbidden folders, gives `<cache>/exports`; a Windows-like layout, cache equal to the local data
    folder, gives `<temp>/harnessui-export`; no cache gives the temp one)
18. `clearing_print_pages_deletes_only_chat_pages` (new: in a temp folder with `chat-3.html`,
    `chat-12.html`, `app.db`, `chat-notes.html` and a sub-folder `chat-4.html/`, and `app.db` in the
    folder above: only `chat-3.html` and `chat-12.html` are gone, everything else is still there)

Plus `commands::tests::commands_list_matches_capabilities` (existing) and, in
src-tauri/src/commands.rs's tests, nothing new: the existing test covers the four permissions. The
plan's "13 export tests" becomes 18; C2.1's done-when counts these.

**Vitest.**
- `src/components/ExportChatDialog.test.tsx` (new):
  - `it("offers the three formats and the three choices with their defaults")`
  - `it("saves Markdown with the chat title as the file name")`: `save` gets `defaultPath`
    "Trip plans.md" and the Markdown filter; `exportChat` gets `format: "markdown"`, the options and
    `words.file` labels.
  - `it("prints the web page for PDF")` (not the Mac): `printHtml` gets what `exportChatHtml`
    returned.
  - `it("opens the browser when printing is not supported")`: the browser line shows.
  - `it("opens the browser at once on the Mac")` (new): `printHtml` is not called.
  - `it("offers Markdown and Web page only when exporting all chats")` (new)
  - `it("changes nothing when the save dialog is cancelled")` (new: `save` resolves `null`;
    `exportChat` is not called, no status line, Cancel and Export… still shown)
  - `it("shows an error from the export in the dialog")` (new: `exportChat` rejects with an
    `AppError`; the ErrorBanner shows its message and next step, and the dialog stays open)
- `src/components/SettingsDialog.test.tsx`:
  - `it("exports all chats into the chosen folder and says how many")`
  - `it("names a chat that could not be exported")`
  - `it("shows the progress while all chats are exported")` (new: an `export-progress` event
    shows "Saving chats: 12 of 40", the button is off)
  - `it("shows the running export or its result again when Settings is reopened")` (new: close
    Settings while `useExportAll` holds 30 of 40, reopen: "Saving chats: 30 of 40"; after the
    report, reopen: the saved line and the failed titles)
- `src/lib/printPage.test.ts` (new):
  - `it("removes the iframe after printing")`
  - `it("returns unsupported when print throws")`
  - `it("sets the page through its own Trusted Types policy")` (new: under the stand-in, which
    after C2.2 refuses a plain string on `srcdoc`, `printHtml` sets `srcdoc` and adds no
    violation; seen failing first with a plain-string `srcdoc` in printPage.ts)
  - `it("makes its policy once")` (new: two `printHtml` calls; the second does not throw)
  - `it("refuses a page that does not start with the export's head")` (new)
  - `it("uses the same page head as chat_export.rs")` (new: reads `PAGE_HEAD` from the Rust file)
- `src/lib/chatExport.test.ts` (new): `it("names built-in tools as their cards do")`, `it("names an
  MCP tool by its server's title")`, `it("joins five failed titles and counts the rest")`.
- `src/lib/trustedTypes.test.tsx` (the stand-in's own tests): `it("refuses a plain string set on
  an iframe's srcdoc")` and `it("accepts on srcdoc only what a policy's createHTML returned")`.
- `src/components/ChatView.test.tsx`, by the case built (Placement): (a)
  `it("has Export chat… beside System prompt")`; (b) that and `it("has Export chat… in More in the
  compact header")`; (c) `it("More has Export chat… in both layouts")`. Each opens the dialog.
- `src/lib/ipc.test.ts`: one case per wrapper (`exportChat`, `exportChatHtml`, `exportAllChats`,
  `openExportInBrowser`) and `onExportProgress`.
- `src/lib/words.test.ts`: `describe("[0.5.0 C2] the export words", …)` (new; see Words): no
  "Ctrl+", every `file` label non-empty and at most 200 characters, the counted lines for 1, 2 and
  many.

## Steps

| Step | What | Tier | Effort | Done when |
|---|---|---|---|---|
| C2.1 | The export module and its four commands: the 18 tests first; `pulldown-cmark` (one line each in the workspace and src-tauri Cargo.toml, `default-features = false, features = ["html"]`) with its one-line reason, `cargo deny check advisories bans licenses sources`, `python3 scripts/notices.py`; chat_export.rs (`ExportOptions`, `ExportFormat`, `ExportWords`, `ExportParts`, `SourceRef` with `site`, `ExportAllReport`, the three picture limits, `load_parts`, `to_markdown`, `to_html`, `export_chat_to`, `export_all_to`, `export_folder`, `file_stem`, `unique_name`, `print_page_folder`, `clear_print_pages`, `PAGE_HEAD`, `PAGE_STYLE`), none taking a Tauri type; `overlaps` in permissions.rs made `pub(crate)`; the four thin commands in all seven places; the `export-progress` event; ipc.ts wrappers and types, ipc.test.ts cases, preview mock cases (the step 1 mock answers above) | T2 | M | The 18 tests and `commands_list_matches_capabilities` pass; clippy clean on the Mac; `notices.py --check` passes; the review checks review focus 4 against the code |
| C2.2 | The dialog, the Export chat… trigger for the Placement case that applies, print, Export all in Settings: the vitest tests first; `EXPORT_WORDS`; src/lib/chatExport.ts (`exportWords()`, `failedTitles()`, the `useExportAll` store); src/components/ExportChatDialog.tsx (`save` and `open({ directory: true })` from `@tauri-apps/plugin-dialog`); src/lib/printPage.ts with its named policy made once; src/lib/testing/trustedTypes.ts taught `srcdoc` (header comment, the two trustedTypes.test.tsx cases); `srcdoc` in eslint.config.js's sinks; the comment in src/lib/trustedTypes.ts about the second policy; the `exportOpen` state and the button and/or More item in ChatView (case a, b or c); `YourChatsAndData` in `General()` after About, with progress (`onExportProgress`) and result lines; the words.test.ts `[0.5.0 C2]` describe; the six preview screens at three sizes, light and dark, before and after; the Mac's browser line shown in `c2-export-pdf` | T2 | M | The vitest tests pass, the printPage policy test seen failing first; every screenshot looked at, the 720x480 header and dialog checked; the PR names the Placement case built and what B1.1 or B2.1 must still do, says what printing did where it was tried (the Mac: browser fallback by design) and that Print → Save as PDF on the Windows PC is the owner's (WAITS ON OWNER before ready). If the first run goes long, split at the seam: C2.2a = words, chatExport.ts, the dialog, printPage.ts, the stand-in and lint change, the ChatView trigger and their tests, with the `c2-header`, `c2-export` and `c2-export-pdf` screens; C2.2b = `YourChatsAndData`, `useExportAll`, the SettingsDialog tests and the three `c2-data` screens (each T2, S-M, same done-when for its half) |
| C2.3 | The step 1 docs: CHANGELOG 0.5.0 Added ("Export a chat") and Known limits (the Mac prints through the browser; tool calls are one line each; tool pictures are not exported; printing tried only where it was); ARCHITECTURE.md §12 (exports, the print folder on each system: `~/Library/Caches/<identifier>/exports`, `%TEMP%\harnessui-export`, `~/.cache/<identifier>/exports`), §13.6 (no new network row: exports use no network), and the two "one default policy" sentences at :1186 (13.2) and :1354 (D13), which now name the print page's second, named policy; SECURITY.md (the page runs no script: CSP and escaping; no export holds a key or the app's folder path; the one print page and where it is on each system, never in an app folder; an HTML or SVG artifact in a `<name> files` folder is the model's live file, so opening it in a browser runs its scripts); README (one line); docs/SPEC.md (the header's Export chat… and Settings → General's block); docs/MILESTONES.md "0.5.0 Export" manual block; e2e/preview/README.md (the six screens). Backup is not described as coming "later" or "in 0.8.0": step 2 ships in this release and C2.7 writes its docs | T1 | S | `python3 -I scripts/docs_test.py` passes |

Each step is one agent run. Order: C2.1, then C2.2 (needs C2.1's commands; any of the three
Placement cases), then C2.3. C2.1 does not need B1.1 (it touches no header code); C2.2 is easiest
after B1.1 (case b or c) but works before it (case a). Every step gets a T2 review; the last one
also checks the item
against its Done when list.

## Owner decisions

- **None for step 1.** OD-32 (the backup note's wording and whether a backup holds Studio's
  pictures) belongs to step 2, built in this release by C2.5b, C2.6 and C2.7
  (docs/dev/0.5.0/added/backup-undo.md:121); nothing here builds or asks it.
- Owner-only, not a decision: **Print → Save as PDF on the Windows PC** before C2.2's PR leaves
  draft (plan.md, C2.2), and the Mac hand check below.

## Risks and open questions

**Where the kit is wrong about today's code** (trust the code):
1. `Store::current_path` is at crates/store/src/chats.rs:764 on the release branch (the kit's
   :730 is 0.4.1's line). Same function.
2. B1.1's src/components/HeaderMoreMenu.tsx and src/store/header.ts do not exist yet. The System
   prompt button is at src/components/ChatView.tsx:731-740 (the kit's :725-726 is older). The
   kit's "move it into the menu in B1.1's PR" is right only once B2.1 is in: B1.1's More exists
   only in the compact header, and B2.1, in the same release, gives the wide header a More menu and
   removes System prompt from the row (docs/dev/0.5.0/design.md:589-590, :600-601). Fix: the three
   Placement cases; the slot is B1.1's `children`, not B2.1's `items`.
3. "TOOL_NAMES-equivalent Rust table": none exists (src-tauri/src/tool_catalog.rs:20-35 has no
   plain name; `TOOL_NAMES` is only at src/lib/words.ts:2065). Fix: the webview sends the names
   with each export (Plain tool names).
4. C1 rule 7's four places for a command: START-HERE.md lists seven (with the ipc.test.ts case,
   the preview mock case, and contract.json where the area has one; none here). The seven are
   used.
5. The C2 table's 0.7.0 for step 2 and the plan's 0.8.0 are both overtaken: the whole plan ships
   as 0.5.0, and step 2's design page is docs/dev/0.5.0/added/backup-undo.md (C2.5a to C2.7; no
   separate a1-backup-design.md, backup-undo.md:13-15). The release's own design.md still says
   C2 step 2 is 0.8.0 at :911, :1206 and :1274, against docs/dev/0.5.0/added/README.md:73 ("built
   now") and backup-undo.md:5-17. This note does not edit design.md (another task's file); the
   main session should correct those three lines before C2.3 starts, and until then C2.3 follows
   this note.
6. C1 rule 4's clippy "on the Rust CI uses, 1.100": use rustup stable, as CI does.
7. The kit's print design does not account for `require-trusted-types-for 'script'`
   (src-tauri/tauri.conf.json:59): setting `srcdoc` to a string throws in WebView2. Fix: the named
   policy in printPage.ts.
8. The kit's "if `print` is missing or throws, return unsupported" cannot detect the Mac: WKWebView
   ignores `window.print()` silently. Fix: the Mac uses the browser at once.
9. The kit's file names replace bad characters with `_`; the app's existing `fileName`
   (src/components/artifacts/when.ts:15-27) uses a space. The export follows the app.
10. The kit puts "You", "Assistant", the tool line and the other file words in Rust; the project
    rules put words a person reads in src/lib/words.ts. Fix: `ExportWords`, sent by the webview.
11. The kit's cache-folder page assumes the cache is outside the app's data. On Windows Tauri's
    `app_cache_dir()` is the local data folder itself (dirs 7.0.0 src/win.rs:7; tauri 2.12.5
    src/path/desktop.rs:278-284; forbidden by src-tauri/src/permissions.rs:130-135). Fix:
    `print_page_folder` falls back to the user's temp folder when the cache overlaps an app folder,
    and `clear_print_pages` deletes only `chat-<digits>.html` files.
12. The kit lists sources as title and URL. C1, in this release, stores library passages as sources
    with an internal `library:` address (docs/dev/0.5.0/added/ask-my-folder.md:16, :606). Fix:
    `SourceRef.site`, and only http(s) addresses are shown or linked.
13. The plan file makes C2.1 depend on B1.1. C2.1 is Rust and ipc only and touches no header code,
    so that dependency only delays it; C2.2's dependency on B1.1 can stay (it makes case (a)
    unlikely, and the design covers it anyway). For the main session to decide; nothing here
    needs either.

**Risks.**
- *The header before B2.1 (cases a and b).* One more 28 px icon in the wide header can wrap its
  controls to another row at 1024. `c2-header` shows it; if it wraps, C2.2 says so in the PR, and
  B2.1, which moves Export chat… into More, removes it. Not a reason to hide the button. In case
  (c) there is no new control in the row.
- *A leftover button.* If C2.2 lands in case (a) or (b) and B2.1's builder misses the note, the
  wide header keeps a button B2.1 means to remove, and C2.2's button test contradicts B2.1's "no
  System prompt or Panel button" test only in spirit (the names differ), so CI would not catch it.
  Fix: the "Who removes the button" rule, C2.2's PR line, and the main session passing it on to
  B2.1's task. The B2.0 design (branch `claude/0.5.0-B2.0-design`) expects Export chat… only
  through `children` and does not know a standalone button may exist, so B2.1's task entry needs
  that rule added before B2.1 starts.
- *A very large chat.* A saved web page holds up to 200 MiB of pictures; the page sent to the
  webview for printing holds up to 32 MiB (`PRINT_PICTURES_MAX`), so the IPC string and `srcdoc`
  stay in the tens of MB. Pictures past it are named in the page ("Picture left out (too big)");
  the saved web page or the browser print keeps them.
- *Export all is not stoppable.* It runs to the end even if Settings closes. Its progress and last
  result live in a small zustand store, `useExportAll` in src/lib/chatExport.ts, not in
  `General()`'s state, so reopening Settings shows "Saving chats: 30 of 40" or the result.
  Accepted: 214 chats take seconds, not minutes, unless they hold many files. A Stop button is a
  later item if the owner wants one.
- *The default program for .html.* On a computer where `.html` opens in an editor,
  `open_export_in_browser` opens the editor. The browser line then reads wrong; accepted, and the
  saved page from Web page works the same.
- *The words travel with each call.* An older webview cannot talk to a newer backend here (they
  ship together), so the extra argument is safe. Rust's size checks keep a broken caller from
  making a huge file.
- *The print page.* One exported page stays in the print folder until the next browser print. It
  is the person's own chat on their own computer, in a folder only they can read; SECURITY.md
  names the folder for each system. It is never in an app data folder: on Windows the temp folder
  is used because the cache is the data folder there, and the tests check the rule on both
  layouts. The system may clear the temp or cache folder at any time; the page is only needed
  while the browser has it open, and a browser that already read it keeps showing it.
- *Sizes not tried on real hardware.* Printing in WebView2 and the browser fallback on the Mac are
  the owner's hand checks; the preview can show the dialog and the lines only.

**Open questions for the owner** (none blocks the build; the defaults above are built):
- On the Mac, should a later release try printing inside the app (a native print call through
  Tauri) instead of the browser? Default: the browser, as designed.
- Should Export all include archived chats? Default: yes, every chat.

**Check by hand** (the owner; kept from the section, step 1 only).
- Windows PC: export a long chat with pictures, code and a web search in each format; open the
  `.md` in a text editor and VS Code's preview; open the `.html` in Edge and Firefox with the
  network off; Print → Save as PDF and open the PDF. Ask the model to write
  `<script>alert(1)</script>` and `<img src=x onerror=alert(1)>` as plain text, export it as a web
  page, open it: nothing pops up. Settings → General → Export all chats… into a new folder on the
  Desktop.
- Mac: the same exports; open the `.html` in Safari; PDF: note that the browser opened and print
  from Safari to PDF (Preview opens it); Export all chats….
