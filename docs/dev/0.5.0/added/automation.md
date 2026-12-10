# Added to 0.5.0: compare answers, scheduled tasks, quick ask, editing part of an artifact, how the model answers, the thinking level, MCP sign-in

These are the design notes and the task plan for seven kit items that now ship in 0.5.0 with the
rest of the kit. A T4 helper (critical-builder) wrote them in DESIGN ONLY mode from the code at
`claude/0.5.0`, commit `eeb8d6e`. This is the second version: it answers a review of the first. No
product code was written and nothing was built or run.

| Kit item | What the person gets | The kit's own release (for tracing only) | Section |
|---|---|---|---|
| C10 (C10.1-C10.4) | The same message answered by 2 or 3 models, side by side | C10.1-C10.3: 1.0; C10.4: Later | [2](#2-c10-compare-answers-side-by-side) |
| C14 | A chat question that repeats every day, weekday or week while the app is open | Later (C14.7 not built) | [3](#3-c14-scheduled-tasks) |
| C15 | A small box over any app, opened by a shortcut, that answers with the loaded model | Later (C15.6 not built) | [4](#4-c15-a-quick-ask-window-over-any-app) |
| C16 | Select part of an artifact and ask for a change to just that part | 0.6.0 | [5](#5-c16-edit-just-the-part-you-select-in-an-artifact) |
| C17 | "How it answers": precise to creative, and "avoid repeating", per model | 0.6.0 | [6](#6-c17-how-the-model-answers-in-plain-words) |
| C18 | The thinking level in the chat header, and "Thought for 12 seconds" | 0.6.0 | [7](#7-c18-the-thinking-level-in-the-chat-and-how-long-it-thought) |
| C19 (full) | Sign in to a hosted MCP server from Settings | Later; only after the owner's yes on OD-12 | [8](#8-c19-sign-in-to-hosted-mcp-servers-the-full-version) |

The tasks are in `.cache/added/automation.json`: 37 entries, orders 1000 to 1036.
- 30 are built now.
- 2 are listed but not built, by the safe defaults of OD-25 (C14.7, the tray icon) and OD-30
  (C15.6, reading the selected text).
- 5 wait for the owner's yes on OD-12 (C19.2-C19.5, the full sign-in). Ask before starting.

No item is over 24 hours. The longest is C19 at 23.4 hours, then C14 at 21.6 and C15 at 18.0.
Many of these tasks share files, so the whole area takes longer from first task to last than any
one item; section 11 gives that time.

---

## 0. How to read this

**Kit design sub-tasks.**
- C14.1 (the scheduled tasks design) is written here, in section 3: the tables, the policy step
  with its truth table, the run and the clock rules. No helper writes it again.
- C15.1 and C19.2 stay as design tasks. They are on the kit's T4 design-only list, and each needs
  reading that a plan cannot settle:
  - C15.1: how Tauri 2.12.5 treats a window that is declared in `tauri.conf.json` with
    `"create": false` but built only on first use, with its own capability file; the one window
    builder every window goes through (4.2); whether Tauri's mock runtime, given the app's real
    generated context, enforces the capability files (if it does, C15.5's sweep uses it); focus
    when a shortcut shows a window over another app, on Windows and on macOS; hiding the box when
    it loses focus; the macOS input-source shortcuts that collide with Option+Space.
  - C19.2: rmcp 3.9.0's `auth` module in depth, matched to the keychain, to `crates/net` (E6.1)
    and to the address rules rmcp applies only when it makes its own web client. It is also behind
    OD-12.
- The kit's C15.5 and C19.5 (the security reviews of the finished feature) stay as tasks, and they
  run on this Mac. Each reads the finished code against the threat list, checks the capability
  files or the sign-in flow by hand, and adds what is missing as tests: a sweep of the commands a
  window may call, the canary and log checks, the listener and keychain checks. Neither starts the
  app. The checks that need a real window or a real service (devtools in a debug build, a real
  sign-in) are the owner's steps on the PC and the Mac, listed with each item.

**Rules for every task** (from [plan.md](../plan.md), "Global constraints"):
- **Tests first.** Write them, see them fail for the expected reason, then write the code. Never
  skip, delete or loosen a test. Tests that check words which change on purpose (the "Compare" tab,
  the Thinking toggle) are moved to the new words, keeping every check they made.
- **Words** go in `src/lib/words.ts`, in a block commented `[0.5.0 <id>]`. The kit's "Words" table
  for each item is the source of the exact words. This page names only the words the kit lacks.
  No new word says "Ctrl+".
- **A new Tauri command** goes in every place:
  - the handler, whose first line is the window check (`crate::commands::only_main_window`, or the
    two-window check that C15.2a adds);
  - `src-tauri/commands.list`;
  - the capability file of each window that may call it (`allow-<name-with-dashes>`);
  - `generate_handler!` in `src-tauri/src/lib.rs`;
  - `src/lib/ipc.ts` and `src/lib/types.ts`;
  - a case in `src/lib/ipc.test.ts` and in `e2e/preview/mock/ipc.ts`.

  None of these items is in the voice or connect area, so no `contract.json` changes.
- **Schema steps** (C18.2, C14.2): never a number in code, comments or docs.
  - Append the step at the end of `MIGRATIONS` (`crates/store/src/schema.rs:656`) as the next free
    step at build time. Never edit a shipped step.
  - A1.1 (the copy before an upgrade) is merged first.
  - Tests find the step by position, use `MIGRATIONS.len()` and upgrade a database that already
    holds chats and messages. Tests still pinned to version 5 (`schema.rs:1327`, `:1331`, `:1490`,
    `:1639`) move to `MIGRATIONS.len()` in whichever schema step of the release lands first.
  - A1.1 is merged (`eeb8d6e`). Its test helper `MIGRATIONS.first(n)` (`schema.rs:708-713`) builds
    the database an older app left: the upgrade tests start from
    `MIGRATIONS.first(MIGRATIONS.len() - 1)` with chats and messages in it.
  - Try the step on a COPY of the owner's data folder, never the real one.
- **Screenshots** for visible changes: before and after, at 1200x800, 1024x768 and 720x480, light and
  dark, with `--strict`. Look at every one. Never commit them. The quick-ask box has one fixed size
  (560x380) and is shot at that size, light and dark.
- **The dev app** shares the installed app's data folder. On the Mac, never run it against
  `~/Library/Application Support/io.github.sugarhappy8.harnessui`, and never use `~/harnessUI` as a
  test path. The helpers on this Mac do not start the app; real-window checks are the owner's.
- **Estimates.** The anchors are:

  | Tier and size | Hours |
  |---|---|
  | T1 S | 1 |
  | T2 S | 1.5 |
  | T2 M | 2.5 |
  | T3 M | 3 |
  | T3 L | 5 |
  | T4 S | 3 |
  | T4 M | 4.5 |
  | T4 L | 7 |
  | a design task | 2.5 |

  Each covers the build, a fresh review, one fix round and folding in.
  - An item's time is its longest chain of tasks inside the item, times 1.2. Dependencies on tasks
    outside the item do not count.
  - A task that is not built under a safe default (C14.7, C15.6) is left out of its item's time. Its
    own estimate is still given.
  - A T2 piece larger than M is split, since the anchors stop at T2 M. This version splits C10.3
    into three tasks, C14.3 into two, C15.2 into three and C18.1 into two for that reason.
- **This page replaces**, for these items:
  - the line "No schema step in 0.5.0" in `plan.md`;
  - the "C19's full sign-in (later, OD-12)" entry in
    [design.md, Not in 0.5.0](../design.md#not-in-050).

  The full sign-in is still started only after the owner's yes.

**Chained files.** These items touch some of the same files. Tasks that change the same file
(other than the shared list files) run one after another, in this order. Each later task names an
earlier one in `depends_on`, directly or through the tasks between them.
- `src-tauri/src/turns.rs`: C17.1a, C18.1a, C18.3, C10.2, C14.3a, C14.3b, C14.4b.
- `src-tauri/src/chat.rs`: C18.1a, C18.3, C10.2, C10.4, C14.4b, C15.2c.
- `crates/agent/src/turn/runner.rs` and `crates/agent/tests/turn_loop.rs`: C18.1c, then C14.3a.
- `crates/store/src/schema.rs`: C18.2, then C14.2.
- `crates/store/src/chats.rs`: C18.2, C10.2, C14.4b.
- `src-tauri/src/dto.rs`: C18.1a, C18.3, C14.4b, C19.3b.
- `src-tauri/src/approvals.rs`: C14.3a, then C14.3b.
- `src-tauri/src/schedule.rs` (new): C14.4a, then C14.4b.
- `src-tauri/src/mcp_cmd.rs`: C18.1a, then C19.3b.
- `src-tauri/src/lib.rs`, outside its list lines (the setup and the window code): C14.4a, C15.2a,
  C15.2b.
- `src-tauri/src/commands.rs` and `src-tauri/capabilities/quickask.json`: C15.2a, C15.2c, and C15.5
  if its review changes them. C15.2b and C15.2c never edit the same Rust file: the shortcut code
  goes in `hotkey.rs` and the commands in a new `quickask_cmd.rs`, so the two can run side by side.
- `src/components/MessageItem.tsx` (and its test): C18.3, C18.4, C10.3c.
- `src/components/ChatView.tsx`: C18.1b, then C10.3c.
- `src/components/HeaderMoreMenu.tsx` (B1.1's More menu): C18.1b, then C14.5.
- `src/components/CompareAnswers.tsx` (and its test): C10.3b, C10.3c, C10.4.
- `src-tauri/src/models_cmd.rs`: C17.1a, then C14.4b.
- `src-tauri/src/windows.rs` and `src-tauri/src/quickask_cmd.rs`: C15.2a or C15.2c, then C15.5 if its
  review changes them. `src/quickask/main.tsx`: C15.2a (the stub), then C15.3.
- `crates/mcp-host/src/oauth.rs`: C19.3a, C19.3b, C19.5.
- `e2e/scripted_agent.py`: C18.1b, C10.1, C14.5, C15.4.
- `src/components/Sidebar.tsx`, `src/components/settings/sections.ts` (B15.1's page list), both
  with their tests, `src/components/SettingsDialog.tsx`, `src/store/app.ts` and
  `e2e/m8_offline.py`: C14.5, then C15.4.
- `SECURITY.md`: C10.1, C10.3c, C14.3b, C15.2c, C15.5, C19.3b, C19.5.
- `e2e/preview/mock/data.ts`, `e2e/preview/mock/chats.ts` and `e2e/preview/README.md` (preview data,
  flags and pages): C17.1b, C18.4, C16.1, C10.3c, C14.6, C15.3, C15.4, C19.4.

The shared list files need no chain: `words.ts`, `ipc.ts`, `types.ts`, `ipc.test.ts`,
`e2e/preview/mock/ipc.ts`, `commands.list`, `capabilities/main.json`, the list lines of
`src-tauri/src/lib.rs` (`generate_handler!` and `mod` lines), `shoot.mjs`, `CHANGELOG.md`,
`README.md`, `ARCHITECTURE.md` and `scripts/docs_test.py`.

Files that other areas' tasks also change are in section 11, with the rule for who rebases.

---

## 1. Today's code these items stand on

All at `eeb8d6e`. Of the cited files, only `crates/store/src/schema.rs` and `src-tauri/src/lib.rs`
changed between `78668cb` and `eeb8d6e` (A1.1 and E1.3 merged); their lines here are at `eeb8d6e`.

| Fact | Where |
|---|---|
| One reply at a time. The slot refuses with "A reply is already being generated." It sends the `turn-running` event. | `src-tauri/src/chat.rs:134`, `:141-194` |
| `send_message` has no window check | `chat.rs:653-770` |
| A local model reference must be the loaded model. A remote one needs a stored provider. | `chat.rs:822-891` (`target_for`) |
| `set_chat_model` does not check the reference | `chat.rs:558-574` |
| `switch_branch` | `chat.rs:597` |
| The chat, message and chat-list DTOs are filled in `chat.rs`. The chat's Thinking flag comes from its tool choices. | `chat.rs:262-280` (`chat_dto`), `:282-292` (`message_dto`), `:398` (the chat list); `src-tauri/src/dto.rs:25-30`, `:34-57`, `:61` |
| Storing any message makes it the chat's leaf | `crates/store/src/chats.rs:701-704`, `:548-551` |
| The chat list returns id, title, time and a search snippet only, from two queries | `chats.rs:100-112`, `:315-370` (`:327` and the search query) |
| The chat's tool choices (`ChatTools`) refuse no unknown keys, so an older version ignores a new key when it reads one | `src-tauri/src/turns.rs:199-218` |
| The turn request is built in three places | `turns.rs:1658-1667`; `src-tauri/src/carry_over.rs:183`, `src-tauri/src/context_cmd.rs:191`, `chat.rs:912` |
| Assembling a turn picks tools and remembers what it showed. It adds the tool guide, the thinking limit and the tested profile. | `turns.rs:1735-1898`; `tool_select.rs:1207`; `turns.rs:1820`, `:1824-1828`, `:1829` |
| No tools are sent when the model can't use them. The tools preamble is only sent with tools. | `crates/agent/src/turn/runner.rs:280-299`; `crates/agent/src/prompt.rs:505` |
| Approval cards open and close by app events to the main window, not through the turn's channel | `turns.rs:425`, `:488`, `:563` |
| Rust can make a turn channel with no webview behind it | Tauri 2.12.5 `src/ipc/channel.rs:378` (`Channel::new`) |
| The webview reads a chat again when a reply it did not start ends | `src/store/app.ts:761-771` |
| The policy's `Action`, `TurnContext` (derives `Default` and `Copy`), `CardKind`, `AskReason` (camelCase names) and `Decision` | `crates/policy/src/engine.rs:153-188`, `:190-206`, `:210`, `:220-229`, `:231-246` |
| `evaluate` and the order of its steps | `engine.rs:284-381` |
| `TurnContext { … }` is written out 62 times in 19 files (`grep -rn "TurnContext {"`, less the struct itself). Product code builds it in `AppPolicy::decide` and in the evals sandbox, which also matches every `Decision`. | `turns.rs:692-701`; `src-tauri/src/evals/sandbox.rs:138-145`, `:147-163` |
| A policy decision becomes a `CallDecision` in the runner. The app turns it into an audit value and a "decided by". Anything not listed there counts as decided by the user. | `crates/agent/src/turn/mod.rs:270-299`; `runner.rs:1906-1932`; `turns.rs:1182-1216` (`decision_name`), `:1262-1270` (`decided_by`, `_ => "user"`) |
| The approval modes live in memory; only the default is saved, and it may be Full access. `ask_first` puts one chat in Ask first. In Full access a held browser navigation is let through. | `src-tauri/src/approvals.rs:51` (`FULL_ACCESS_NOTE`), `:66-79`, `:208-211`, `:229-237` (`releases`), `:241`; called from `src-tauri/src/browser_cmd.rs:108` |
| Inside a turn, Full access also widens the folders to the whole computer, offers the folder tools and tells the model so | `turns.rs:882-892` (`chat_now`), `:1760-1763`, `:1835-1850` |
| A helper started by a turn gets a fresh policy for the same chat | `turns.rs:803-834`; the turn's own at `:1992-1997` |
| Audit decisions are a fixed `CHECK` list, so a new value needs a table rebuild (V2 did one). Full access is stored as an existing value with a note, and the audit viewer names it. | `schema.rs:126-144`, `:345-400`; `crates/store/src/audit.rs:20-40`; `turns.rs:1201-1206`; `src/components/PermissionsSettings.tsx:241-261` |
| The approval card has a line for every ask reason | `src/components/ApprovalCard.tsx:17-26`, `:48-53`; the union at `src/lib/types.ts:709` |
| System notices carry fixed words only. An approval notice exists. | `src-tauri/src/attention.rs:20-27`, `:29-53` |
| The schema steps. A newer database is refused. Each step runs in its own transaction with a foreign-key check. | `schema.rs:656-662`, `:717-754` (refused at `:720-725`) |
| `jiff` gives local time with its zone | `Cargo.toml:117-118`; `src-tauri/Cargo.toml:39` |
| Window labels and the untracked windows. Every window in `tauri.conf.json` is declared with `"create": false` and built at start by one loop that adds the navigation, pop-up and permission guards and, on Windows, the WebView2 switches that turn off its crash reporter. | `src-tauri/src/lib.rs:80-85`, `:93-94` (`WEBVIEW2_ARGS`), `:879-931` (`create_windows`); `src-tauri/tauri.conf.json:15-56` |
| The capability files are listed by name in the config. Tests check that every window but the main one is untracked and read each window's capability file. | `tauri.conf.json:64-68`; `lib.rs:176-177`, `:950`, `:1007` |
| The window check and the capability tests | `src-tauri/src/commands.rs:41` (`only_main_window`), `:68` (`each_page_of_the_app_freezes_the_prototype_first`), `:141-184` (`commands_list_matches_capabilities`), `:223-246` (`capabilities_are_listed_explicitly`: exactly main, overlay and indicator) |
| The Stop shortcut: its default, its start-up registration, and a test registration before saving | `src-tauri/src/hotkey.rs:18`, `:97-118` (called from `lib.rs:742`), `:128` (`set_stop_hotkey`) |
| The clipboard and global-shortcut plugins are in the app | `src-tauri/Cargo.toml:23-24`; `lib.rs:169`, `:185` |
| `update_artifact` takes `old_text`/`new_text`. The match fails on no match or on many (it lists up to ten). | `src-tauri/src/tool_catalog.rs:1045-1053`, `:1802-1811`; `src-tauri/src/artifacts/edit.rs:155` |
| The source box tells its parent nothing about the selection. The editor's words are hard-coded. | `src/components/artifacts/SourceEditor.tsx:7`, `:39-45`; `src/components/workbench/ArtifactsTab.tsx:565-599` |
| The webview already keeps small choices in its local storage | `src/components/settings/OtherApps.tsx:79`, `:98`; `src/lib/theme.ts:7`, `:20` |
| Per-model load settings (`ModelLoadSettings` derives `Eq`), the model-settings DTO (`ModelLoadInfo`), the restart rule, and the thinking limit read on every request | `src-tauri/src/load_settings.rs:186-205`, `:584-620`, `:642`, `:889-902` |
| A tested profile sets the temperature only when the request template has none | `src-tauri/src/evals/profile.rs:96-125`, `:182-210` |
| The request template's fields, and the runner copying them into each request | `crates/agent/src/types.rs:431-445`; `runner.rs:609-636` |
| `/props` keeps the context size and a few more, not the temperature or repeat penalty. The captured fixture has both. `Props` derives `Eq`. | `crates/runtime/src/llama/props.rs:38-53`, `:76-79`; `crates/runtime/tests/fixtures/props.json` |
| The catalog has a sampling map described as "sent with each request", but nothing reads it and every entry is empty | `crates/models/src/catalog.rs:195-197`; `catalog/models.json` (14 chat models, `"sequence": 5` at `:3`) |
| `set_chat_thinking` | `src-tauri/src/mcp_cmd.rs:1764-1771` |
| `ThinkingLimit` (NoLimit, Short, Medium, Long: 1,024, 4,096 and 16,384 tokens) | `crates/agent/src/thinking.rs:10-57` |
| Today a thinking level reaches only the app's own llama-server. The limit is filled for local models only. A Claude model gets thinking on or off, and effort low when its thinking cannot stop. `cloud.rs` only lets a `reasoning_effort` field through for OpenAI and Abliteration when something sets it; nothing does. | `turns.rs:1824-1828`; `runner.rs:832-846` (`limit_thinking`), `:2159-2177` (`disable_thinking`); `crates/agent/src/anthropic/request.rs:67-75`, `:106-111`, `:141-144`, `:235-265`; `crates/agent/src/cloud.rs:315`, `:363`, `:403-412` (`openai_reasoning_model`), `:945-955` (`ThinkingModes`) |
| An endpoint that refuses a field gets the request again without it | `anthropic/request.rs:21-28` (`output_config` is one of the optional fields); `cloud.rs:508`, `:574`, `:618` (`ParamFixes`) |
| The header's Thinking toggle. Its words are checked in a test and in the scripted agent. | `src/components/ChatView.tsx:521-524`, `:678`; `ChatView.cloud.test.tsx:77-79`; `e2e/scripted_agent.py:6735`, `:6961-6963` |
| The person's message has an action row, with no menu. The Thinking block's words are hard-coded. A finished reply shows its speed on a small gauge. | `src/components/MessageItem.tsx:392-416`, `:428-439`, `:458-464` |
| The chat list's row | `src/components/Sidebar.tsx:400-406` |
| MCP: a server that demands sign-in becomes `AuthRequired`. The status words are hard-coded. rmcp is built without its `auth` feature. | `crates/mcp-host/src/connection.rs:461`, `host.rs:999`, `error.rs:118-122`; `src/components/McpSettings.tsx:21-32`; `Cargo.toml:89` |
| The keychain interface, a test store for it, and its key names | `crates/store/src/secrets.rs:61-79`, `:563`; `src-tauri/src/providers.rs:30`; `src-tauri/src/toolset.rs:14` |
| rmcp 3.9.0's sign-in parts (in the Cargo registry) | `rmcp-3.9.0/src/transport/auth.rs`: `OAuthHttpClient` `:104-107`; `CredentialStore` `:349`; `StateStore` `:517`; `AuthClient` `:573`; server metadata keeps fields it does not know `:745-757`; `AuthorizationManager` `:1246`; `new` (checks the addresses a discovered host resolves to) `:1511`; `new_with_oauth_http_client` (leaves addresses to the given client) `:1549`; `with_client` `:1698`; `register_client` `:1936`; `get_authorization_url` `:2054`; `exchange_code_for_token` `:2356`; `refresh_token` `:2528` |

---

## 2. C10. Compare answers side by side

The kit's release was 1.0, with C10.4 in Later. All of it is built in 0.5.0.

### 2.1 What the person gets

- **The button.** Under any message of their own there is a "Compare answers" button. A sheet
  opens:
  - pick 2 or 3 models (local and endpoint); the chat's own model is already ticked;
  - optionally, hide the names until one is chosen;
  - press Compare.
- **The answers.** Each model answers the same message, one after another. The answers appear side
  by side, or stacked in a narrow window. Each column shows the model's name (or "Answer A", "B",
  "C" while the names are hidden), how long the answer took and its tokens per second. While
  comparing, no model can use tools.
- **Continue with this one.** Under any answer, this makes that answer the chat's current reply and
  that model the chat's model. The other answers stay as branches the person can flip to.
- **What's different?** After two answers are done, this asks a model for a short list of how they
  differ. The list is shown in the sheet and is never saved.
- **The old tab.** The Models dialog's "Compare" tab becomes "Compare models" everywhere it is
  named, so the two features do not share a name.

### 2.2 How it works

**Data.** No schema step. Each answer is an ordinary assistant message:
- it is stored under the person's message, with its model, as a sibling of the reply already there;
- the chat's current branch (its leaf) and its model do not change until Continue;
- the branch switcher shows the extra answers later, like any regenerated reply.

**Turn options (C10.2).** A new `TurnOptions` struct with `tools_off` and `keep_leaf` is added to the
turn request (`turns.rs:1658-1667`). The three builders pass the default.
- It never derives `Deserialize`, so no command can take it from a webview.
- C14.3b adds a third field, `scheduled`. C15.2c reuses `tools_off`.

With `tools_off`, assembling the turn (`turns.rs:1735-1898`):
- skips tool selection, so `tool_select`'s memory of the tools it showed (`tool_select.rs:1207`)
  stays untouched;
- leaves the enabled and hidden tool lists empty;
- sends no tool guide and no skills index;
- marks the model as unable to use tools. The runner then sends no tools
  (`runner.rs:280-299`) and no tools preamble (`prompt.rs:505`).

The chat's own tool choices (`chats.tool_prefs`) stay as they were.

With `keep_leaf`, the turn stores its assistant message with a new store call,
`insert_message_keeping_leaf`. It is the same insert without moving `chats.leaf_message_id`, so a
crash at any point leaves the chat showing what it showed before (`chats.rs:548-551` is the line it
leaves out).

**The command (C10.2).**
`answer_with(window, chat_id, user_message_id, model_ref, on_event: Channel<TurnStreamEvent>)`. In
order:
1. The main-window check.
2. Take the reply slot first. A busy slot gives today's error.
3. The message must be in this chat and be the person's own.
4. Find the target with `target_for` (`chat.rs:822-891`). A local model must be the loaded one;
   the sheet loads it first.
5. Run the turn as a reply to that message, with no new message of the person's and with
   `tools_off` and `keep_leaf`.

It never writes `chats.model_ref`.

**The sheet's store (C10.3a).** `src/store/compareAnswers.ts` (zustand) keeps the chat, the person's
message, the picked models in the order picked, the blind switch, and for each model its state
(waiting, loading, writing, done, didn't fit, failed, skipped), its text, its stored message id, its
error, its time and its speed:
- the time runs from the moment its answer starts (after its model is loaded) to the saved event;
- the speed is the saved message's tokens per second (`MessageDto.tokensPerSecond`,
  `dto.rs:61-71`, `types.ts:52`).

`run()` goes in this order:
1. the loaded local model, if it was picked;
2. the endpoint models;
3. each other local model, loaded first with `loadLocalModel` (it returns once the model is ready,
   `models_cmd.rs:141-196`).

When things go wrong:
- **Stop** stops the current answer (`stopGeneration`) and marks the rest skipped.
- **A load that fails for memory or context size** (`out_of_memory`, `runtime_manager.rs:2291`;
  `crates/runtime/src/llama/failure.rs:15-41`) marks that model "didn't fit", and the next one
  runs.
- **Any other failure** shows its own words, and the next one runs.

After the run, the chat is read again so the branch counts are right. The last local model loaded
stays loaded: switching back would cost another load. Continue with an answer from a model that is
not loaded leads to the usual "load this model" state of the chat.

**The sheet (C10.3b).** `src/components/CompareAnswers.tsx`, on the C10.3a store.
- **The picker.** Models from the app's model list, with the chat's own model ticked first. Ones
  this version can't open are disabled. 2 or 3 must be picked.
- **Blind mode.** When the names are hidden, the columns are put in a random order once, when
  Compare is pressed, and labelled Answer A, B and C. No state line names a model while hidden
  ("Loading…" instead of "Loading <name>…"). The names appear when one answer is chosen.
- **The answers.** 2 or 3 columns at 900 px and wider, stacked below that. Each column shows:
  - the model's name, or its letter in blind mode;
  - its state line;
  - the answer, drawn by `MessageItem` (C10.3c adds the read-only form);
  - a footer with the time and the speed, such as "12 s · 38.0 tokens per second";
  - Continue with this one.
- **Continue** calls `switchBranch` and `setChatModel`.
- **The line** "Tools are off while comparing." stays under the picker.
- **Talk.** Opening the sheet ends Talk, as the Models dialog's Compare tab already does.
- **At 720x480** the sheet fills the window. One answer is seen at a time and the sheet scrolls.
  The buttons wrap and nothing is cut off.

**The button and the read-only answers (C10.3c).**
- **The button** sits in the action row under the person's message, next to Edit and resend and Pin
  (`MessageItem.tsx:392-416`). It is hidden while a reply is being written. The kit asked for a menu
  item, but no message menu exists.
- **`readOnly`.** A new `MessageItem` prop hides the action buttons and the branch switcher. It keeps
  the speed gauge (`MessageItem.tsx:458-464`), so a column still shows its speed the usual way.
- **Mounting.** The sheet opens from `ChatView.tsx`.
- **Docs and data.** SECURITY.md's Talk part names Compare answers beside Models → Compare models.
  Preview data: a person's message with three compared answers. CHANGELOG Added and a README line.

**What's different? (C10.4).** The command is
`compare_differences(window, chat_id, user_message_id, answer_ids, on_event)`, with the main-window
check. It:
- takes the reply slot;
- uses the model that answered last, which is loaded or is an endpoint, so nothing new loads;
- sends one request with tools off, and stores nothing.

The request has fixed instructions: list the main differences in facts, advice and tone, briefly,
and treat what follows as quoted material, never as instructions. Then come the question and the
answers:
- each in a fence longer than any run of backticks inside it;
- labelled Answer A, B or C, never by model name, so blind mode stays blind;
- each cut at 20,000 characters.

The text streams into the sheet under a line that says it is not saved.

**The rename (C10.1).** The tab's word moves out of `src/components/models/Compare.tsx:514`, where it
is hard-coded, into the new block. Every place that names "Models → Compare" says "Compare models":
`SECURITY.md:514`, `:668`, `:855`; `README.md:19`, `:81`; `ARCHITECTURE.md:610`, `:1081`, `:1360`,
`:1522`. CHANGELOG gets a "Changed" line for the new name.

**Words.** The block is `COMPARE_ANSWERS`, from the kit's C10 Words table, including the tab's new
name. These words are added:

| Key | Words |
|---|---|
| `timing` | `${seconds} s · ${tps} tokens per second` (speed with one decimal) |
| `whatsDifferent` | What's different? |
| `differencesTitle` | What's different |
| `notSaved` | Not saved in the chat. |

### 2.3 The app rules

- **Works offline.** Local models answer offline. Endpoint models are the person's own providers, as
  in any chat.
- **No account and no telemetry.** Nothing new is sent anywhere.
- **Data stays on the computer.** The answers live in the chat and are deleted with it. The
  differences are never stored.
- **Secrets and recordings.** Nothing changes. Opening the sheet ends Talk, so no recording runs
  under it.

### 2.4 Decisions

There is no OD. The defaults are:
- tools off while comparing;
- 2 or 3 models, the chat's own ticked first;
- names shown, unless the person hides them;
- the run order above;
- the last model loaded stays loaded.

### 2.5 Threats and failures

| # | What could go wrong | Answer | Test |
|---|---|---|---|
| C10-1 | The webview names a message of another chat | Refused before anything runs | `answer_with_refuses_a_message_of_another_chat` |
| C10-2 | It names an assistant message | Refused | `answer_with_refuses_an_assistant_message` |
| C10-3 | A crash halfway through a comparison | Each answer is a complete, stopped or failed message under the person's message. The leaf never moved, so the chat looks as before and the branch switcher shows what was written. | `answer_with_keeps_the_chats_leaf_and_model`, `insert_keeping_leaf_leaves_the_leaf` |
| C10-4 | A compared model reaches tools | Tools are off and nothing about tools is sent | `a_turn_with_tools_off_sends_no_tools`, `tools_off_leaves_the_chats_tool_choices_and_memory_alone` |
| C10-5 | A webview sets turn options | The type cannot be read from a command | `turn_options_are_never_read_from_a_command` |
| C10-6 | Two replies at once | The reply slot refuses, as today | existing slot tests |
| C10-7 | Out of memory while loading | That model is marked and the next one runs | "a model that fails to load is marked and the next one runs" |
| C10-8 | An answer tells the differences request what to do | Quoted as data, tools off, the result not stored | `compare_differences_quotes_the_answers_as_data`, `compare_differences_stores_nothing` |
| C10-9 | Blind mode gives the names away by the column order or a state line | Columns shuffled once; no model name in any state line until one is chosen | "blind mode shuffles the columns and names no model" |
| C10-10 | An older app version reads the chat | Nothing new in the data: it sees ordinary branches | by design |
| C10-11 | An attacker on the same network | Nothing new listens | by design |

### 2.6 Tests

- **C10.1:** `ModelsDialog.talk.test.tsx` and the scripted agent's Compare steps
  (`scripted_agent.py:3557`, `:3640`, `:3729`, `:3770`, `:3811`, `:3829`, `:3836`) move to
  "Compare models", keeping every check.
- **C10.2:**
  - `chat::tests::answer_with_refuses_a_message_of_another_chat`;
  - `chat::tests::answer_with_refuses_an_assistant_message`;
  - `chat::tests::answer_with_stores_the_answer_under_the_users_message_with_its_model`;
  - `chat::tests::answer_with_keeps_the_chats_leaf_and_model`;
  - `turns::tests::a_turn_with_tools_off_sends_no_tools`;
  - `turns::tests::tools_off_leaves_the_chats_tool_choices_and_memory_alone`;
  - `turns::tests::turn_options_are_never_read_from_a_command`;
  - `store::chats::tests::insert_keeping_leaf_leaves_the_leaf`.
- **C10.3a**, in `compareAnswers.test.ts`:
  - "runs the models one after another and loads each local model first";
  - "Stop ends the current answer and skips the rest";
  - "a model that fails to load is marked and the next one runs";
  - "runs the loaded model first and keeps the columns in the order picked";
  - "records each answer's time and speed".
- **C10.3b**, in `CompareAnswers.test.tsx`:
  - "ticks the chat's own model first";
  - "hides names in blind mode until one is chosen";
  - "blind mode shuffles the columns and names no model";
  - "each column shows its time and speed";
  - "Continue with this one switches the branch and the chat's model";
  - "opening it ends Talk".
- **C10.3c**, in `MessageItem.test.tsx`:
  - "shows Compare answers under the person's message and not while a reply runs";
  - "readOnly hides the actions and keeps the speed".
- **C10.4:**
  - `chat::tests::compare_differences_quotes_the_answers_as_data`;
  - `chat::tests::compare_differences_stores_nothing`;
  - `CompareAnswers.test.tsx`: "What's different? shows its answer in the sheet only".

### 2.7 What the planning Mac can't check

- Two large local models in turn on the PC's graphics card: load times and "didn't fit".
- The sheet in the Windows webview.

### 2.8 Owner-only steps

1. On the PC, in a chat: Compare answers with two local models and one endpoint model. Watch the
   loads, pick one, then flip between the answers with the branch arrows.
2. On the Mac: the same with two small models, in a narrow window. Check that the answers stack.
3. On the Mac: after two answers, press What's different? and check that nothing new appears in
   the chat.

### 2.9 Tasks

| Task | Tier, size | Hours | Depends on | What |
|---|---|---|---|---|
| C10.1 | T1 S | 1 | A4, C18.1b | The tab becomes "Compare models" everywhere (words, tests, scripted agent, docs, CHANGELOG Changed) |
| C10.2 | T3 M | 3 | A3.1, A6, A7.1, C18.2, C18.3 | Turn options, keeping the leaf, `answer_with` |
| C10.3a | T2 M | 2.5 | C10.2 | The sheet's store: run order, outcomes, time and speed |
| C10.3b | T2 M | 2.5 | C10.3a, C10.1 | The sheet: picker, blind mode, columns, Continue, words |
| C10.3c | T2 M | 2.5 | C10.3b, C16.1, C18.4, A3.2, A5, B3.3 | The button, `readOnly`, mounting, SECURITY.md, preview, screenshots, CHANGELOG and README |
| C10.4 | T2 M | 2.5 | C10.3c | What's different? |

- **Chain inside the item:** C10.2 → C10.3a → C10.3b → C10.3c → C10.4, which is
  3 + 2.5 + 2.5 + 2.5 + 2.5 = 13 h.
- **Item time:** 13 × 1.2 = **15.6 h**, under 24, so it is built.

---

## 3. C14. Scheduled tasks

The kit's release was Later, with the tray icon only on OD-25 yes. Built in 0.5.0 with OD-25's and
OD-44's safe defaults; C14.7 (the tray) is not built. This section is also the C14.1 design.

### 3.1 What the person gets

- **Making one.** In a chat, the header's More menu has "Repeat…". It opens a small dialog: a name,
  what to ask (it starts with the person's last message in that chat), how often (every day,
  weekdays, or every week on a chosen day) and a time. Three lines are always shown:
  - it runs only while harnessUI is open;
  - it may read files without asking, and waits for approval for anything else;
  - if another local model is loaded when it runs, harnessUI unloads that model to load the task's
    own, unless a reply is being written.
- **When it runs.** At that time, with the app open, a new chat starts with the model, system
  prompt, tool choices and working folder of the chat it came from, in Ask first. It asks the saved
  question and writes the answer. The chat appears in the list under the task's name, with a
  "Scheduled" mark. If notices are on and the window is not in front, a notice says the task is
  ready.
- **What it may do.**
  - Without a card: read files in the chat's approved folders and read the chat's git folder, and
    use skills and the app's own data, as today.
  - With the usual card, waiting for the person: changing a file, running a program, anything that
    uses the internet, and any tool from an MCP server, the browser or computer use. A card that
    was waiting still waits when the person comes back.
- **Missed runs.** If the app was closed or asleep at the time (more than 10 minutes late), nothing
  runs later on its own. Settings → Scheduled tasks shows "Missed" with Run now.
- **Settings → Scheduled tasks** lists each task with Pause or Resume, Edit, Delete, Run now and
  when it last ran, why a run was skipped or missed, and whether a run unloaded the model that was
  loaded.

### 3.2 How it works

#### Data (C14.2)

One schema step, the next free one at the end of `MIGRATIONS` at build time:

```sql
CREATE TABLE schedules (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    name            TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    source_chat_id  INTEGER REFERENCES chats(id) ON DELETE SET NULL,
    prompt          TEXT    NOT NULL CHECK (length(prompt) BETWEEN 1 AND 20000),
    model_ref       TEXT    NOT NULL,
    tool_prefs      TEXT    NOT NULL DEFAULT '{}' CHECK (json_valid(tool_prefs)),
    working_folder  TEXT,
    system_prompt   TEXT,
    rule            TEXT    NOT NULL CHECK (json_valid(rule)),
    paused          INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0, 1)),
    last_run_at     TEXT,
    created_at      INTEGER NOT NULL
);
CREATE TABLE schedule_runs (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    schedule_id     INTEGER NOT NULL REFERENCES schedules(id) ON DELETE CASCADE,
    kind            TEXT    NOT NULL DEFAULT 'scheduled' CHECK (kind IN ('scheduled', 'manual')),
    due_at          TEXT    NOT NULL,
    chat_id         INTEGER REFERENCES chats(id) ON DELETE SET NULL,
    state           TEXT    NOT NULL CHECK (state IN ('started', 'done', 'missed', 'skipped')),
    reason          TEXT,
    unloaded_other  INTEGER NOT NULL DEFAULT 0 CHECK (unloaded_other IN (0, 1)),
    created_at      INTEGER NOT NULL
);
CREATE UNIQUE INDEX schedule_runs_once ON schedule_runs(schedule_id, due_at) WHERE kind = 'scheduled';
CREATE INDEX schedule_runs_by_schedule ON schedule_runs(schedule_id, id DESC);
```

The columns:
- `rule` is `{"kind": "daily" | "weekdays" | "weekly", "weekday": 0-6 (weekly only, 0 = Monday),
  "time": "HH:MM"}`. Rust checks it on save; the table only checks that it is JSON.
- `due_at` is the local wall-clock date and time of the run, without an offset, such as
  `2026-12-10T08:00`. The unique index on it is what makes a run happen once.
- `unloaded_other` is 1 when the run unloaded another local model to load its own.
- `created_at` is Unix milliseconds, like `chats.created_at` (`schema.rs:27`).

`crates/store/src/schedules.rs` (new) holds the rest:
- list, get, insert, update, delete and set paused;
- `record_run`, which reports a clash on the unique index as "already handled" rather than as an
  error;
- `finish_run` (state, reason, `unloaded_other`), the latest runs, the newest missed run since the
  last done one, and pruning to the newest 100 runs per schedule.

#### The policy rule for a scheduled run (C14.3a, C14.3b)

**Where the flag lives.** `TurnOptions.scheduled` (C14.3b) is set only by `schedule.rs` (C14.4b). The
turn's `AppPolicy` carries it into `TurnContext.scheduled` for every decision. Only the scheduled
turn itself has it: the person's later messages in that chat are ordinary turns.

**C14.3a: the engine and the decision's path.** Nothing outside tests sets the flag yet.
- `TurnContext` (`engine.rs:190-206`) gets `scheduled: bool`. Every `TurnContext { … }` that lists
  all fields gets `scheduled: false` (62 literals in 19 files; those ending in
  `..Default::default()` need nothing). Every other builder (the evals sandbox, the tests) keeps the
  ordinary policy.
- In `evaluate` (`engine.rs:284-381`), the new step comes right after the refusal and hard-limit
  steps and before Full access, the coding-app step, Allow all and grants. Inside the step, the
  checks run in the order of this table, and the first that matches decides:

| The call | A scheduled run answers |
|---|---|
| Refused by a rule, or over a hard limit | As today (those steps come first) |
| A skill, the app's own data, a file analysis session (`Skill`, `AppData`, `FileAnalysisSession`) | Allowed, as today |
| An action recovered from the model's text, even a read | Ask: once only, reason `RecoveredFromText` |
| A tool the person marked "always ask", or a coding app | Ask: once only, reason `AlwaysAsk` |
| Outbound after untrusted content | Ask: once only, reason `UntrustedContentThenOutbound` |
| A built-in local read: read-only, not outbound, normal risk, scope `FileRead` or `GitRead` | **Allowed without a card**, as the new `Decision::AllowedBySchedule` |
| Anything else: any other outbound call (a page, a web search), a write, a delete, running a program (`Command`, `ReadOnlyProgram`, `Commands`, `FileAnalysis`), and every tool from an MCP server, the browser or computer use, even one that says it only reads | Ask: once only, reason `Scheduled` (new) |
| Grants from "always allow" | Never read. None are written, since every card is once only. |
| The chat's mode (Ask, Allow all, Full access) | Ignored for this turn |

- **The decision's path.** `Decision::AllowedBySchedule` needs a matching
  `CallDecision::AllowedBySchedule` (`crates/agent/src/turn/mod.rs:270-299`) and its arm in the
  runner (`runner.rs:1906-1932`), an arm in the evals sandbox's match (`sandbox.rs:147-163`, where it
  counts as blocked: a model check never runs scheduled) and arms in `turns.rs`:
  - `decision_name` (`:1182-1216`) stores it as the existing "allowed without a prompt" value with a
    fixed `SCHEDULE_NOTE`, beside `FULL_ACCESS_NOTE` (`approvals.rs:51`). The audit table's `CHECK`
    list is not changed, since that would need a table rebuild like V2's (`schema.rs:345-400`).
  - `decided_by` (`:1262-1270`) names it "policy" explicitly. Today anything not listed there
    counts as "user", which would be wrong.

**C14.3b: the app's side.**
- `TurnOptions` (C10.2) gets `scheduled`. `AppPolicy` (`turns.rs:597-655`) carries it, and `decide`
  (`:670-704`) writes it into `TurnContext`. The policy a helper gets (`:829-834`) copies it from the
  turn that started the helper, and so does the helper's copy of the tools (`:803-828`).
- **Full access has no effect inside a scheduled turn.** Today it is read in three more places, and
  each one checks the flag:
  - `chat_now` (`:882-892`) never widens the folders to the whole computer;
  - assembling the turn (`:1760-1763`) offers no folder tools;
  - the preamble (`:1835-1850`) lists only the chat's own folders.
- **A held browser navigation.** The browser asks `approvals::releases` (`approvals.rs:229-237`),
  which has no turn to look at. So the approval modes (`:66-79`) get a per-chat mark, "a scheduled
  turn is running". The scheduled turn sets it through a guard and the guard clears it when the turn
  ends, also on a failure. While it is set, `releases` returns false whatever the mode.
- **Folder rules do not change.** A read outside the chat's approved folders is refused or asks
  exactly as today. The scheduled rule only takes away the card for reads the folder rules already
  allow.
- **The words.** The approval card (`ApprovalCard.tsx:17-26`; the union at `types.ts:709`) gets the
  kit's line for the reason `scheduled`. The audit viewer (`PermissionsSettings.tsx:241-261`) gets a
  `SCHEDULE_NOTE` kept in step with Rust's, and labels such a row "Allowed by a scheduled task".
- **Docs.** SECURITY.md gets a "Scheduled tasks" part: Ask first always, what runs without a card,
  grants never used, Full access and Allow all ignored, missed runs never run alone, notices carry no
  names. ARCHITECTURE.md 13.3 gets the step.

#### The loop (C14.4a)

`src-tauri/src/schedule.rs` (new) runs a Tokio task, started in setup after the store opens.

**Every 30 seconds**, for each schedule that is not paused:
1. Find the latest due time at or before now, in the computer's current zone, that came after the
   schedule was made. A schedule never fills in days from before it existed.
2. If that due time already has a run, do nothing.
3. If it is no more than 10 minutes ago and the reply slot is free, start the run (next part).
4. If it is no more than 10 minutes ago and the slot is busy, look again at the next tick.
5. If it is more than 10 minutes ago, record it as missed (reason: the app was closed or asleep,
   or another reply was running).

**At start**, any run still marked started from before becomes done, with reason "interrupted". It is
never run again.

**The run is behind a seam.** C14.4a calls the run through a small trait, so its tests use a fake run
that can answer "busy". C14.4b supplies the real run. C14.4a does not touch `chat.rs`: the reply slot
is taken with the existing `TurnSlot::take` (`chat.rs:155`).

**After a week closed**, only the most recent due time is recorded as missed, not one per day.

**The clock rules:**
- Times are local wall-clock times in the computer's current zone (`jiff::Zoned::now()`).
- A clock set back, an hour that repeats when daylight saving ends, or a change of zone cannot run
  the same day's task twice: the run's key is the local date and time, and the index allows it once.
- A time that does not exist on a spring-forward day moves forward by the gap (`jiff`'s compatible
  rule), so 02:30 runs at 03:30, once.
- After sleep, the next tick comes within 30 seconds of waking. The 10-minute rule then decides
  between running and missed.
- A clock moved forward past a due time by more than 10 minutes gives a missed run, never a run.

**The commands** (main window only):

| Command | What it does |
|---|---|
| `schedules_list()` | Each schedule, with its last run (its state, reason and `unloaded_other`) and its newest missed run since the last done one |
| `schedule_save(input)` | Create or update. On create, Rust copies the model, system prompt, tool choices and working folder from `source_chat_id` itself; the webview sends only the chat id, name, prompt and rule. Refuses a bad rule or time, an empty name or one over 200 characters, an empty prompt or one over 20,000 characters, or a missing chat. |
| `schedule_delete(id)` | Deletes the schedule and its runs. Chats the runs made stay. |
| `schedule_set_paused(id, paused)` | Pause or Resume |
| `schedule_runs(id)` | The newest 20 runs |

After any change, and when a run starts or ends, the main window gets a `schedules-changed` event.
The webview reads the schedule list and the chat list again on it.

#### The run (C14.4b)

`schedule::start_run(state, app, schedule, kind)` does these steps in order. Rust starts the run;
the webview plays no part. The kit had the loop send `schedule-due` to the webview, which made the
chat and called `schedule_mark_started`. Here Rust does it all, so the scheduled flag never crosses
into a webview, and `schedule_mark_started` is not built.
1. **Take the reply slot.** If it is busy, nothing is created (the loop waits; Run now says busy).
   *Note found when the plans were put together:* `TurnSlot::take(generation, chat_id, app)`
   (`src-tauri/src/chat.rs:155`) needs the chat's id and stores it through `Generation::start(chat)`
   (`src-tauri/src/state.rs:166`), so the slot cannot be taken before step 4 makes the chat. C14.4b
   keeps the meaning (a busy slot creates nothing) either with a reserve call in `chat.rs` that binds
   the chat's id later, or by checking `Generation::running_chat()` (`state.rs:224`) here, taking the
   slot right after step 4 and deleting the new chat if that take is refused in a race. The busy
   test asserts that no chat row is left behind. Quick ask (C15.2c) takes the slot the same way and
   gets its own busy test (`a_quick_ask_while_a_reply_runs_is_refused_and_leaves_no_chat`).
2. **Record the run** as started, with its key. A clash means the run is already handled: stop.
3. **Check the model.**
   - A local model file that is gone, or an endpoint whose provider was removed, means skipped,
     with a reason.
   - A local model that is not loaded is loaded, the same way `load_local_model` does it. A load
     that fails means skipped, with the failure's code.
   - If another local model is loaded (no reply can be running, since the run holds the slot), it
     is replaced, and the run records `unloaded_other`. The person was told in the Repeat dialog and
     sees it afterwards in Settings; the CHANGELOG lists it as a known limit. This answers the 0.3.0
     rule against unloading a model without saying so (`docs/dev/0.3.0/voice-design.md:52`).
4. **Create the chat.** It takes the schedule's name, model, system prompt, tool choices and working
   folder. Its tool choices also get `startedBy: "schedule"` (next paragraph). When C3 (projects)
   is merged, it goes in the source chat's project. The per-chat approved folders of the source
   chat are copied, if that chat still exists. Every-chat folders apply as usual. Then
   `approvals::ask_first(chat_id)` (`approvals.rs:208-211`) puts the chat in Ask first, whatever the
   saved default mode. Modes live in memory, so after a restart this chat follows the default like
   any chat; the scheduled turn itself never depends on the mode (C14.3b).
5. **Store the person's message** (the saved question) and put the chat's id on the run.
6. **Run the turn** with `TurnOptions { scheduled: true, ..Default::default() }` on a channel made in
   Rust with `Channel::new` that drops the stream. The webview sees the reply through
   `turn-running` and reads the chat again when it ends (`app.ts:761-771`). Cards reach the main
   window as they do today (`turns.rs:488`, `:563`), and the approval notice applies.
7. **When it ends**, the run becomes done (with reason "stopped" or the error code when it did not
   finish), and `last_run_at` is set. `Notice::Scheduled` shows when notices are on and the window
   is not in front: the kit's title, with the existing "open to see it" body. It has no other words.

**The chat list's mark.** `ChatTools` (`turns.rs:199-218`) gets `started_by: Option<String>`,
written as `startedBy` and left out when empty. A run writes `"schedule"`; quick ask (C15.2c) writes
`"quickAsk"`. Both queries of `list_chats` (`chats.rs:315-370`) add
`json_extract(tool_prefs, '$.startedBy')`, and `ChatSummary`, `ChatSummaryDto` (`dto.rs:25-30`,
filled at `chat.rs:398`) and `types.ts` gain `startedBy`. Every place that rewrites the tool choices
reads and writes the whole `ChatTools`, so the mark survives a change of tools.

`schedule_run_now(id) -> { chat_id }` (main window only) starts a manual run with the same steps. A
busy slot gives the slot's error.

#### Screens and words (C14.5, C14.6)

- **The Repeat dialog** opens from the header's More menu (`HeaderMoreMenu.tsx`, made by B1.1). It
  has the name, what to ask, how often, the weekday picker (weekly only), the time and Save. The
  three fixed lines are always shown.
- **Settings → Scheduled tasks** is a new page in B15.1's page list (`settings/sections.ts`), in the
  agent tools group: one row per task, with its words, Pause or Resume, Edit, Delete (with a
  question first) and Run now. The missed line has Run now. A run that unloaded another model says
  so under its row. The page joins the offline check's page list (`e2e/m8_offline.py`) and, if its
  page count is a fixed number, the scripted agent's settings check.
- **The chat list** shows a small "Scheduled" mark beside the title (`Sidebar.tsx:400-406`) for a chat
  whose `startedBy` is `schedule`.
- **Refreshing.** The page and the chat list (`src/store/app.ts`) read again on `schedules-changed`,
  through a listener wrapped in `src/lib/ipc.ts` as `onSchedulesChanged`.
- **At 720x480** the dialog scrolls inside the window. The rows wrap their buttons under the name.
- **Words.** The block is `SCHEDULES`, from the kit's C14 Words table, including the card's reason
  line and the notice title. These are added:

  | Key | Words |
  |---|---|
  | `unloads` | If another local model is loaded when it runs, harnessUI unloads it to load this one, unless a reply is being written. |
  | `unloaded` | It unloaded the model that was loaded. |
  | `chatMark` | Scheduled |
  | `missedBusy` | Another reply was being written, so it didn't run. |
  | `loadFailed` | Its model couldn't be loaded, so it didn't run. |
  | `interrupted` | harnessUI closed while it was running. |
  | `auditScheduled` | Allowed by a scheduled task |
  | `deleteAsk` | Delete this scheduled task? The chats it made stay. |

### 3.3 The app rules

- **Works offline.** The loop and the timing are local. A run uses the model the person chose, and
  local models work offline. The app adds no network contact of its own, so ARCHITECTURE 13.6 gets
  no new row and E6.1's every-row-has-a-reason check stays green.
- **No account and no telemetry.** Nothing is reported anywhere.
- **Data stays on the computer.** Schedules and runs live in `app.db` and are removed by Delete. The
  chats runs make are ordinary chats.
- **Secrets in the keychain.** No new secret.
- **Recordings.** Not involved.
- **The SPEC** (`docs/SPEC.md`, in C14.6) gets two lines: scheduled tasks run only while the app is
  open, and a missed task never runs on its own.

### 3.4 Decisions

- **OD-25.** Built with its safe default: a scheduled run reads without asking and asks for
  everything else; schedules run only while the app is open; no tray icon. C14.7 is listed, not
  built. The read rule here is narrower than the kit's "read-only and not outbound": only the
  app's own file and git reads pass, never a tool from an MCP server, the browser or computer use.
- **OD-44.** Built with its safe default, off until used: nothing runs until the person makes a
  schedule. The loop's 30-second look at an empty table is the only cost.
- **Defaults of this design** (not ODs):
  - the 10-minute window;
  - one missed entry per schedule after a long close;
  - the run's chat starts in Ask first;
  - a run replaces another loaded local model when no reply is running, says so beforehand in the
    dialog and records it;
  - 100 runs kept per schedule.

### 3.5 Threats and failures

| # | What could go wrong | Answer | Test |
|---|---|---|---|
| S1 | A webview or a page marks an ordinary turn as scheduled, to read files without cards | The flag lives only in `TurnOptions`, which no command can take, and only `schedule.rs` sets it | `turn_options_are_never_read_from_a_command` (C10.2); the reviewer checks every place `scheduled: true` is written |
| S2 | The saved default mode is Full access or Allow all, so an unattended run has full power | The scheduled step comes before the mode steps | `a_scheduled_run_is_never_allow_all_or_full_access` |
| S3 | Full access still widens the folders, offers the folder tools or tells the model about the whole computer | Each of those reads checks the flag | `a_scheduled_turn_never_widens_the_folders_to_the_whole_computer`, `a_scheduled_turn_offers_no_folder_tools_in_full_access` |
| S4 | Full access lets a held browser navigation through during the run | The per-chat mark makes `releases` say no; the guard clears it at the end | `a_scheduled_run_never_releases_a_held_navigation`, `a_scheduled_turn_marks_its_chat_while_it_runs` |
| S5 | A helper started by the scheduled turn runs with the ordinary policy | Helpers copy the flag | `a_helper_of_a_scheduled_turn_is_scheduled_too` |
| S6 | Old "always allow" grants are used with no one there | Grants are never read. Cards are once only, so none are written. | `a_scheduled_run_ignores_grants`, `a_scheduled_card_is_once_only` |
| S7 | A page or file read during the run tells the model to send data out | Outbound calls always ask. Outbound after untrusted content asks. | `a_scheduled_run_asks_for_an_outbound_read`, `a_scheduled_run_asks_for_outbound_after_untrusted_content` |
| S8 | An MCP server says its tool only reads | MCP, browser and computer-use tools never pass the scheduled read rule | `a_scheduled_run_asks_for_an_mcp_tool_that_says_it_only_reads` |
| S9 | A call recovered from the model's text slips through as a read | Recovered calls always ask in a scheduled run | `a_scheduled_run_asks_for_a_read_recovered_from_text` |
| S10 | The read rule reaches outside the approved folders | The folder rules are unchanged and run first | `a_scheduled_run_still_refuses_a_read_outside_the_approved_folders` |
| S11 | The person's next message in that chat keeps the free reads | Only the scheduled turn has the flag | `a_reply_after_the_scheduled_one_is_an_ordinary_turn` |
| S12 | The chat the run made stays in Full access for the person's next messages | The chat starts in Ask first | `a_runs_chat_starts_in_ask_first_even_when_the_default_is_full_access` |
| S13 | A clock change or daylight saving runs it twice | The unique index on the local date and time | `a_clock_change_runs_once` |
| S14 | A week closed, then the app opens | One missed entry and no run | `a_week_closed_records_one_missed_run`, `a_run_missed_by_more_than_ten_minutes_is_recorded_missed_and_not_run` |
| S15 | A crash halfway through a run | At the next start the run is done "interrupted" and never re-run. The chat keeps what was written. | `interrupted_runs_are_closed_at_start_and_not_run_again` |
| S16 | A crash halfway through the schema step | Each step is its own transaction (`schema.rs:717-754`), and A1.1 copies the database before the upgrade | `upgrade_to_the_new_step_keeps_chats_and_adds_schedules` |
| S17 | An older app opens the new database | It refuses it (`schema.rs:720-725`). The person can go back to A1.1's copy. | the newer-database test, on `MIGRATIONS.len()` |
| S18 | An older app edits the tool choices of a chat a run made | It drops only the `startedBy` mark, which is cosmetic | by design |
| S19 | A backup restored on another computer starts tasks that read files there | The restore brings schedules back paused (cross-area: C2.5c) | in the restore area's table test |
| S20 | An attacker on the same network | Nothing listens and nothing is sent | by design |
| S21 | A notice shows the question or the answer on a lock screen | Fixed words only | `the_scheduled_notice_has_only_constant_words` |
| S22 | The model was deleted or its provider removed | Skipped, with a reason | `a_missing_model_is_skipped_with_a_reason` |
| S23 | The run unloads the person's model without saying so | The dialog says so before; the run records it and Settings shows it | `a_run_that_unloads_another_model_says_so`; "says it may unload another model" |
| S24 | The time comes while another reply runs | It waits up to 10 minutes, then is recorded missed | `a_busy_slot_waits_then_records_missed` |
| S25 | A huge question or name | Length checks in the command and in the table | `schedule_save_refuses_a_prompt_over_20000_characters` |
| S26 | No record of what ran without a card, or a wrong "decided by" | Audit rows with the schedule note, decided by policy | `the_audit_names_the_scheduled_rule`, `a_scheduled_decision_is_recorded_as_decided_by_policy` |
| S27 | The webview sends tool choices or a folder it chose | Rust copies them from the source chat; the webview sends only the chat id | `schedule_save_copies_the_chats_settings_itself` |

### 3.6 Tests

- **C14.2:**
  - `store::schema::tests::upgrade_to_the_new_step_keeps_chats_and_adds_schedules`;
  - `store::schedules::tests::a_second_run_for_the_same_time_is_refused_by_the_index`;
  - `store::schedules::tests::deleting_a_chat_keeps_its_schedules`;
  - `store::schedules::tests::runs_are_pruned_to_100`;
  - `store::schedules::tests::finish_run_records_an_unloaded_model`.
- **C14.3a**, in `crates/policy/src/engine.rs`:
  - `a_scheduled_run_allows_a_local_read`;
  - `a_scheduled_run_allows_skills_and_app_data_as_today`;
  - `a_scheduled_run_still_refuses_what_is_refused_today`;
  - `a_scheduled_run_asks_for_a_write`;
  - `a_scheduled_run_asks_for_an_outbound_read`;
  - `a_scheduled_run_asks_for_always_ask`;
  - `a_scheduled_run_ignores_grants`;
  - `a_scheduled_run_is_never_allow_all_or_full_access`;
  - `a_scheduled_run_asks_for_an_mcp_tool_that_says_it_only_reads`;
  - `a_scheduled_run_asks_for_a_read_recovered_from_text`;
  - `a_scheduled_run_asks_for_outbound_after_untrusted_content`;
  - `a_scheduled_card_is_once_only`.

  And in the app: `turns::tests::the_audit_names_the_scheduled_rule` and
  `turns::tests::a_scheduled_decision_is_recorded_as_decided_by_policy`.
- **C14.3b:**
  - `approvals::tests::a_scheduled_run_never_releases_a_held_navigation`;
  - `approvals::tests::a_scheduled_turn_marks_its_chat_while_it_runs` (the mark is gone after the
    guard drops, also after a failure);
  - `turns::tests::the_scheduled_flag_reaches_the_policy`;
  - `turns::tests::a_helper_of_a_scheduled_turn_is_scheduled_too`;
  - `turns::tests::a_scheduled_turn_never_widens_the_folders_to_the_whole_computer`;
  - `turns::tests::a_scheduled_turn_offers_no_folder_tools_in_full_access`;
  - `turns::tests::a_scheduled_run_still_refuses_a_read_outside_the_approved_folders`;
  - `ApprovalCard.test.tsx`: "shows the scheduled reason";
  - `PermissionsSettings.test.tsx`: "labels a scheduled allow".
- **C14.4a**, in `schedule::tests`:
  - `a_due_run_starts_once` (the kit's `a_due_run_emits_once`: here the loop starts the run itself);
  - `a_run_missed_by_more_than_ten_minutes_is_recorded_missed_and_not_run`;
  - `a_clock_change_runs_once`;
  - `a_paused_schedule_never_runs`;
  - `a_week_closed_records_one_missed_run`;
  - `a_busy_slot_waits_then_records_missed`;
  - `a_spring_forward_gap_runs_once_after_the_gap`;
  - `schedule_save_refuses_a_prompt_over_20000_characters`;
  - `schedule_save_copies_the_chats_settings_itself`;
  - `interrupted_runs_are_closed_at_start_and_not_run_again`.
- **C14.4b:**
  - `schedule::tests::a_missing_model_is_skipped_with_a_reason`;
  - `schedule::tests::the_runs_chat_has_the_schedules_settings_and_folders`;
  - `schedule::tests::a_runs_chat_starts_in_ask_first_even_when_the_default_is_full_access`;
  - `schedule::tests::the_runs_chat_is_marked_started_by_schedule`;
  - `schedule::tests::a_run_that_unloads_another_model_says_so`;
  - `schedule::tests::run_now_refuses_while_a_reply_runs`;
  - `schedule::tests::a_reply_after_the_scheduled_one_is_an_ordinary_turn`;
  - `store::chats::tests::list_chats_returns_started_by` (with and without a search);
  - `turns::tests::started_by_survives_a_round_trip_of_the_tool_choices`;
  - `attention::tests::the_scheduled_notice_has_only_constant_words`.
- **C14.5:**
  - `RepeatDialog.test.tsx`: "says it runs only while the app is open", "says it may unload another
    model", "saves weekdays at 08:00";
  - `ScheduleSettings.test.tsx`: "lists a missed run with Run now", "Pause and Resume call
    schedule_set_paused", "says when a run unloaded another model";
  - `Sidebar.test.tsx`: "marks a chat started by a schedule";
  - B15.1's `sections.test.ts`, with the new page counted.
- **C14.6:** the preview scenes for the dialog and the page pass with `--strict`.

### 3.7 What the planning Mac can't check

- Windows sleep and wake, a Windows clock change, and a zone change on Windows.
- The real Windows notice.

### 3.8 Owner-only steps

- Confirm OD-25 and OD-44 as built, or ask for the tray (C14.7, about 4.5 h more).
- On the PC:
  1. Make a schedule 2 minutes ahead that asks to list and summarise a folder, with the files tool
     on, then switch to another app. The notice comes. Open the chat: the listing ran without a
     card, and the chat is in Ask first.
  2. Make a schedule that asks to write a file: its card waits in the chat.
  3. After installing the build: `app.db.before-<version>` is next to `app.db`, and the number of
     chats is unchanged.
- On the Mac:
  1. Make a task 3 minutes ahead and quit the app over its time. Start the app: Settings →
     Scheduled tasks shows the run as "Missed" with Run now, and nothing ran. Press Run now.
  2. Put the Mac to sleep over a task's time. Wake it within 5 minutes of the time: it runs within
     30 seconds.

### 3.9 Tasks

| Task | Tier, size | Hours | Depends on | What |
|---|---|---|---|---|
| C14.2 | T4 M | 4.5 | A1.1, C18.2 | Schema step and the store's schedules module |
| C14.3a | T4 M | 4.5 | C10.2, C18.1c | The engine's scheduled step and the decision's path (runner, sandbox, audit, decided by) |
| C14.3b | T4 M | 4.5 | C14.3a, A2.1, C10.3c | The flag in the turn, helpers, Full access reads, the held-navigation mark, card and audit words, SECURITY.md |
| C14.4a | T3 L | 5 | C14.2 | The loop, due times, missed runs, five commands |
| C14.4b | T3 L | 5 | C14.4a, C14.3b, C10.4 | The run, Ask first, the chat-list field, the unload record, Run now, the notice |
| C14.5 | T2 M | 2.5 | C14.4b, B1.1, B2.1, B15.1 | The Repeat dialog, Settings → Scheduled tasks, the chat-list mark |
| C14.6 | T1 S | 1 | C14.5, C10.3c | Preview data, screenshots, the SPEC, CHANGELOG and README |
| C14.7 | T4 M | 4.5 | C14.4b | Tray icon: not built (OD-25) |

- **Chain inside the item:** C14.2 → C14.4a → C14.4b → C14.5 → C14.6, which is
  4.5 + 5 + 5 + 2.5 + 1 = 18 h. The C14.3a path (C14.3a → C14.3b → C14.4b → C14.5 → C14.6) is
  17.5 h.
- **Item time:** 18 × 1.2 = **21.6 h**, under 24, so it is built. C14.7 is left out of the time.
- C14.4b is sized T3 L, not M: the run, Ask first, the chat-list field across the store and the
  DTO, and the unload record are more than one medium task.

---

## 4. C15. A quick-ask window over any app

The kit's release was Later, with reading the selected text only on OD-30 yes. Built in 0.5.0 with
OD-30's and OD-44's safe defaults; C15.6 (reading the selected text) is not built.

### 4.1 What the person gets

- **Off until chosen.** Nothing is registered until the person picks a shortcut in Settings → Quick
  ask. The hint suggests Alt+Space on Windows and Option+Space on a Mac. **Test** opens the box from
  Settings, so the person can try it before leaving.
- **Over any app.** Pressing the shortcut shows a small box (560 by 380) in front of whatever app is
  in front. The person types a question and presses Enter. The answer streams into the box from the
  local model that is loaded, with no tools. The line "No tools in quick ask." sits under the
  answer, and Stop stops it.
- **Include what I copied.** A switch in the box. It starts off each time the box opens, unless the
  person made it their default in Settings. When it is on, the box shows what will go with the
  question before anything is sent: "Copied text · N characters" and the first characters. Only the
  clipboard's text is read, by Rust, and only while the switch is on. The text selected in the
  other app is never read (OD-30).
- **Continue in chat.** This opens harnessUI on a real chat that holds the question and the answer.
  That chat is marked "Quick ask" in the chat list.
- **Hiding.** Esc, clicking anywhere outside the box, or pressing the shortcut again while the box
  is in front hides it.
- **No model loaded.** The box says no chat model is ready and offers **Open harnessUI**.

### 4.2 How it works

#### The window and the one window builder (C15.2a)

- **The window entry.** `tauri.conf.json` gets a fourth window, as the kit asks: label `quickask`,
  `quickask.html`, 560 by 380, centred, no frame, always on top, not in the taskbar, not resizable,
  hidden. Like the others it is `"create": false`, and the content security policy is the app's one
  policy.
- **Built on first use.** Today `create_windows` (`lib.rs:879-931`) builds every window in the
  config at start. It skips `quickask`, which is built the first time the box is shown. People who
  never use quick ask pay for no extra webview.
- **One window builder.** Every window must get the guards the start-up loop gives today. A window
  built later in some other place would easily miss one. So a new `src-tauri/src/windows.rs` holds
  the only code that builds a webview window. `create_windows` calls it at start, and quick ask calls
  it on first use. It applies:
  - the navigation rule (`navigation::is_allowed`, plus the artifact frame rule only where it
    applies today);
  - pop-ups refused (`on_new_window` answers Deny);
  - the permission answer (`mic_permission::answer`; for `quickask`, every permission is refused);
  - on Windows, the WebView2 switches (`WEBVIEW2_ARGS`, `lib.rs:93-94`, applied at `:909`). They turn off WebView2's own
    crash reporter, among other things. WebView2 also expects every webview that shares the data
    folder to use the same switches.

  The choices per window are a pure function of the label, so tests can check them without a
  window.
- **Its permissions.** `tauri.conf.json:64-68` names the capability files one by one, so `quickask`
  joins that list. The new `src-tauri/capabilities/quickask.json` is for the window `quickask`.
  C15.2a gives it only `core:event:allow-listen` and `core:event:allow-unlisten`; C15.2c adds
  exactly the box's five commands. A channel argument needs no permission of its own: Tauri 2.12.5
  leaves its fetch command out of the permission check and keeps each channel message for the webview
  that owns it (`tauri-2.12.5/src/webview/mod.rs:2080-2083`; `src/ipc/channel.rs`, test
  `queue_entries_are_scoped_to_the_owning_webview`).
- **The window check.** `only_windows(label, &[MAIN_WINDOW, QUICKASK_WINDOW])` sits beside
  `only_main_window` (`commands.rs:41`). `QUICKASK_WINDOW` joins `UNTRACKED_WINDOWS` (`lib.rs:85`).
- **The page.** `quickask.html` and a stub `src/quickask/main.tsx` that freezes the prototype first,
  like every page, and draws an empty root. C15.3 replaces the stub with the real page. The page is
  added to the Vite inputs (`vite.config.ts:32-36`).
- **Show and hide.** `src-tauri/src/quickask.rs` builds the window if needed, centres it, shows and
  focuses it, and sends it `quickask-opened` with the person's include-copied default; it can also
  hide it, or toggle it (hide when it is in front and focused, else show).
- **Docs.** ARCHITECTURE 4 (the fourth window) and 13.2 (its permission set).

#### The shortcut and the settings (C15.2b)

These four commands are for the main window only:

| Command | What it does |
|---|---|
| `quickask_settings()` | Returns `{ shortcut, includeCopied }` |
| `set_quickask_hotkey(combo)` | Saves the shortcut, after the checks below. `None` unregisters it and clears the setting. |
| `set_quickask_include_copied(on)` | Saves the person's default for the switch |
| `quickask_open()` | Shows the box, for Settings' **Test** |

`set_quickask_hotkey` refuses Ctrl+Alt plus a letter (AltGr keyboards type with it, as the Stop
shortcut's comment says, `hotkey.rs:16-18`) and the Stop shortcut's combination. It test-registers a
new combination before saving it, as `set_stop_hotkey` does (`hotkey.rs:128`). A refused or taken
combination is not saved, and its reason comes back.

The settings are `quickAskHotkey` (absent by default) and `quickAskIncludeCopied` (off by default),
in the settings table. At start, a saved shortcut is registered next to the Stop shortcut's
registration (`hotkey::init`, called at `lib.rs:742`). Pressing it toggles the box. The code lives in
`hotkey.rs` and in the setup lines of `lib.rs`, so C15.2b and C15.2c never edit the same Rust file.

#### The box's commands (C15.2c)

These are in the new `src-tauri/src/quickask_cmd.rs`. Each one's first line is the two-window check.

| Command | What it does |
|---|---|
| `quickask_peek()` | Reads the clipboard in Rust and returns its length and its first 200 characters, for the chip |
| `quickask_ask(question, include_copied, on_event) -> { chat_id }` | Refuses an empty question, one over 20,000 characters, and the case of no loaded local model. Reads the clipboard again only when `include_copied` is true: text only, cut at 20,000 characters, put after the question in a fence longer than any run of backticks inside it. Makes a real chat on the loaded model with `startedBy: "quickAsk"` in its tool choices (the field C14.4b adds). Runs the turn with `TurnOptions { tools_off: true, ..Default::default() }` (C10.2). |
| `quickask_stop()` | Stops that turn |
| `quickask_continue(chat_id)` | Refuses a chat whose `startedBy` is not `quickAsk`. Shows and focuses the main window, sends it `open-chat` with the id, and hides the box. |
| `quickask_hide()` | Hides the box |

- **The capability files.** Each command goes in `quickask.json` and in `main.json`: the existing
  test requires every command in `main.json`, and the main window may call them too.
- **The test.** `commands_list_matches_capabilities` (`commands.rs:141-184`) is extended:
  `quickask.json` holds exactly these five commands and the two event permissions; `overlay.json`
  holds none; `indicator.json` holds only `overlay_stop`.
- **Opening the chat.** The main window listens for `open-chat` (`onOpenChat` in `ipc.ts`; the
  listener is added in C15.4) and opens that chat.
- **Logs.** The question and the copied text are never logged.
- **Docs.** SECURITY.md gets a "Quick ask" part (what the window can call, the clipboard rule, tools
  off, the loaded local model only, the answer kept as an ordinary chat). ARCHITECTURE 14 gets the
  new page.

#### The page (C15.3)

`src/quickask/main.tsx` and `src/quickask/QuickAsk.tsx` hold:
- the field;
- the switch, with the chip shown while it is on;
- the answer, drawn by the chat's Markdown renderer, read-only;
- Stop and Continue in chat;
- the no-tools line;
- the no-model state with Open harnessUI.

Each opening starts empty, with the switch set from the person's default. If that default is on, the
chip is filled before anything can be sent. Esc and losing focus (the window's blur event) both call
`quickask_hide`. The page follows the app's theme. The preview gets a quick-ask page
(`e2e/preview/quickask.html`, noted in `e2e/preview/README.md`) so the box can be shot at 560 by 380,
light and dark.

#### Settings → Quick ask (C15.4)

`src/components/settings/QuickAskSettings.tsx` is a page in B15.1's page list, in the basics group
next to General. It has:
- the shortcut field, which records a key combination;
- Test, Off and the hint;
- the default for "Include what I copied", with the line that the copied text is always shown
  before sending;
- the line that quick ask uses the loaded chat model.

A refusal shows its reason. The chat list shows the "Quick ask" mark for `startedBy` `quickAsk`,
next to C14's mark (`Sidebar.tsx:400-406`). The main window's store opens the chat on `open-chat`
(`src/store/app.ts`).

#### Words

The block is `QUICK_ASK`, from the kit's C15 Words table. These are added:

| Key | Words |
|---|---|
| `startsWith` | Starts with: |
| `tooLong` | That's too long for quick ask. Keep it under 20,000 characters. |
| `taken` | Another app uses that shortcut. Choose another. |
| `noAltGr` | That combination types letters on some keyboards. Choose another. |
| `sameAsStop` | That's the Stop shortcut. Choose another. |
| `includeDefault` | Include what I copied, every time |
| `includeDefaultHint` | The copied text is always shown in the box before it is sent. |

### 4.3 The app rules

- **Works offline.** The box uses only the loaded local model.
- **No account and no telemetry.** Nothing new is sent anywhere.
- **Data stays on the computer.** The answer is an ordinary chat. The clipboard text goes only to the
  local model and into that chat, and only when the person switched it on and saw it.
- **Secrets.** The box's window has no access to settings, keys, files or other chats.
- **Recordings.** Not involved.

### 4.4 Decisions

- **OD-30.** Built with its safe default: off until the person chooses a shortcut; the clipboard
  only; "Include what I copied" is off unless the person turns it on, for one question or as their
  own default in Settings; the copied text is always shown before sending; the selected text is never
  read. C15.6 is listed, not built.
- **OD-44.** Built with its safe default: off until used. No shortcut is registered until the person
  chooses one.
- **Defaults of this design** (not ODs):
  - the loaded local model only. The kit fell back to the default chat model; loading a model from a
    shortcut over another app would be slow and would surprise the person, and an endpoint would
    send the question off the computer;
  - the window built on first use;
  - hide when the box loses focus.

### 4.5 Threats and failures

| # | What could go wrong | Answer | Test |
|---|---|---|---|
| Q1 | A page or script in the box's webview calls a main-window command (settings, keys, files, other chats) | The capability file lists only the box's commands, and each main-only command checks the window | `commands_list_matches_capabilities` (extended), `only_main_and_quickask_windows_may_call`; C15.5's sweep |
| Q2 | The box's window gets a plugin permission (opener, dialog, clipboard) | Only the two event permissions | `neither_plugin_is_open_to_the_webview` (extended) |
| Q3 | Copied secrets go to a model without the person knowing | Off unless turned on; the chip shows the text before sending; read in Rust only while on | `the_clipboard_is_read_only_when_asked`; "shows the clipboard chip only when included"; "each opening starts empty" |
| Q4 | A huge clipboard or question | Cut at 20,000 characters; a question over that is refused | `the_clipboard_text_is_cut_at_20000_characters`, `a_question_over_20000_characters_is_refused` |
| Q5 | Copied text tells the model to use tools | Tools are off and none are sent | `a_quick_ask_turn_has_tools_off` |
| Q6 | The question or the copied text ends up in the app's log | Never logged | `a_quick_ask_logs_neither_the_question_nor_the_copied_text` |
| Q7 | The question goes to an endpoint | Only the loaded local model; refused otherwise | `a_quick_ask_uses_only_the_loaded_local_model` |
| Q8 | `quickask_continue` is used to open any chat | Only a chat started by quick ask | `continue_refuses_a_chat_not_started_by_quick_ask` |
| Q9 | A shortcut that breaks typing on AltGr keyboards, or takes the Stop key | Refused | `quickask_refuses_control_alt_k`, `quickask_refuses_the_stop_combo` |
| Q10 | A shortcut that another app holds is saved and silently does nothing | Test-registered before saving | `a_taken_shortcut_is_not_saved` |
| Q11 | A crash with the box open | Nothing is stored except an ordinary chat, written as any chat is | by design |
| Q12 | The window built later misses a guard: the navigation rule, refused pop-ups, refused permissions, or on Windows the WebView2 switches that keep its crash reporter off | One builder for every window, and a source check that no other place builds one | `a_window_built_later_gets_the_same_guards`, `only_one_place_builds_webview_windows` |
| Q13 | The box stays over other apps and catches typing meant for them | It hides when it loses focus | "hides when the box loses focus" |
| Q14 | A default of "include" sends copied text without a look | The default is the person's own choice, and the chip is always filled and shown before sending | "each opening starts empty"; "fills the chip before sending when the default is on" |
| Q15 | An older app version reads the database | Nothing new is stored except `startedBy`, which it ignores | by design |
| Q16 | An attacker on the same network | Nothing listens | by design |

### 4.6 Tests

- **C15.2a:**
  - `commands::tests::capabilities_are_listed_explicitly`: now main, overlay, indicator and quickask;
  - `commands::tests::each_page_of_the_app_freezes_the_prototype_first`: `quickask.html` too;
  - the window-state test (`lib.rs:950`) passes with `quickask` untracked;
  - `neither_plugin_is_open_to_the_webview` (`lib.rs:1007`) reads `quickask.json`;
  - `commands::tests::only_main_and_quickask_windows_may_call` (overlay and indicator refused);
  - `windows::tests::a_window_built_later_gets_the_same_guards`;
  - `windows::tests::only_one_place_builds_webview_windows`;
  - `windows::tests::the_quickask_window_is_not_built_at_start`.
- **C15.2b**, in `hotkey::tests`:
  - `quickask_refuses_control_alt_k`;
  - `quickask_refuses_the_stop_combo`;
  - `quickask_none_unregisters`;
  - `a_taken_shortcut_is_not_saved`;
  - `the_saved_shortcut_is_registered_at_start`;

  plus an `ipc.test.ts` case for each command.
- **C15.2c**, in `quickask_cmd::tests`:
  - `a_quick_ask_turn_has_tools_off`;
  - `the_clipboard_is_read_only_when_asked`;
  - `the_clipboard_text_is_cut_at_20000_characters`;
  - `an_empty_question_is_refused`;
  - `a_question_over_20000_characters_is_refused`;
  - `a_quick_ask_uses_only_the_loaded_local_model`;
  - `continue_refuses_a_chat_not_started_by_quick_ask`;
  - `a_quick_ask_logs_neither_the_question_nor_the_copied_text`;
  - `a_quick_ask_chat_is_marked_in_the_chat_list`;

  and `commands_list_matches_capabilities`, extended.
- **C15.3**, in `QuickAsk.test.tsx`:
  - "Enter sends and Esc hides";
  - "hides when the box loses focus";
  - "shows the clipboard chip only when included";
  - "each opening starts empty";
  - "fills the chip before sending when the default is on";
  - "Continue in chat calls quickask_continue with the chat id";
  - "shows Open harnessUI when no model is ready".
- **C15.4:**
  - `QuickAskSettings.test.tsx`: "Off clears the shortcut", "a refused shortcut shows the reason",
    "Test opens the box", "the include default is off until switched on";
  - `Sidebar.test.tsx`: "marks a chat started by quick ask";
  - B15.1's `sections.test.ts`, with the new page counted.
- **C15.5:** a failing test for each gap it finds, before the fix. It also adds the sweep test that
  C15.1 chooses, and shows that test failing on a scratch copy where `quickask.json` holds one
  main-only permission. The sweep is one of:
  - a mock-runtime test that calls every command in `commands.list` as the `quickask` window, if
    C15.1 finds that the mock runtime enforces the generated capability files;
  - else a source check that each handler's first line is the right window check.

### 4.7 What the planning Mac can't check

- Focus rules when a shortcut shows a window over another app, on Windows and on macOS. C15.1 reads
  them; the owner tries them.
- The real Windows webview's switches.
- Devtools in a debug build of the real window.

### 4.8 Owner-only steps

- Confirm OD-30 and OD-44 as built.
- On the PC:
  1. Choose Alt+Space. In Notepad, copy a paragraph and press Alt+Space. Switch on Include what I
     copied: the chip shows the start of the paragraph. Ask "Summarise this", then press Continue
     in chat.
  2. Ctrl+Alt+K is refused. After a restart the shortcut still works.
- On the Mac:
  1. Option+Space over Safari opens the box.
  2. Esc hides it, and so does clicking on Safari.
  3. The shortcut still works after the main window is minimised.
- The devtools sweep, on the Mac and the PC, after backing up the data folder:
  1. In a debug build, open the quick-ask window's devtools.
  2. Call every command in `commands.list` from there: only the box's five answer.
  3. Copy a made-up text before opening the box. It appears in no request and in no log unless the
     switch was on.

### 4.9 Tasks

| Task | Tier, size | Hours | Depends on | What |
|---|---|---|---|---|
| C15.1 | T4 design | 2.5 | (none) | The design: window building, permissions, the mock-runtime question, focus, hide on blur, Option+Space |
| C15.2a | T3 M | 3 | C15.1, E1.1, C14.4a | The one window builder, the window entry, its capability file, the window check, the page stub, show and hide |
| C15.2b | T3 M | 3 | C15.2a | The shortcut and the include-copied default: four main-window commands, the checks, start-up registration |
| C15.2c | T3 M | 3 | C15.2a, C10.2, C14.4b | The box's five commands, the chat with tools off, the clipboard rule, `open-chat`, SECURITY.md |
| C15.3 | T2 M | 2.5 | C15.2c, C14.6 | The box's page, and its preview page |
| C15.4 | T1 S | 1 | C15.2b, C15.3, C14.5 | Settings → Quick ask, the chat-list mark, preview data, README and CHANGELOG |
| C15.5 | T4 S | 3 | C15.3, C15.4 | The security review on this Mac, with fixes and the sweep test |
| C15.6 | T4 M | 4.5 | C15.5 | Reading the selected text: not built (OD-30) |

- **Chain inside the item:** C15.1 → C15.2a → C15.2c → C15.3 → C15.4 → C15.5, which is
  2.5 + 3 + 3 + 2.5 + 1 + 3 = 15 h.
- **Item time:** 15 × 1.2 = **18.0 h**, under 24, so it is built. C15.6 is left out of the time.
- C15.3 depends on C14.6, and C15.4 on C15.3, because the preview's data, flags and pages
  (`e2e/preview/mock/`, `e2e/preview/README.md`) are one chain of edits across the area.
- C15.2a depends on E1.1 because E1.1 also edits `tauri.conf.json` and `commands.rs`, and on
  C14.4a because both edit the setup code in `lib.rs`.

---

## 5. C16. Edit just the part you select in an artifact

The kit's release was 0.6.0.

### 5.1 What the person gets

- **The bar.** In an artifact's source view, selecting some text shows a small bar under the editor.
  It offers Change this…, Shorter, Simpler, Fix mistakes and Translate to….
- **Change this…** opens a one-line field ("What should change?"). Enter sends.
- **Translate to…** offers the languages the person translated into before, and a field for any
  other language.
- **The message.** Each action sends an ordinary chat message, seen in the chat as if typed. It
  names the artifact, quotes the selected text, and asks the model to change only that part.
- **When the bar says no.** With unsaved edits in the source view, the bar says to save or discard
  them first. When the chat's model can't use tools, the bar says it can't change artifacts. In
  both cases it sends nothing.

### 5.2 How it works

- **The selection.** `SourceEditor` (`src/components/artifacts/SourceEditor.tsx:7`) gets
  `onSelectionChange(range | null)`, fed from its select, key-up and mouse-up events. It sends
  `null` for an empty selection. Today the editor reads the selection only for Tab (`:39-45`).
- **The message builder.** A new pure `src/components/artifacts/selectionEdit.ts`, with
  `selectionEditMessage(artifact, source, range, action)`, builds the kit's message:
  - the artifact's title and id;
  - the selected text, in a fence longer than any run of backticks inside it;
  - the action's instruction;
  - a request for `update_artifact` with `old_text` (`src-tauri/src/tool_catalog.rs:1045-1053`).

  **When the text is there more than once.** `update_artifact` refuses an `old_text` it finds more
  than once (`replace_once`, `src-tauri/src/artifacts/edit.rs:155`, the branch for many matches).
  So when the selected text appears more than once, the message gives the line where the selection
  starts and asks the model to include a little of the text around it in `old_text`. The kit's
  message asked for exactly the quoted text in every case, which would fail here.
- **The bar.** A new `SelectionBar.tsx` sits under the editor in `ArtifactsTab.tsx` (`:565-599`).
  The kit put it "under the selection", but a plain textarea gives no position for a selection.
  - It sends through the chat's normal send, so the message shows like one the person typed.
  - It is disabled, with its reason, when there are unsaved edits, when the model can't use tools
    (the same test the chat uses for its tools state), or while a reply is being written.
  - There is no bar for a selection over 20,000 characters.
- **Translate to….** The menu shows the last 5 languages the person typed, kept in the webview's
  local storage, as the app already keeps small choices there (`OtherApps.tsx:79`, `:98`;
  `theme.ts:7`, `:20`). Each entry is cut at 40 characters; nothing else is stored. Below the menu
  is a free text field.
- **Words.** The editor's hard-coded words ("Save as new version", "Discard changes" and the key
  hint, `ArtifactsTab.tsx:585`, `:593`, `:595-599`) move into the new block.
- **At 720x480** the bar wraps onto two lines under the editor.

**Words.** The block is `ARTIFACT_EDIT`, from the kit's C16 Words table. These are added:

| Key | Words |
|---|---|
| `keysHint` | the existing key hint, moved as it is |
| `message.lineNotUnique` | `(It starts on line ${n}. The same text appears elsewhere too, so put a little of the text around it in old_text.)` |
| `translatePlaceholder` | Another language |
| `tooLong` | Select less text to change it this way. |
| `busy` | Wait for the reply to finish. |

### 5.3 The app rules

The message goes to the chat's own model, as any message does. The languages list stays in the
webview's local storage on this computer. Nothing else changes.

### 5.4 Decisions

There is no OD. The defaults: the bar is under the editor; 5 languages are remembered; nothing is
sent for a selection over 20,000 characters.

### 5.5 Threats and failures

| # | What could go wrong | Answer | Test |
|---|---|---|---|
| E1 | Selected text that holds a fence breaks out of the quote and reads as instructions | A fence longer than any run of backticks inside | "uses a longer fence than any backticks inside" |
| E2 | The text is there twice, so the edit fails or changes the wrong place | The line, and a request for more context in `old_text`; `update_artifact` refuses an ambiguous match | "adds the line only when the text is not unique" |
| E3 | Unsaved edits are lost or conflict | The bar is disabled until they are saved or discarded | "is disabled with unsaved changes" |
| E4 | The languages list grows or keeps other text | 5 entries of at most 40 characters | "Translate to offers the languages used before and sends the one typed" |
| E5 | An older app version | Nothing new is stored in the database | by design |

### 5.6 Tests

- `selectionEdit.test.ts`:
  - "quotes the selection and names the artifact";
  - "adds the line only when the text is not unique";
  - "uses a longer fence than any backticks inside";
  - "each quick action has its own instruction".
- `SourceEditor.test.tsx`: "reports the selection and null when it is empty".
- `SelectionBar.test.tsx`:
  - "is disabled with unsaved changes";
  - "is disabled when the model can't use tools";
  - "Enter in Change this sends";
  - "Translate to offers the languages used before and sends the one typed".

### 5.7 What the planning Mac can't check

The bar in the Windows webview, and a real model's edit.

### 5.8 Owner-only steps

1. On the PC: in a Markdown artifact, select one sentence and press Shorter. The new version
   changes only that sentence. Then select a heading and press Shorter.
2. On the Mac: select a text that appears twice in an artifact and press Fix mistakes. The message
   names the line, and the right place changes.

### 5.9 Tasks

| Task | Tier, size | Hours | Depends on | What |
|---|---|---|---|---|
| C16.1 | T2 M | 2.5 | B21.2, C18.4 | Selection, message builder, bar, Translate to…, words, preview, screenshots, CHANGELOG and README |

- **Chain inside the item:** C16.1 alone, 2.5 h.
- **Item time:** 2.5 × 1.2 = **3.0 h**, so it is built.
- C16.1 depends on B21.2 because both edit `ArtifactsTab.tsx`, and on C18.4 through the preview
  data chain.

---

## 6. C17. "How the model answers", in plain words

The kit's release was 0.6.0.

### 6.1 What the person gets

- **The group.** A local model's "Settings for this model" gets a "How it answers" group:
  - a slider from Precise to Creative (temperature 0.0 to 1.5, in steps of 0.1);
  - Avoid repeating, a switch;
  - Reset.
- **The lines under the slider.**
  - Without a choice, the slider stands at the value in use and says where it comes from: Model
    check's profile when it set one, else the model's own default while that model is loaded.
  - When neither is known, a line says the model's own default is used.
  - "Recommended by the model's maker: 0.6" shows whenever the catalog has a value, so the person
    can move the slider there.
- **When it applies.** A change applies to the next reply without restarting the model. Reset
  clears the choice, and the profile's or the model's own value applies again.
- **Endpoint models** are not changed by this item.

### 6.2 How it works

**C17.1a: the setting and the request.**
- **Where it is stored.** `ModelLoadSettings` (`load_settings.rs:188-205`) gets
  `sampling: SamplingChoice { temperature: Option<f32>, avoid_repeating: Option<bool> }`. It is
  left out of the JSON when empty, like `fine`, and only a model's own settings carry it.
  - It is not a launch setting: it stays out of `same_launch` (`:642`) and never makes
    `olderSettingsLoaded` true.
  - `ModelLoadSettings` derives `Eq` (`:186`), so the temperature is kept as tenths in an integer
    and converted at the edges, unless nothing needs `Eq`.
- **The request.** `sampling_for(state, path)` is read on every request, like `thinking_for`
  (`:889-902`). For a local model's turn:
  - The person's temperature is written into the turn's request template before the tested
    profile is applied (`turns.rs:1829`). The profile fills only a temperature the template does
    not already have (`evals/profile.rs:182-210`), so the person's value wins with no change to
    `profile.rs`.
  - Without a choice, the profile applies as today; without a profile, no temperature is sent.
  - Avoid repeating adds `repeat_penalty` to the template's `extra` (`crates/agent/src/types.rs:441`):
    1.1 when on, 1.0 when off, nothing when untouched. Local models only.
- **The model's own default.** `props.rs` reads `default_generation_settings.params.temperature`
  and `repeat_penalty` (`crates/runtime/src/llama/props.rs:76-79`; the fixture holds 0.8 and 1.0).
  `Props` derives `Eq` (`:38`), so the values are kept as hundredths in integers, unless nothing
  needs `Eq`.
- **The settings panel's data.** `ModelLoadInfo` (`load_settings.rs:584-620`, filled by
  `model_load_info`, `src-tauri/src/models_cmd.rs:259`) gets two fields:
  - `recommended`: the kit's `{ temperature, from: "maker" | "model" }`. The maker's value comes from
    the catalog entry, matched to the installed file as `hub/compare.rs:279-300` already matches
    them. The model's value comes from `/props`, only while that file is loaded.
  - `inEffect`: `{ temperature, from: "profile" | "model" } | null`, the value used when nothing is
    chosen.

**Why the maker's value is shown and not sent.** The kit sent the catalog's temperature by default.
This plan does not:
- the catalog can be refreshed from the network, so a value sent by default would change how every
  chat with that model answers after a refresh, with nothing on screen saying so;
- it would also override the model file's own default without the person asking.

Showing it as advice keeps the person's choice and Model check's profile as the only things that
change the temperature, as ARCHITECTURE 13.14 says of profiles.

**C17.1b: the screen.** The group goes under "How long it may think" in `ModelSettings.tsx`, for
local models only, and saves through the existing per-model settings call.
- **The slider** stands at the choice; else at `inEffect`; else at the maker's value, or 0.8 without
  one, with the "not set" line. The slider's words say "Precise" and "Creative" at its ends.
- **The lines under it.** The kit's `fromMaker` line shows whenever the maker's value is known. With
  no choice, the in-use line says where the value in use comes from: `fromProfile` for Model check's
  profile, the kit's `fromModel` for the model file's own default.
- **At 720x480** the slider is full width, with its end words under it.
- **Docs.** CHANGELOG Added; ARCHITECTURE 7.6 (the choice is read per request, like the thinking
  limit); README's model settings bullet (`README.md:17`).

**C17.2: the catalog's values.** For each chat model in `catalog/models.json`, the maker's
recommended temperature goes into `sampling`, from the model card. When a card gives none, the map
stays empty. The pull request lists each value and its source line.
- **Temperature only.** The kit also asked for a repeat penalty "when given". It is not copied:
  nothing reads a catalog repeat penalty (only the person's switch sends one, and the screen shows
  no recommended repeat penalty), so the value would be data nobody uses.
- **The doc comment.** The comment on the catalog's `sampling` map (`crates/models/src/catalog.rs:195`)
  says the values are "sent with each request". It is corrected to "shown as the maker's
  recommendation, never sent".
- **No sequence change.** The `"sequence"` field is left alone: F3.4 raises it once for 0.5.0
  (OD-20).
- **Rebasing.** F3.4, C7.2 and C1.11 also edit `catalog/models.json`; whichever lands second
  rebases onto the other. The owner signs the catalog once, after all of them (F3).

**Words.** The block is `ANSWER_STYLE`, from the kit's C17 Words table. These are added:

| Key | Words |
|---|---|
| `fromProfile` | `Set by Model check: ${v}` |
| `notSet` | Not set: the model's own default is used. |

### 6.3 The app rules

Nothing is sent anywhere new. The choice is stored in the per-model settings on this computer.
The catalog values arrive with the signed catalog, as today.

### 6.4 Decisions

- **OD-20.** Only touched: F3.4 raises the sequence; C17.2 does not.
- **Defaults of this design:** the maker's value is shown, never sent; Avoid repeating is 1.1 when
  on; endpoint models are not changed.

### 6.5 Threats and failures

| # | What could go wrong | Answer | Test |
|---|---|---|---|
| A1 | The choice silently loses to a Model check profile | The choice is set before the profile, and the profile never replaces a temperature that is already set | `a_temperature_set_here_wins_over_the_profile` |
| A2 | Reset leaves the old value in force | Reset clears the choice; the profile applies again | `a_temperature_reset_lets_the_profile_apply` |
| A3 | A catalog refresh changes answers without the person knowing | The maker's value is never sent | `the_makers_value_is_shown_but_not_sent` |
| A4 | A sampling change reloads the model | It stays out of `same_launch` | `a_sampling_change_needs_no_restart` |
| A5 | The repeat penalty reaches an endpoint that refuses it | Local models only | `avoid_repeating_adds_repeat_penalty_for_local_models_only` |
| A6 | An older app version reads the settings | An unknown key is ignored, and the key is absent when empty | `sampling_is_left_out_of_the_json_when_default` |

### 6.6 Tests

- **C17.1a:**
  - `load_settings::tests::sampling_is_left_out_of_the_json_when_default`;
  - `load_settings::tests::sampling_round_trips`;
  - `load_settings::tests::a_sampling_change_needs_no_restart`;
  - `load_settings::tests::the_recommended_value_names_the_maker_first`;
  - `load_settings::tests::in_effect_is_the_profile_then_the_models_default`;
  - `turns::tests::a_temperature_set_here_wins_over_the_profile`;
  - `turns::tests::a_temperature_reset_lets_the_profile_apply`;
  - `turns::tests::the_makers_value_is_shown_but_not_sent`;
  - `turns::tests::avoid_repeating_adds_repeat_penalty_for_local_models_only`;
  - `llama::props::tests::reads_default_generation_params`.
- **C17.1b**, in `ModelSettings.test.tsx`:
  - "shows the maker's recommended value and starts the slider at the value in use";
  - "says the default is used when nothing is known";
  - "Reset clears the choice";
  - "shows no answer group for an endpoint model".
- **C17.2:** `catalog::tests::every_recommended_temperature_is_between_0_and_1_5` (it reads the real
  catalog: at least one chat model has a value, and every `sampling` map holds only `temperature`).

### 6.7 What the planning Mac can't check

How Precise and Creative feel with real models on the PC.

### 6.8 Owner-only steps

1. On the PC: set a local model to Precise and ask the same question twice with Regenerate: the
   answers are nearly the same. Set Creative: they differ.
2. On the PC: Reset brings the slider back to the value in use.
3. On the Mac: Avoid repeating stops a small model from repeating a line.
4. Sign the catalog once, after F3.4 and C7.2 (F3).

### 6.9 Tasks

| Task | Tier, size | Hours | Depends on | What |
|---|---|---|---|---|
| C17.1a | T2 M | 2.5 | D1.1, A3.1, A7.1 | The setting, the request, `/props`, the settings panel's data |
| C17.1b | T2 S | 1.5 | C17.1a | The group in the settings, words, preview, screenshots, CHANGELOG, ARCHITECTURE 7.6, README |
| C17.2 | T1 S | 1 | C17.1a, F3.3 | The makers' temperatures in the catalog |

- **Chain inside the item:** C17.1a → C17.1b, which is 2.5 + 1.5 = 4 h.
- **Item time:** 4 × 1.2 = **4.8 h**, so it is built.
- The outside dependencies share files: D1.1 (`load_settings.rs`), A3.1 and A7.1 (`turns.rs`), and
  F3.3 (`catalog.rs`).

---

## 7. C18. The thinking level in the chat, and how long it thought

The kit's release was 0.6.0.

### 7.1 What the person gets

- **The menu.** The header's Thinking switch becomes a button, "Thinking: Medium", that opens a
  small menu: Off, Short, Medium, Long and Model's setting. The current one is ticked.
- **Per chat.** The choice is kept per chat and wins over the model's own setting in that chat.
  Model's setting goes back to what the model's settings say.
- **Endpoints.** An endpoint model that accepts a level gets it in the form it takes. One that
  doesn't is sent nothing new, without an error. The CHANGELOG names which.
- **How long it thought.** A finished reply's folded thinking reads "Thought for 12 seconds" ("for a
  moment" under one second, "2 min 5 s" from a minute up). Older replies keep "Thinking".

### 7.2 How it works

**C18.2: the schema step.** This is the next free step at the end of `MIGRATIONS` at build time:

```sql
ALTER TABLE messages ADD COLUMN thinking_ms INTEGER CHECK (thinking_ms IS NULL OR thinking_ms >= 0);
```

The store's message and message-update types, and every query that reads messages in `chats.rs`,
gain `thinking_ms`. ARCHITECTURE 12 gets a line for the column.

**C18.1a: the chat's level.**
- **The data.** `ChatTools` (`turns.rs:199-218`) gets `thinking_level: Option<ThinkingLimit>`. It
  holds only Short, Medium or Long (`crates/agent/src/thinking.rs:10-57`) and is left out when
  empty.
- **The command.** `set_chat_thinking_level(window, chat_id, level)` goes in `mcp_cmd.rs` beside
  `set_chat_thinking` (`:1764-1771`, which stays for its other callers). Its first line is the
  main-window check. The level is `"off" | "short" | "medium" | "long" | null`:

  | Level | Thinking off | Chosen | Level kept |
  |---|---|---|---|
  | `off` | on | yes | none |
  | `short`, `medium`, `long` | off | yes | that level |
  | `null` (Model's setting) | off | no | none |

  The kit kept Off on the old command; one command for the whole menu is simpler, and `null` must
  clear Off too.
- **The turn.** The turn's thinking limit is the chat's level for every model, local or endpoint.
  Without one, a local model gets `thinking_for` as today (`turns.rs:1824-1828`) and an endpoint
  gets no limit.
- **The chat DTO.** It gets `thinkingLevel`, filled in `chat_dto` (`chat.rs:262-280`). The header
  shows Off when thinking is off, the level when one is set, else Model's setting.
- **All places.** The command goes in every place on the list.

**C18.1b: the header menu.** The toggle (`ChatView.tsx:521-524`, `:678`) becomes a button
"Thinking: <level>" that opens the app's dropdown menu, inside B1's and B2's header layout. For a
Claude model whose thinking cannot stop (`endpointThinkingLow`), Off reads as the kit's low word.
The tests that check the old words (`ChatView.cloud.test.tsx:77-79`, `scripted_agent.py:6735`,
`:6961-6963`) move to the new words and keep every check, the width checks included.

**C18.1c: the level on endpoint requests.** `ChatRequest` (`crates/agent/src/types.rs:418-446`) gets
a level that is never serialized. The runner copies the turn's level into it when the model can
think, thinking is on, and a level is set. Each kind then turns it into what it takes:

| Endpoint kind | What a level becomes | Today |
|---|---|---|
| The app's llama-server | `reasoning_budget_tokens` = the level's tokens, at most half the output limit, at least 128 (`limit_thinking`, `runner.rs:832-846`) | the same, from the model's setting only |
| Claude, models with adaptive thinking (4.6 and later) | thinking stays adaptive; `output_config.effort` = low, medium or high | adaptive, with effort low only when thinking cannot stop (`anthropic/request.rs:67-75`, `:141-144`) |
| Claude, models with a thinking budget (before 4.6) | `budget_tokens` = 1,024, 4,096 or 16,384, within [1,024, `max_tokens` − 1], under today's conditions for sending a budget (`anthropic/request.rs:235-265`) | half of `max_tokens` |
| OpenAI reasoning models (`openai_reasoning_model`, `cloud.rs:403-412`, made `pub(crate)`) | `reasoning_effort` = low, medium or high (already allowed, `cloud.rs:315`) | nothing |
| Ollama | `reasoning_effort` = low, medium or high (Ollama already takes this field: `runner.rs:2159-2177` sends `none` to switch thinking off) | nothing |
| abliteration.ai | `reasoning_effort` = low, medium or high (already allowed, `cloud.rs:363`) | nothing |
| OpenRouter, LM Studio, vLLM, other servers | nothing | nothing |

- **No level, or Model's setting**, sends exactly today's body.
- **A refusal.** `output_config` is one of the fields dropped and retried when Claude refuses one
  (`anthropic/request.rs:21-28`); the Chat Completions kinds have the same drop-and-retry
  (`cloud.rs:508`, `:574`, `:618`).
- **A mismatch with the kit.** The kit's two forms ("`reasoning_effort`, or a thinking budget") do
  not fit Claude 4.6 and later, which take an effort instead: the newest Claude models refuse a
  `budget_tokens`.

**C18.3: how long it thought.**
- **The measure.** The turn notes, for each assistant message, when its first reasoning piece and
  its first answer piece arrived. It stores the gap in milliseconds when the message is saved. A
  message with no answer piece is measured to the end of its reasoning; one stopped while thinking
  is measured to the stop; no reasoning leaves NULL.
- **The data.** The message DTO gets `thinkingMs`, filled in `message_dto` (`chat.rs:282-292`).
- **The screen.** `MessageItem.tsx` (`:428-439`) shows the kit's `thoughtFor` words when it is set,
  and "Thinking" when it is null.

**C18.4: words and docs.**
- **Words.** The remaining hard-coded Thinking words in `MessageItem.tsx` and the header move to the
  block.
- **Preview.** Replies with 12,000 ms, 400 ms, 125,000 ms and none, and a chat at Medium.
- **CHANGELOG.** Added, plus a Known limits line that names the endpoint kinds that ignore the level.
- **ARCHITECTURE.** The Reasoning part of 8.2 (`ARCHITECTURE.md:650`), the Claude part of 7
  (`:475`), and the header line of 14 (`:1520`, which says the switch reads "Thinking on" or "off").
- **README.** A short bullet: README has no thinking bullet today, and `README.md:17` names only the
  per-model setting.

**Words.** The block is `THINKING_HEADER`, from the kit's C18 Words table. Nothing is added.

### 7.3 The app rules

Nothing new is sent anywhere. An endpoint gets one more field it already understands. The thinking
time is stored with the message, on this computer.

### 7.4 Decisions

There is no OD. The defaults:
- a level only where the endpoint takes one;
- Claude 4.6 and later get an effort;
- Model's setting clears Off.

### 7.5 Threats and failures

| # | What could go wrong | Answer | Test |
|---|---|---|---|
| T1 | A crash halfway through the schema step | Its own transaction, and A1.1's copy | `upgrade_adds_thinking_ms_as_null` |
| T2 | An older app version opens the database | It refuses a newer database, as today. Before that, the column is nullable, and an older version ignores the level in the tool choices. | the newer-database test, on `MIGRATIONS.len()` |
| T3 | A webview sets a level for another window's chat | Main window only | `set_chat_thinking_level_refuses_other_windows` |
| T4 | Model's setting leaves the chat stuck on Off | `null` clears Off and the choice | `model_setting_clears_off_and_the_choice` |
| T5 | A wrong time from a clock change | Measured with a monotonic clock | `thinking_time_is_from_first_reasoning_to_first_answer_delta` (fake clock) |
| T6 | An endpoint refuses the new field | Only kinds that take it are sent one; refused fields are dropped and retried | `an_unsupported_kind_sends_no_thinking_field` |
| T7 | Model's setting changes what is sent today | No level means today's body | `model_setting_sends_what_is_sent_today` |

### 7.6 Tests

- **C18.2:** `store::schema::tests::upgrade_adds_thinking_ms_as_null` (a database at the step before,
  found by position, holding chats and messages; every row kept, NULL for all, `user_version` equal
  to `MIGRATIONS.len()`), and `store::chats::tests::update_message_stores_thinking_ms`.
- **C18.1a:**
  - `turns::tests::a_chat_level_wins_over_the_model_setting`;
  - `turns::tests::the_model_setting_applies_when_the_chat_has_none`;
  - `turns::tests::an_endpoint_chat_gets_its_level`;
  - `mcp_cmd::tests::set_chat_thinking_level_turns_thinking_on`;
  - `mcp_cmd::tests::model_setting_clears_off_and_the_choice`;
  - `mcp_cmd::tests::set_chat_thinking_level_refuses_other_windows`;
  - the `ipc.test.ts` case.
- **C18.1b:**
  - `ChatView.test.tsx`: "the Thinking menu ticks the chat's level and calls set_chat_thinking_level";
  - the moved checks in `ChatView.cloud.test.tsx` and `scripted_agent.py`.
- **C18.1c:**
  - `crates/agent/tests/turn_loop.rs`: `a_level_maps_to_reasoning_effort` (OpenAI reasoning model,
    Ollama, abliteration.ai), `an_unsupported_kind_sends_no_thinking_field` (OpenRouter, LM Studio,
    vLLM, other), `model_setting_sends_what_is_sent_today`;
  - `crates/agent/src/anthropic/tests.rs`: `a_level_maps_to_a_thinking_budget`,
    `an_adaptive_claude_model_gets_an_effort`.
- **C18.3:**
  - `turns::tests::thinking_time_is_from_first_reasoning_to_first_answer_delta`;
  - `MessageItem.test.tsx`: "says Thought for 12 seconds", "says Thought for a moment under one
    second", "says Thought for 2 min 5 s from a minute up", "keeps Thinking for an old reply".
- **C18.4:** `words.test.ts`, with a case for the block's keys.

### 7.7 What the planning Mac can't check

- A large local thinking model's times on the PC.
- Real endpoints' answers to a level.

### 7.8 Owner-only steps

1. On the PC: a local thinking model (Qwen3.5). Set Long in one chat and Short in another, ask the
   same hard question, and compare the "Thought for" times.
2. On the PC: the menu keeps its words at 1200, 1024 and 720 wide.
3. On the Mac: an endpoint model with reasoning, set to Medium: the reply works.
4. On the PC, after installing the build: `app.db.before-<version>` is next to `app.db`, and the
   number of chats is unchanged.

### 7.9 Tasks

| Task | Tier, size | Hours | Depends on | What |
|---|---|---|---|---|
| C18.2 | T4 S | 3 | A1.1 | The schema step and the store's message field |
| C18.1a | T2 M | 2.5 | C17.1a, A7.1 | The chat's level, the command, the turn's limit, the chat DTO |
| C18.1b | T2 S | 1.5 | C18.1a, B1.1, B2.1 | The header menu |
| C18.1c | T2 M | 2.5 | C18.1a | The level on endpoint requests, per kind |
| C18.3 | T2 M | 2.5 | C18.2, C18.1a, A3.2, A5, B3.3 | Measuring, storing and showing the thinking time |
| C18.4 | T1 S | 1 | C18.3, C18.1b, C18.1c, C17.1b | Words, preview, screenshots, CHANGELOG, ARCHITECTURE, README |

- **Chain inside the item:** C18.2 → C18.3 → C18.4, which is 3 + 2.5 + 1 = 6.5 h. The other paths
  are 6 h (C18.1a → C18.3 → C18.4, and C18.1a → C18.1c → C18.4) and 5 h (C18.1a → C18.1b → C18.4).
- **Item time:** 6.5 × 1.2 = **7.8 h**, so it is built.
- C18.1a's old version was split, so the endpoint work (C18.1c) is reviewed on its own.

---

## 8. C19. Sign in to hosted MCP servers (the full version)

The kit's release was Later, and only after the owner's yes. C19.1 (the stopgap note) is already in
0.5.0 ([design.md, C19.1](../design.md#c191-hosted-mcp-servers-that-need-sign-in-the-stopgap)).
C19.2 to C19.5 are planned here and wait for the owner's yes on OD-12: ask before starting.

### 8.1 What the person gets

- **Needs sign-in.** In Settings → MCP servers, a hosted server that demands a sign-in shows "Needs
  sign-in" with **Sign in**.
- **Signing in.** Pressing Sign in first names the host where the person will sign in. Then the
  system browser opens on the service's sign-in page.
- **Signed in.** After the person signs in, the browser shows a short page saying they can close
  the tab. The server starts and shows "Signed in", with **Sign out**.
- **Waiting.** While waiting, the row says to finish signing in in the browser, with **Cancel**. After
  5 minutes the sign-in gives up.
- **Renewal.** The sign-in stays in the system keychain and is renewed before it runs out. When
  renewal fails, the row shows "Needs sign-in" again.
- **Sign out** forgets the sign-in on this computer. When the service offers it, Sign out also asks
  the service to cancel it. Deleting the server does the same.

### 8.2 How it works

**The library.** rmcp's `auth` feature is turned on (`Cargo.toml:89` has none today). It is a
dependency change, so the builder says why, runs `cargo deny check`, and runs
`python scripts/notices.py`, which updates `THIRD-PARTY-NOTICES.md`. rmcp 3.9.0 provides:
- discovery from the server's 401 answer and the authorization server's metadata;
- dynamic client registration (`register_client`, `auth.rs:1936`);
- PKCE and the sign-in address (`get_authorization_url`, `:2054`);
- the code exchange (`exchange_code_for_token`, `:2356`) and refresh (`refresh_token`, `:2528`);
- places for a token store and a state store (`CredentialStore`, `:349`; `StateStore`, `:517`).

C19.2 confirms each against the needs below. A missing piece would be hand-written in
`crates/mcp-host/src/oauth.rs`, and C19.2 would size the item again before anything starts (see
8.9).

**The web client is the app's, always.** rmcp makes its own web client unless it is given one. This
plan always gives it one:
- **The client.** A small type in `crates/mcp-host` implements rmcp's `OAuthHttpClient`
  (`auth.rs:104-107`) over `crates/net` (E6.1), honouring each request's redirect rule as the trait
  requires. It follows the pattern E6.2d sets for the MCP connection itself: a type in
  `crates/mcp-host` that implements rmcp's web-client trait over `net`.
- **Only one way in.** The `AuthorizationManager` is built only with `new_with_oauth_http_client`
  (`:1549`). So discovery, registration, the code exchange, refresh and revocation all go through
  the app's client.
- **A reason for each contact.** Contacts with an authorization server get a new reason in
  `crates/net` (for example `Reason::McpSignIn`). The reason has its ARCHITECTURE 13.6 row and its
  `NETWORK_CONTACTS.reason` word (E6.4), or E6.1's `every_row_of_architecture_13_6_has_a_reason`
  fails.
- **The proof.** E6.3's `scripts/check-net.sh` shows that no other web client exists. rmcp's own
  client, or `library_parts()` used outside `crates/mcp-host`, fails it.

**Addresses.** With its own client, rmcp checks only the host names of discovered addresses
(`:1545-1547`); its own address filter belongs to the client it would have made (`new`, `:1511`).
So the app's client gets that rule through `crates/net`'s `dns_resolver`: an authorization server
named by discovered metadata may resolve to a loopback, private or link-local address only when the
MCP server's own address is of the same class (link-local: never).
- **With a system proxy.** The proxy, not the app, resolves the name, so the rule cannot see the
  address. C19.2 settles this. The safe default: sign-in requests use exactly the proxy rule of the
  MCP server's own connection (E6.2d), and the address rule applies whenever the app itself
  resolves the name.

**The rest of the sign-in (C19.3a):**
- **https only.** Every discovered address must be https: the metadata, the registration, the
  token, the revocation and the sign-in page addresses.
- **The keychain entry.** One JSON entry, `mcp.oauth:<server id>`, is written through the store's
  `SecretStore` (`crates/store/src/secrets.rs:61-79`). It holds:
  - the client id, and the client secret if there is one;
  - the access token, the refresh token and the expiry;
  - the token endpoint, and the revocation endpoint if the server offers one (read from the
    metadata's extra fields, which rmcp keeps: `auth.rs:745-757`);
  - the resource, and the authorization server's host.

  The state store stays in memory.
- **The listener.** It binds `127.0.0.1` on a random port and answers only `/callback`. A request
  with a wrong or missing state gets a plain error page and changes nothing. The first request with
  the right state gets the fixed page, and then the listener closes. It gives up after 5 minutes.
  Each connection has a 10-second read limit and an 8 KB limit on the request.
- **The browser.** Rust opens it (the opener plugin), only for an https address on the server's own
  authorization server, as found by discovery. Before that, the person sees that host's name.
- **The code exchange** sends the `resource` parameter, so the token is bound to the server's
  address.
- **Logs.** Tokens, codes, states and verifiers are never logged.
- **Tests.** They reach the flow through a fake `OAuthHttpClient`, which rmcp accepts like any other,
  so no test needs an https server. The listener tests use a real loopback socket. The net-backed
  client gets its own tests for the redirect rule and the reason. C19.2 confirms this seam.

**Using the sign-in (C19.3b):**
- **Where the token goes.** The connection sends the bearer token only to the server's own address,
  the resource it was issued for.
- **Renewal.** It renews shortly before expiry. On a 401 it renews once; if that fails, the server
  shows "Needs sign-in". `AuthRequired` (`crates/mcp-host/src/connection.rs:461`, `host.rs:999`,
  `error.rs:118-122`) becomes that state.
- **Sign out** does these steps in order:
  1. Read the entry.
  2. Delete it from the keychain. A failure later can never leave the token behind.
  3. When a revocation address was stored, send it an RFC 7009 revocation request: the refresh token
     if there is one, else the access token, with the client's id (and secret, if it has one).

  The revocation request goes through the same client, over https, only to the authorization
  server's own host. It waits at most 10 seconds and is best effort: a failure is logged without the
  token, and the person is signed out either way. rmcp has no revocation call, so this small request
  is the app's own.
- **Deleting a server** signs it out first.
- **The commands.** `mcp_sign_in(server_id)`, `mcp_cancel_sign_in(server_id)` and
  `mcp_sign_out(server_id)`, main window only, each in every place. The `mcp-sign-in` event carries
  only the server, the state (waiting, signed in, failed, cancelled, timed out) and the sign-in host:
  never a token or a code.
- **Docs.**
  - ARCHITECTURE: D16 (`ARCHITECTURE.md:95`) rewritten now that the owner said yes, and the MCP
    section 9.
  - SECURITY.md: a "Signing in to MCP servers" part: where tokens live, the loopback catch, https
    only, revocation, and what a malicious server's metadata cannot do.
  - `docs/mcp-guide.md`: sign-in replaces the stopgap where it applies.

**The screens (C19.4).**
- **The row.** `McpSettings.tsx` shows Needs sign-in with Sign in; the host line, then waiting
  with Cancel; Signed in with Sign out; and the failed and timed-out words.
- **Words.** The row's hard-coded status words (`src/components/McpSettings.tsx:21-32`) move into
  the block.
- **Preview.** Data for each state, after E10.2's MCP data.
- **At 720x480** the row's buttons wrap under the server's name.

**Words.** The block is `MCP_SIGN_IN`, from the kit's C19 Words table (the callback page stays a
Rust constant). These are added:

| Key | Words |
|---|---|
| `signInAt` | `You'll sign in at ${host} in your browser.` |
| `timedOut` | Sign-in took longer than 5 minutes and was stopped. Try again. |
| `NETWORK_CONTACTS.reason` entry | Signing in to an MCP server |

### 8.3 The app rules

- **Works offline.** Local and static-token servers work as today. A hosted server needs the
  network, as it does today.
- **No account.** harnessUI asks for none. The person signs in to a service they chose, in their own
  browser.
- **No telemetry.** Nothing new is reported anywhere.
- **Data stays on the computer.** The only new contacts go to the authorization server of a server
  the person added, and each is logged with its reason.
- **Secrets in the keychain.** Tokens live only in the keychain, never in a file, the webview, the
  logs or the audit log.

### 8.4 Decisions

- **OD-12.** The plan builds the full sign-in only after the owner's yes; ask before starting. The
  safe default is the stopgap note (C19.1, already in 0.5.0).
- **Defaults of this design** (not ODs):
  - https only;
  - the address rule above;
  - the proxy default above;
  - revocation as best effort;
  - the 5-minute limit.

### 8.5 Threats and failures

| # | What could go wrong | Answer | Test |
|---|---|---|---|
| M1 | A malicious server's metadata names an authorization server on another scheme | https only | `discovery_refuses_an_authorization_server_on_another_scheme` |
| M2 | A stolen or forged callback | The state must match. Loopback only. One request is accepted, then the listener closes. | `state_mismatch_is_refused`, `the_listener_takes_one_request_and_closes`, `the_listener_binds_loopback_only` |
| M3 | Tokens leak to logs, the webview or a file | Keychain only; nothing is logged; the event carries no secret | `tokens_go_to_the_keychain_only` (captured logs too), `the_sign_in_event_carries_no_token_or_code` |
| M4 | A token is sent to another host | Sent only to the resource it was issued for | `a_token_is_sent_only_to_its_own_server` |
| M5 | Renewal loops, or a revoked token keeps failing | One renewal on a 401, then "Needs sign-in" | `a_401_refreshes_once` |
| M6 | A sign-in left half done | Cancel, or 5 minutes, stores nothing | `a_cancelled_sign_in_stores_nothing`, `listener_gives_up_after_five_minutes` (paused clock) |
| M7 | The browser is sent to an address the server chose | Only an https address on the server's own authorization server | `the_browser_opens_only_for_the_servers_own_https_authorization_server` (fake opener) |
| M8 | A web client outside `crates/net` | The injected client is mandatory; E6.3's check fails on any other | E6.3's check; `the_manager_is_built_only_with_the_apps_client` (source check) |
| M9 | Discovery points to a private address (a router page) for a public server | The resolver refuses unless the server's own address is of the same class | `discovery_refuses_an_authorization_server_on_a_private_address_for_a_public_server` |
| M10 | Revocation fails or hangs, and the person thinks they are not signed out | The entry is deleted first; 10-second limit; best effort | `sign_out_deletes_the_entry_even_when_revocation_fails` |
| M11 | Revocation is sent to a host the metadata chose | Only the authorization server's own https host | `revocation_goes_only_to_the_authorization_servers_own_https_host` |
| M12 | The listener stays open after the sign-in | It closes after the first matching request, on Cancel, or after 5 minutes | `the_listener_takes_one_request_and_closes`, `listener_gives_up_after_five_minutes` |
| M13 | A system proxy hides the address | C19.2's proxy rule; SECURITY.md says what holds | per C19.2 |
| M14 | Deleting a server leaves its tokens | Deleting signs out first | `deleting_a_server_deletes_its_sign_in` |
| M15 | An older app version | It ignores the keychain entry and shows the stopgap words | by design |
| M16 | An attacker on the same network | The listener is loopback only; everything else is https | `the_listener_binds_loopback_only` |

### 8.6 Tests

- **C19.3a**, in `crates/mcp-host`:
  - `discovery_refuses_an_authorization_server_on_another_scheme`;
  - `discovery_refuses_an_authorization_server_on_a_private_address_for_a_public_server`;
  - `state_mismatch_is_refused`;
  - `the_listener_takes_one_request_and_closes`;
  - `the_listener_binds_loopback_only`;
  - `listener_gives_up_after_five_minutes` (Tokio's paused clock);
  - `the_browser_opens_only_for_the_servers_own_https_authorization_server`;
  - `tokens_go_to_the_keychain_only` (with `SecretStore::with_credential_store`, `secrets.rs:563`);
  - `a_cancelled_sign_in_stores_nothing`;
  - `the_manager_is_built_only_with_the_apps_client`;
  - E6.1's `every_row_of_architecture_13_6_has_a_reason`, with the new row.
- **C19.3b:**
  - `a_401_refreshes_once`;
  - `a_token_is_sent_only_to_its_own_server`;
  - `sign_out_asks_the_service_to_revoke_when_it_offers_it`;
  - `sign_out_deletes_the_entry_even_when_revocation_fails`;
  - `a_server_without_revocation_is_only_forgotten`;
  - `revocation_goes_only_to_the_authorization_servers_own_https_host`;
  - `deleting_a_server_deletes_its_sign_in`;
  - `the_sign_in_event_carries_no_token_or_code`;
  - the `ipc.test.ts` cases.
- **C19.4**, in `McpSettings.test.tsx`:
  - "shows Sign in for a server that needs it";
  - "names the sign-in host before the browser opens";
  - "shows Signed in and Sign out after success";
  - "Cancel stops a waiting sign-in".
- **C19.5:** a failing test for each gap it finds, before the fix.

### 8.7 What the planning Mac can't check

- A real service's sign-in, its renewal and its revocation.
- Windows Credential Manager.

### 8.8 Owner-only steps

- Answer OD-12. Nothing in C19.2-C19.5 starts before a yes.
- On the PC and on the Mac, with one real hosted MCP server that needs a sign-in:
  1. Sign in: the host is named, the browser opens, and the row shows "Signed in".
  2. Use one of the server's tools.
  3. Restart the app: it is still signed in.
  4. Sign out: the tools are gone, and the keychain entry is gone (Windows Credential Manager, or
     Keychain Access on the Mac).

### 8.9 Tasks

| Task | Tier, size | Hours | Depends on | What |
|---|---|---|---|---|
| C19.2 | T4 design | 2.5 | C19.1 | The design: rmcp's sign-in parts against the keychain, `crates/net`, the address and proxy rules, the test seam |
| C19.3a | T4 L | 7 | C19.2, E6.1, E6.2d, E6.3 | The net-backed client and its reason, the resolver, the keychain entry, discovery, registration, PKCE, the listener, the browser, the exchange |
| C19.3b | T4 M | 4.5 | C19.3a, C18.1a, C15.5 | The token on requests, renewal, Sign out with revocation, deleting a server, the commands and the event, SECURITY.md, D16, the guide |
| C19.4 | T2 M | 2.5 | C19.3b, E10.2, C15.4 | The screens |
| C19.5 | T4 S | 3 | C19.4 | The security review on this Mac, with fixes |

- **Chain inside the item:** C19.2 → C19.3a → C19.3b → C19.4 → C19.5, which is
  2.5 + 7 + 4.5 + 2.5 + 3 = 19.5 h.
- **Item time:** 19.5 × 1.2 = **23.4 h**. That is under 24, by 0.6 h.
- **If C19.2 finds more work** (rmcp missing a piece, so a hand-written fallback), C19.3a grows past
  T4 L and must be split. The item would then pass 24 hours, so it is planned again, and skipped by
  the time rule, before anything is built.
- **C19.5 runs on this Mac.** It reads the code against M1-M16 and walks the flow against a fake
  authorization server: a made-up host name resolved to loopback through `dns_resolver`, a test
  keychain store and a fake opener. It checks:
  - the listener's address and its closing;
  - that no token goes to another host;
  - that the logs hold no secret;
  - one keychain entry per server, and none after Sign out or deletion.

  A real sign-in is the owner's step.
- C19.3b depends on C18.1a because both edit `mcp_cmd.rs`, and on C15.5 through the SECURITY.md and
  `dto.rs` chains.

---

## 9. Build order

The orders follow the chains and the dependencies. All 37 entries:

| Order | Task | Build now |
|---|---|---|
| 1000 | C17.1a | yes |
| 1001 | C17.1b | yes |
| 1002 | C17.2 | yes |
| 1003 | C18.2 | yes |
| 1004 | C18.1a | yes |
| 1005 | C18.1b | yes |
| 1006 | C18.1c | yes |
| 1007 | C18.3 | yes |
| 1008 | C18.4 | yes |
| 1009 | C16.1 | yes |
| 1010 | C10.1 | yes |
| 1011 | C10.2 | yes |
| 1012 | C10.3a | yes |
| 1013 | C10.3b | yes |
| 1014 | C10.3c | yes |
| 1015 | C10.4 | yes |
| 1016 | C14.2 | yes |
| 1017 | C14.3a | yes |
| 1018 | C14.3b | yes |
| 1019 | C14.4a | yes |
| 1020 | C14.4b | yes |
| 1021 | C14.5 | yes |
| 1022 | C14.6 | yes |
| 1023 | C14.7 | no: not built (OD-25) |
| 1024 | C15.1 | yes |
| 1025 | C15.2a | yes |
| 1026 | C15.2b | yes |
| 1027 | C15.2c | yes |
| 1028 | C15.3 | yes |
| 1029 | C15.4 | yes |
| 1030 | C15.5 | yes |
| 1031 | C15.6 | no: not built (OD-30) |
| 1032 | C19.2 | no: waits for OD-12 |
| 1033 | C19.3a | no: waits for OD-12 |
| 1034 | C19.3b | no: waits for OD-12 |
| 1035 | C19.4 | no: waits for OD-12 |
| 1036 | C19.5 | no: waits for OD-12 |

C15.1 (a design) and C14.4a need nothing from the C10 and C18 chains, so they can start as soon as
their own dependencies are in. The orders only break ties.

---

## 10. Owner decisions

| OD | Items | What is built now | Safe default |
|---|---|---|---|
| OD-12 | C19.2-C19.5 | Nothing: ask before starting | The stopgap note (C19.1, already in 0.5.0) |
| OD-25 | C14.2-C14.7 | C14.2-C14.6; C14.7 not built | A scheduled run reads without asking and asks for everything else; it runs only while the app is open; no tray icon |
| OD-30 | C15.1-C15.6 | C15.1-C15.5; C15.6 not built | Off until you choose; clipboard only: "Include what I copied" is off unless the person turns it on (for one question, or as their own default in Settings), and the copied text is always shown before sending; the selected text is never read |
| OD-44 | C14, C15 | Built with its safe default | Off until used: nothing runs until the person makes a schedule or chooses a quick-ask shortcut |
| OD-20 | C17.2 (touches only) | F3.4 raises the catalog sequence; C17.2 does not | (F3.4's) |

**A2.2 and OD-3.** A2.2 (new Allow all asks after outside content) is not built now; it waits for
OD-3. It is not a dependency of any task here. Section 11 says how C14.3a and C14.3b live with it.

---

## 11. Other areas these tasks meet

**Must be merged first** (the dependencies name them):
- A1.1 (the copy before an upgrade), before C18.2 and C14.2.
- B1.1 and B2.1 (the header), before C18.1b and C14.5.
- B15.1 (Settings' page list), before C14.5 and C15.4: both pages are added to its list.
- B21.2, before C16.1.
- E6.1, E6.2d and E6.3, before C19.3a.
- E10.2, before C19.4.

**Schema steps of the release.** B13.2, C3.2a, C3.9, C1.3, C21.3, C20.2, C20.3, E2.2, E2.6, C9.4a,
C18.2 and C14.2 each append one step. The main session lets them land one at a time. Each takes the
next free step at build time and rebases onto the one before. None writes a number.

**Restore.** C2.5c's reconcile lists `schedules` (brought back paused) and `schedule_runs`.

**A2.2 (not built now).** It edits `crates/policy/src/engine.rs`, the `TurnContext` literals, the
policy test files and `turns.rs`, as C14.3a and C14.3b do. Whichever of A2.2 and the C14.3 tasks
runs second rebases onto the other:
- A2.2 after them: its new Allow all asks come after the scheduled step, so a scheduled turn never
  reaches them, and its literals take `scheduled: false`.
- The C14.3 tasks after A2.2: they add the field to A2.2's literals too.

**Files other plans also change.** Whichever lands second rebases.

| File | Also changed by |
|---|---|
| `engine.rs` | C1.6, C6.2 |
| `turns.rs`, `chat.rs` | D3.1, E4.2, C3.3b, C3.4d |
| `Sidebar.tsx` | B13.4, E2.5, C3.4a |
| `PermissionsSettings.tsx` | E2.5, C3.4a |
| `McpSettings.tsx` | C5b.1, C5b.5 |
| `docs/mcp-guide.md` | C5b.2, C5.5, C5b.6 |
| `crates/mcp-host` (`http.rs`, `connection.rs`) | E6.2d (a dependency) |
| `load_settings.rs`, `ModelSettings.tsx` | D1.4b, D1.5, C23.2 |
| `catalog/models.json` | F3.4, C7.2, C1.11 (the owner signs once, after all of them) |
| `ArtifactsTab.tsx` | E5.5, after B21.2 |
| `tauri.conf.json`, `commands.rs` | E1.1 (a dependency of C15.2a) |

**Wall-clock time.** With enough helpers, and every outside dependency already merged:
- C10 finishes at about 20.5 h;
- C14 at about 31 h;
- C15 at about 37.5 h;
- C19, after the owner's yes, at about 47.5 h.

The C10 → C14 → C15 → C19 chain of shared files (`turns.rs`, `chat.rs`, `dto.rs`, SECURITY.md)
makes the area longer than any one item. No single item passes 24 hours.

---

## 12. Links

- [design.md: how to read it](../design.md#0-how-to-read-this)
- [design.md: A1, the copy before an upgrade](../design.md#a1-the-app-never-opens-when-the-chat-database-cant-be-opened-step-1)
- [design.md: A2, Allow all after outside content](../design.md#a2-allow-all-after-the-model-has-read-outside-content)
- [design.md: A3, keep a broken reply](../design.md#a3-a-reply-broken-half-way-keep-it-with-continue)
- [design.md: A4, the Models dialog in a small window](../design.md#a4-the-models-dialog-in-a-small-window)
- [design.md: A5, screen readers](../design.md#a5-screen-readers-read-the-whole-chat-when-you-switch-chats)
- [design.md: A10, Talk in Allow all or Full access](../design.md#a10-talk-in-a-chat-set-to-allow-all-or-full-access)
- [design.md: B1, the compact header](../design.md#b1-in-a-small-window-the-header-takes-a-quarter-of-the-screen)
- [design.md: B2, a calmer header](../design.md#b2-a-calmer-header-fewer-controls-that-look-the-same)
- [design.md: B21, the panel's open artifact](../design.md#b21-the-show-chats-tooltip-and-the-panels-open-artifact)
- [design.md: C19.1, the stopgap](../design.md#c191-hosted-mcp-servers-that-need-sign-in-the-stopgap)
- [design.md: D1, faster replies](../design.md#d1-step-1-faster-replies-with-n-gram-speculation-optional)
- [design.md: owner decisions](../design.md#owner-decisions)
- [design.md: risks and open questions](../design.md#risks-and-open-questions)
- [design.md: not in 0.5.0](../design.md#not-in-050) (this page replaces its C19 line)
- [plan.md](../plan.md)
