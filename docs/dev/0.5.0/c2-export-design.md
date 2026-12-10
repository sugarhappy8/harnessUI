# harnessUI 0.5.0 - design: export a chat (C2 step 1)

The design block of C2 step 1: export one chat as Markdown, as a web page or as a PDF, and export
every chat at once. The release's short version is in docs/dev/0.5.0/design.md ("Part 3 - export
and small safe items", C2 step 1) and the build order in docs/dev/0.5.0/plan.md (C2.1-C2.3).
Step 2 (back up and restore) ships in 0.8.0 and gets its own design page then; nothing here
designs it.

Line numbers below were read on `claude/0.5.0` at 93ab5de on 2026-12-10 (0.4.1 plus the 0.5.0
tasks folded in by then). If a line has moved, search for the quoted code.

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
  508-517). `fileName` (src/components/artifacts/when.ts:15-27) replaces control characters and
  `<>:"/\|?*` with a space, folds spaces, drops trailing dots and spaces, cuts to 80 characters,
  and falls back to "artifact". The Rust side is `export_artifact` (src-tauri/src/artifacts.rs:
  670-705), which takes its forbidden folders from `crate::permissions::forbidden_for_tools`
  (src-tauri/src/permissions.rs:161-166: local data, data, logs, the install folder and the
  browser's key stores, from `forbidden_folders`, :130-152) and checks the chosen path with
  `export_target(path, ext, forbidden)` (src-tauri/src/artifacts.rs:630-665): absolute, the right
  extension, an existing folder, not inside one of the app's folders, not onto a folder.
  `export_target` is already shared by Studio (src-tauri/src/studio/actions.rs:127) and Voice
  (src-tauri/src/voice/clips_tests.rs:1565); its test is
  `an_export_goes_only_where_a_document_of_its_kind_may_go` (src-tauri/src/artifacts.rs:789).
  `export_artifact` does not check the window (no `only_main_window`); new commands must.
- **What a chat is in the store.** `Chat` (crates/store/src/chats.rs:63-84) has `title`,
  `model_ref`, `system_prompt`, `leaf_message_id`, `created_at`, `updated_at`, `archived`.
  `Message` (:189-218) has `role`, `content` (a JSON array of parts), `reasoning`, `status`,
  `model_ref`, `created_at`. The branch being shown is `Store::current_path(chat_id)` (:747-749;
  the kit's :730 was the 0.4.1 line), which walks `leaf_message_id` up to the root (:632-645).
  `Store::list_chats` (:684) with `include_archived: true, limit: 0` lists every chat.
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
  docs/dev/0.5.0/chat-design.md (B1.1), More appears only in the compact header (narrower than
  56rem) and takes extra items through a `children` slot, while the wide header stays today's JSX.
- **Settings → General** is `General()` (src/components/SettingsDialog.tsx:61-112): Theme, About,
  then Steps per turn, Same-call limit, Notifications, Default system prompt, Updates, Model
  catalog, each behind `ipc.isTauri()`.
- **The webview's rules that touch printing.** The app's Content-Security-Policy
  (src-tauri/tauri.conf.json:59) has `frame-src artifact://sandbox.localhost
  http://artifact.sandbox.localhost` and ends with `require-trusted-types-for 'script'`. Writing a
  plain string to an HTML sink (`innerHTML`, and `iframe.srcdoc`) throws in Chromium (WebView2) and
  recent WebKit unless a policy makes it trusted; the app's only policy is the `default` one in
  src/lib/trustedTypes.ts:16-55, which lets exactly Radix Select's fixed style through.
- **Opening a file with the system** from Rust: `app.opener().open_path(…)`
  (src-tauri/src/skills_cmd.rs:398-403, src-tauri/src/logging.rs:74-82). The webview's own
  `open_url` is scoped to http(s), mailto, tel and two macOS panes
  (`open_url_scope_is_the_two_privacy_panes`, src-tauri/src/commands.rs:187).
- **Mac detection:** `isMac` (src/lib/shortcut.ts:13, B20.3).
- **Dependencies.** `jiff` (Cargo.toml:118, local time zones), `base64` (:111) and `zip` (:120) are
  in the workspace. `pulldown-cmark` is not.
- **Registration.** `only_main_window` (src-tauri/src/commands.rs:41-49);
  `commands_list_matches_capabilities` (:141); `tauri::generate_handler!` (src-tauri/src/lib.rs:198,
  `export_artifact` at :346); `count_chats` is the newest ipc example (src/lib/ipc.ts:87,
  src/lib/ipc.test.ts:132, e2e/preview/mock/ipc.ts:1191).
- **Preview.** Size loops use `TALK_SIZES` (e2e/preview/shoot.mjs:651); ids are added to
  `NOT_STUDIO` (:46) by prefix (as at :867 for `a6-`). The mock answers `plugin:dialog|save` with a
  WAV path for every caller (e2e/preview/mock/ipc.ts:1009-1010) and `plugin:dialog|open` by its
  filters (:800).

## Design

### What the person sees

- **Export chat…** in the chat header, an icon button (a Download icon) right after System prompt,
  with the same look: the icon alone below the `@5xl` header width, icon and "Export chat…" above.
  In B1.1's compact header it is a More item, "Export chat…", after System prompt… (see
  Placement).
- It opens **Export this chat**, a small dialog:

  ```
  Export this chat ──────────────────────────── x
   Format
    (•) Markdown   A text file that most apps open.
    ( ) Web page   One file that opens in any browser, without the internet.
    ( ) PDF        Opens the print dialog. Choose Save as PDF there.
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
    print dialog has. On the Mac, the app opens the page in the default browser and the dialog
    shows "Your browser opened the chat. Print it from there to save a PDF." with Close (see
    Print).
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
  "Sources" list at the end gives each cited source as `[n] Title - https://…`.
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
    pub sources: Vec<SourceRef>,               // n, title, url
    pub files_folder: Option<String>,          // "<name> files" when files are written (Markdown)
    pub app_folders: Vec<String>,              // forbidden folders, to take out of any text
    pub tz: jiff::tz::TimeZone,                // the system's; UTC in tests
}
pub struct PartFile { pub name: String, pub mime: String, pub src: PathBuf,
    pub link: String /* unique name inside files_folder */, pub data_url: Option<String> }
pub struct ArtifactFile { pub title: String, pub kind: ArtifactKind, pub content: String,
    pub link: String }
pub struct SourceRef { pub n: u32, pub title: String, pub url: String }

pub async fn load_parts(state: &AppState, app: &AppHandle, chat: &store::Chat,
    format: ExportFormat, opts: &ExportOptions, files_folder: Option<String>) -> AppResult<ExportParts>;
pub fn to_markdown(chat: &store::Chat, path: &[store::Message], parts: &ExportParts,
    opts: &ExportOptions, words: &ExportWords) -> String;
pub fn to_html(chat: &store::Chat, path: &[store::Message], parts: &ExportParts,
    opts: &ExportOptions, words: &ExportWords) -> String;
pub(crate) fn export_folder(path: &str, forbidden: &[PathBuf]) -> Result<PathBuf, String>;
pub(crate) fn file_stem(title: &str, untitled: &str) -> String;
pub(crate) fn unique_name(folder: &Path, stem: &str, ext: &str) -> PathBuf;
pub const PAGE_HEAD: &str;   // the page's fixed first lines, CSP included (see Print)
```

The kit's signatures gain `words` (the decision below) and `ExportParts` gains the time zone, the
files folder name and the app folders; the builders stay pure functions of rows.

**What goes in, in order.**
- The messages of `state.store.current_path(chat_id)`: user and assistant messages, in order.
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
- Sources: the sources cited by the exported text, by number, at the end. A `[n]` with no stored
  source stays text.

**The header line.** `# <title>`, then "<started> <date> · <model> <name>". The date is
`chat.created_at` in the system's time zone as `YYYY-MM-DD` (jiff). The model name follows
`replyModelName`'s rule without the list: for `local:<path>` the file's name (the last part of the
path), for `remote:<n>:<id>` the id, and for anything else nothing (the "· Model" part is left
out). The chat's `model_ref`, else the newest assistant message's. Never the raw reference, never a
path.

**Web page rules** (the release's review focus 4).
- `PAGE_HEAD` is fixed: `<!DOCTYPE html>`, `<html lang="en">`, `<meta charset="utf-8">`, then
  `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:;
  style-src 'unsafe-inline'">`, `<meta name="referrer" content="no-referrer">`, a `<title>` (the
  chat title, escaped) and one fixed `<style>` block: a 45rem column, system fonts, light and dark
  through `prefers-color-scheme`, code blocks in a frame, `@media print` with no page background.
- Markdown to HTML with `pulldown-cmark` (new dependency, MIT; "turns the chat's Markdown into the
  exported web page; widely used"), `default-features = false, features = ["html"]`, with tables,
  strikethrough and task lists on (what remark-gfm gives the chat, src/components/Markdown.tsx:5).
- The event stream is filtered before `pulldown_cmark::html::push_html`:
  - `Event::Html` and `Event::InlineHtml` become `Event::Text` (escaped), so model text can never
    become markup.
  - A link is kept only when its address starts with `http://` or `https://` (case-insensitive);
    the writer emits its own `<a href="…" rel="noopener noreferrer">` for it. Any other link
    (`javascript:`, `file:`, `data:`, relative) is written as its text.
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
- Pictures: each picture attachment up to 20 MiB is a `data:` URL; at most 200 MiB of pictures per
  page. A picture past either limit is the line "Picture left out (too big): photo.png".
- Every piece of text that goes into the file (message text, thinking, tool lines, names, titles)
  first has each of the app's folders (`forbidden_for_tools`, as written and canonical, with `\`
  and `/`) replaced by "(the app's folder)". The finished file is checked once more the same way
  before it is written.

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
- `export_chat`: `load_parts`, the builder, then the file (`tokio::fs::write`); for Markdown with
  attached files on, the files folder is made and the files are copied (`tokio::fs::copy` from
  `bytes_path`, the artifact texts written) before the `.md` is written, so a failure leaves no
  `.md` pointing at nothing. A missing file fails with the error `export_failed`, "A file attached
  to this chat could not be read: <name>.", next step "Turn off Include attached files and
  artifacts, then export again."
- `export_chat_html`: the page as a string, for printing. Pictures as data URLs (same limits).
- `export_all_chats`: one at a time, in the order of the chat list (newest first), archived chats
  included. A static `AtomicBool` lets only one run at a time ("An export of all chats is already
  running."). A chat that fails (an unreadable file, a write error) is added to `failed` and the
  next chat goes on; a failure to make the dated folder itself fails the command. The report's
  `folder` is the dated folder's path. With no chats it returns `saved: 0` (the webview says so).
- `open_export_in_browser`: writes the page to `<app cache>/exports/chat-<id>.html` (the folder is
  emptied first, so one page is kept at most), then `app.opener().open_path(…)` opens it with the
  system's program for `.html` files. The cache folder is `app.path().app_cache_dir()`: on the Mac
  `~/Library/Caches/<identifier>`, outside the folders `forbidden_folders` lists, so it never holds
  a path the page must not name. The page is the same one Web page writes.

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
  as toolNames.test.ts reads the catalog), and throws otherwise. The `default` policy of
  src/lib/trustedTypes.ts stays as it is; that file's header comment and ARCHITECTURE.md §14 then
  say the app has two policies. Where the browser has no Trusted Types, the string is set as it is.
- `frame-src` does not apply: a `srcdoc` frame is not fetched. The frame inherits the app's CSP,
  and the page's own CSP adds to it; both allow inline styles and `data:` pictures.
- It waits for the frame's `load`, calls `frame.contentWindow.print()`, and removes the frame on
  the frame window's `afterprint`, or after 60 seconds. It returns `"unsupported"` when `print` is
  missing or throws.
- **Where it is used.** Windows (and Linux): `printHtml`; on `"unsupported"` the dialog calls
  `openExportInBrowser` and shows the browser line. **The Mac goes to the browser at once**
  (`isMac`): WKWebView ignores `window.print()` without a native print delegate and does not throw,
  so `printHtml` can't tell that nothing happened. This is the safe default; the owner's hand check
  on the Mac decides whether a later release tries the frame there (see Risks).

### Placement of Export chat… (the decision)

- **Before B1.1 merges** (and in B1.1's wide header after it, which keeps today's JSX): the icon
  button right after System prompt (src/components/ChatView.tsx:731-740), class `PROMPT_BUTTON`,
  icon `Download` from lucide-react, `aria-label` and `title` "Export chat…", the words shown at
  `@5xl` as System prompt's are. It sets `exportOpen` (new state beside `promptOpen`, :276), and
  `<ExportChatDialog open={exportOpen} …>` is drawn beside `<SystemPromptDialog>` (:1001).
- **With B1.1's compact header:** a `DropdownMenu.Item` "Export chat…" passed in HeaderMoreMenu's
  `children`, which closes the menu and then sets `exportOpen` (the close-handler pattern B1.1 uses
  for System prompt…, so the dialog keeps the focus). Both triggers open the one dialog.
- **Who joins them:** whichever of C2.2 and B1.1 merges second adds the More item. If C2.2 runs
  first, its PR says so and the B1.1 task is told; if B1.1 is in, C2.2 adds both. The kit's "move
  it into the menu" is not done: the wide header has no More menu in B1.1's design, so the button
  stays there.
- The compact header's rule (Allow all, Full access, Whole computer and the Cloud mark always
  visible) is untouched: Export chat… is neither, and in the compact header it is inside More.

### Words in code, not in words.ts

Rust error messages stay in Rust as the rules allow ("A file attached to this chat could not be
read: <name>.", "An export of all chats is already running.", "Choose a folder to save the chats
in.", the size refusal "These export words are too long."). Everything else a person reads, in the
app and in the files, is in `EXPORT_WORDS`.

### Offline, no account, no telemetry

No export makes a network call. pulldown-cmark is a local library. The web page loads nothing
(`default-src 'none'`), runs nothing, and sends no referrer when a person clicks one of its http
links in a browser. `open_export_in_browser` opens a local file with the system's program.
ARCHITECTURE.md §13.6 gets no new row (C2.3 says so). Nothing is counted or reported. The only
new copy of chat text the app keeps itself is the one page in the cache folder for the Mac's
browser print, replaced each time (SECURITY.md says where it is).

## Words

New block in src/lib/words.ts, step 1 keys only (no backup or restore keys; those are step 2,
0.8.0):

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
  pdfHint: "Opens the print dialog. Choose Save as PDF there.",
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
- words.test.ts checks the block like the others (plain words, no "Ctrl+").

## Screens

Every screen at 1200x800, 1024x768 and 720x480, light and dark, with `--strict`, before (a
worktree of the release branch without C2.2) and after. New entries in e2e/preview/shoot.mjs, one
per size through `TALK_SIZES`, ids added to `NOT_STUDIO` with
`for (const screen of SCREENS) if (screen.id.startsWith("c2-")) NOT_STUDIO.add(screen.id);`:

- `c2-header-<size>`: the chat "Refactor the download queue" open, the Export chat… button
  hovered (its tooltip). At 720 and 1024 the header must not gain a row it did not have before
  (compare with the before shot); if it does before B1.1, that is written in the PR as a known
  state until B1.1's compact header.
- `c2-export-<size>`: Export this chat open over the same chat, defaults shown.
- `c2-export-pdf-<size>`: PDF chosen, as a Mac (`platform: "MacIntel"`, the init script B20.3's
  `y20-shortcuts-mac-*` screens use, e2e/preview/shoot.mjs:778-781), after Export…: the browser
  line in the dialog.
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

**Rust, src-tauri/src/chat_export.rs (or chat_export_tests.rs)**, on an in-memory store with a
fixed UTC time zone and a fixed `ExportWords::for_tests()`:
1. `markdown_has_title_date_model_and_messages_in_order`
2. `markdown_follows_the_shown_branch_only` (two branches; only the leaf's path appears)
3. `markdown_links_attachments_by_relative_path` (a name with spaces; the angle-bracket link; a
   clash numbered " (2)")
4. `thinking_and_tool_lines_appear_only_when_chosen`
5. `html_escapes_raw_html` (`<script>alert(1)</script>` and `<img src=x onerror=alert(1)>` appear
   as text; the output has no `<script` and no `onerror=` attribute)
6. `html_has_the_csp_meta_and_no_external_url_in_src_or_href_attributes_except_http_links`
   (the output starts with `PAGE_HEAD`; every `src` is `data:`; every `href` is `#source-n` or
   http(s))
7. `html_keeps_only_http_and_https_links` (`javascript:`, `file:`, `data:` and relative links
   become text; a Markdown image from model text becomes a link or text, never `<img>`)
8. `html_embeds_pictures_as_data_urls` (and a picture over the limit becomes the "too big" line)
9. `citations_link_to_the_source_list` (a known `[2]` links; `[9]` with no source stays text; a
   `[1, 9]` list stays text)
10. `file_names_drop_forbidden_characters_and_number_clashes` (the cases of when.ts's `fileName`,
    plus `CON`, an empty title, a title of 200 characters)
11. `export_folder_refuses_the_apps_own_folders` (the pattern of
    `an_export_goes_only_where_a_document_of_its_kind_may_go`: relative, missing, a file, inside
    the forbidden folder)
12. `export_all_reports_a_failed_chat_and_saves_the_rest` (three chats, one with an attachment
    whose file was deleted: two files saved, one failed with its id and title, the dated folder
    named)
13. `no_export_contains_a_secret` (a tool result with `${secret:api_key}` keeps the placeholder; a
    tool line and a message naming the app data folder's path show "(the app's folder)"; a
    `local:<path>` model shows the file's name only)
14. `tool_lines_use_the_plain_names_the_window_sent` (new: a name in `tool_names` is used; a name
    not in it shows raw; `call_tool` shows the tool it called)
15. `export_words_that_are_too_long_are_refused` (new: a label of 201 characters, 4,001 tool names)

Plus `commands::tests::commands_list_matches_capabilities` (existing) and, in
src-tauri/src/commands.rs's tests, nothing new: the existing test covers the four permissions. The
plan's "13 export tests" becomes 15; C2.1's done-when counts these.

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
- `src/components/SettingsDialog.test.tsx`:
  - `it("exports all chats into the chosen folder and says how many")`
  - `it("names a chat that could not be exported")`
  - `it("shows the progress while all chats are exported")` (new: an `export-progress` event
    shows "Saving chats: 12 of 40", the button is off)
- `src/lib/printPage.test.ts` (new):
  - `it("removes the iframe after printing")`
  - `it("returns unsupported when print throws")`
  - `it("sets the page through its own Trusted Types policy")` (new: with the test stand-in of
    trustedTypes.test.tsx that refuses plain strings, `printHtml` still sets `srcdoc`)
  - `it("refuses a page that does not start with the export's head")` (new)
  - `it("uses the same page head as chat_export.rs")` (new: reads `PAGE_HEAD` from the Rust file)
- `src/lib/chatExport.test.ts` (new): `it("names built-in tools as their cards do")`, `it("names an
  MCP tool by its server's title")`, `it("joins five failed titles and counts the rest")`.
- `src/components/ChatView.test.tsx`: `it("has Export chat… beside System prompt")` (the button
  opens the dialog).
- `src/lib/ipc.test.ts`: one case per wrapper (`exportChat`, `exportChatHtml`, `exportAllChats`,
  `openExportInBrowser`) and `onExportProgress`.
- words.test.ts: the existing checks cover `EXPORT_WORDS`.

## Steps

| Step | What | Tier | Effort | Done when |
|---|---|---|---|---|
| C2.1 | The export module and its four commands: the 15 tests first; `pulldown-cmark` (workspace and src-tauri Cargo.toml, `default-features = false, features = ["html"]`) with its one-line reason, `cargo deny check advisories bans licenses sources`, `python3 scripts/notices.py`; chat_export.rs (`ExportOptions`, `ExportFormat`, `ExportWords`, `ExportParts`, `load_parts`, `to_markdown`, `to_html`, `export_folder`, `file_stem`, `unique_name`, `PAGE_HEAD`); the four commands in all seven places; the `export-progress` event; ipc.ts wrappers and types, ipc.test.ts cases, preview mock cases (the step 1 mock answers above) | T2 | M | The 15 tests and `commands_list_matches_capabilities` pass; clippy clean on the Mac; `notices.py --check` passes; the review checks review focus 4 against the code |
| C2.2 | The dialog, the header button (and the More item if B1.1 is in), print, Export all in Settings: the vitest tests first; `EXPORT_WORDS`; src/lib/chatExport.ts (`exportWords()`, `failedTitles()`, the `useExportAll` store); src/components/ExportChatDialog.tsx (`save` and `open({ directory: true })` from `@tauri-apps/plugin-dialog`); src/lib/printPage.ts with its named policy; the `exportOpen` state and button in ChatView; "Your chats and data" in `General()` after About, with progress (`onExportProgress`) and result lines; the six preview screens at three sizes, light and dark, before and after; the Mac's browser line shown in `c2-export-pdf`; trustedTypes.ts's comment and ARCHITECTURE.md §14's line about the second policy | T2 | M | The vitest tests pass; every screenshot looked at, the 720x480 header and dialog checked; the PR says what printing did where it was tried (the Mac: browser fallback by design) and that Print → Save as PDF on the Windows PC is the owner's (WAITS ON OWNER before ready) |
| C2.3 | The step 1 docs: CHANGELOG 0.5.0 Added ("Export a chat") and Known limits (the Mac prints through the browser; tool calls are one line each; tool pictures are not exported; printing tried only where it was); ARCHITECTURE.md §12 (exports, the cache page) and §13.6 (no new network row: exports use no network); SECURITY.md (the page runs no script: CSP and escaping; no export holds a key or the app's folder path; the one page in the cache folder); README (one line); docs/SPEC.md (the header's Export chat… and Settings → General's block); docs/MILESTONES.md "0.5.0 Export" manual block; e2e/preview/README.md (the six screens) | T1 | S | `python3 -I scripts/docs_test.py` passes |

Each step is one agent run. Order: C2.1, then C2.2 (needs C2.1's commands; can start before B1.1
merges, see Placement), then C2.3. Every step gets a T2 review; the last one also checks the item
against its Done when list.

## Owner decisions

- **None for step 1.** OD-32 (the backup note's wording and whether a backup holds Studio's
  pictures) is step 2's, in 0.8.0; nothing here builds or asks it.
- Owner-only, not a decision: **Print → Save as PDF on the Windows PC** before C2.2's PR leaves
  draft (plan.md, C2.2), and the Mac hand check below.

## Risks and open questions

**Where the kit is wrong about today's code** (trust the code):
1. `current_path` is at crates/store/src/chats.rs:747 on the release branch (the kit's :730 is
   0.4.1's line). Same function.
2. B1.1's src/components/HeaderMoreMenu.tsx and src/store/header.ts do not exist yet. The System
   prompt button is at src/components/ChatView.tsx:731-740 (the kit's :725-726 is older). And in
   B1.1's design More exists only in the compact header, so "move it into the menu in B1.1's PR"
   would take Export chat… off the wide header: the button stays in the wide header and More gets
   an item too (Placement).
3. "TOOL_NAMES-equivalent Rust table": none exists (src-tauri/src/tool_catalog.rs:20-35 has no
   plain name; `TOOL_NAMES` is only at src/lib/words.ts:2065). Fix: the webview sends the names
   with each export (Plain tool names).
4. C1 rule 7's four places for a command: START-HERE.md lists seven (with the ipc.test.ts case,
   the preview mock case, and contract.json where the area has one; none here). The seven are
   used.
5. The C2 table puts step 2 in 0.7.0; 00-OVERVIEW.md and the plan put it in 0.8.0, so C2.4's page
   is docs/dev/0.8.0/a1-backup-design.md, not docs/dev/0.7.0/.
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

**Risks.**
- *The header at 720 and 1024 before B1.1.* One more 28 px icon can wrap the header's controls to
  another row. `c2-header` shows it; if it wraps, C2.2 says so in the PR and B1.1's compact header
  (which puts Export chat… in More) removes it. Not a reason to hide the button.
- *A very large chat.* A web page with many pictures is capped at 200 MiB of pictures, but
  `export_chat_html` still sends that page over IPC to the webview for printing. Accepted for
  0.5.0; if the owner's hand check finds it slow, the print page can leave pictures out over a
  smaller limit.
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
- *The cache page.* One exported page stays in `<app cache>/exports/` until the next print. It is
  the person's own chat on their own computer; SECURITY.md names the folder. It is not in the app
  data folder that a reinstall keeps.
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
