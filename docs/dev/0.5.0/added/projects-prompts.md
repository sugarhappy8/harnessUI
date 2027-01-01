# Added to 0.5.0: projects, pinned chats, "+" and "/", saved prompts, adding an MCP server, chat format

These are the design notes and the task plan for six kit items that now ship in 0.5.0 with the rest of the kit. A T4 helper (critical-builder) wrote them in DESIGN ONLY mode, reading the code at `claude/0.5.0` commit 18d896e.

| Kit item | What the person gets | The kit's own release (for tracing only; all of it ships in 0.5.0) | Section |
|---|---|---|---|
| B13.2-B13.4 | Pin a chat to the top of the list | 0.7.0 | [2](#2-b132-b134-pin-a-chat) |
| B14 | A "+" menu and a "/" list in the message box | 0.7.0 | [3](#3-b14-and-c5-the--menu-the--list-saved-prompts-and-mcp-prompts) |
| C5 | Saved prompts, and an MCP server's prompts and resources | 0.7.0 | [3](#3-b14-and-c5-the--menu-the--list-saved-prompts-and-mcp-prompts) |
| C3 | Projects: chats grouped with a folder, pins, a model and tools | 0.7.0 (C3.7 not built) | [4](#4-c3-projects) |
| C5b | Add an MCP server with a form; install `.mcpb` bundles | form 1.0, bundles unscheduled | [5](#5-c5b-add-an-mcp-server-without-writing-code) |
| C23 | Choose a model's chat format by hand | 0.7.0 | [6](#6-c23-choose-a-models-chat-format) |

B13.1 (month groups) is already planned for 0.5.0 ([design.md, B13.1](../design.md#b131-month-groups-in-the-chat-list)); pinning builds on it and on A6 ([design.md, A6](../design.md#a6-the-chat-list-stops-at-the-500-most-recent-chats)).

The tasks are in `.cache/added/projects-prompts.json`: 35 entries, orders 1000 to 1034. 33 are built now. 2 are listed as not built (C3.7 by OD-27, C5b.7 by OD-23). Every entry's scope can be built without this page, and points here for the long parts.

---

## 0. How to read this

**Kit design sub-tasks that this page replaces.** B14.1 (the "+" and "/" design), C3.1 (the projects design) and C5.1 (the saved prompts and MCP design) are written here, so no helper writes them again. Two design tasks stay, because each needs something this page could not do:
- C5b.3 needs the MCPB manifest spec as it is on the day.
- C23.1 needs a run of the pinned engine with a model.

**C3.6** (the whole-item review) is not a task of its own. Every task gets a fresh review, the T4-read tasks are marked `t4_read`, and the release review covers the item.

**Pages the kit put in other release folders** go in `docs/dev/0.5.0/`.

**Rules for every task** (from [plan.md](../plan.md), "Global constraints"):
- **Tests first.** Write them and see them fail for the expected reason. Never skip, delete or loosen a test.
- **Words** go in `src/lib/words.ts`, in a block commented `[0.5.0 <id>]`. No new word says "Ctrl+". The kit's words blocks are the starting point, and the keys this page adds are named where they are needed.
- **A new Tauri command** goes in every place:
  - the handler, whose first line is `crate::commands::only_main_window(window.label())?;`;
  - `src-tauri/commands.list`;
  - `src-tauri/capabilities/main.json` (`allow-<name-with-dashes>`);
  - `generate_handler!` in `src-tauri/src/lib.rs`;
  - `src/lib/ipc.ts` (or the area's `api.ts`) and `src/lib/types.ts`;
  - a case in `src/lib/ipc.test.ts` and in `e2e/preview/mock/ipc.ts`.

  None of these items is in the voice or the connect area, so no `contract.json` changes.
- **Schema steps.**
  - Each one takes the next free step at the end of `MIGRATIONS` at build time. Never edit a shipped step.
  - Tests use `MIGRATIONS.len()` and upgrade a database that already holds rows.
  - A1.1 (the copy before an upgrade) is merged first.
  - Each step is tried on a copy of a real data folder, never the original.
- **Child programs** start only through the spawn helper (`bash scripts/check-spawn.sh`). **File access** goes through the shared path checks.
- **Screenshots**:
  - at 1200x800, 1024x768 and 720x480, light and dark, with `--strict`; never committed;
  - every picture is looked at;
  - below 800 px the chat list is folded (B1.2), so a sidebar screen at 720 opens the list first.
- **Data folders.**
  - Never run the dev app against `~/Library/Application Support/io.github.sugarhappy8.harnessui` (the installed app's live data).
  - Never use `~/harnessUI` as a test path.
- **Docs files that are not shared lists** (`docs/SPEC.md`, `SECURITY.md`, `docs/mcp-guide.md`, `docs/MILESTONES.md` and `e2e/preview/README.md`) are written only by tasks chained in one order (section 7). C5b.6 is last in that chain. C3.10 writes no docs: C3.5 follows it and writes the lines for a project's own library. UI tasks add their screens to `e2e/preview/shoot.mjs` and their mocks to `e2e/preview/mock/ipc.ts`, which are shared lists.
- **Network.** No item here adds a row to ARCHITECTURE.md 13.6, so none needs a new `Reason` (E6.1). C5b.7 would add one, but it is not built.

---

## 1. Today's code these notes rely on

Line numbers are at commit 18d896e. They move as the 0.5.0 tasks land, so find things by name.

| Claim | Where |
|---|---|
| `chats` has no pin or project column | `crates/store/src/schema.rs:19-31` |
| `approved_folders`: NULL `chat_id` means every chat; the unique index is on `(path, ifnull(chat_id, 0))` | `schema.rs:240-248` |
| `pinned_instructions`: NULL `chat_id` means every chat | `schema.rs:319-330` |
| The schema is at version 5; each step runs in its own transaction with a foreign-key check | `MIGRATIONS` at `schema.rs:656-662`; runner `schema.rs:647-735` |
| Four tests are pinned to version 5 | `migrate_to_latest` (the helper at `schema.rs:1304`), `a_database_newer_than_v5_is_refused` (`:1463`), `v5_adds_the_voice_tables_to_a_version_4_database` (`:1600-1634`: `MIGRATIONS.len() == 5` at `:1617`, `after == before` over every table at `:1629`, and the table count after opening again at `:1634`) and `a_version_3_database_upgrades_through_v4_then_v5` (`:1641-1690`: `after == before` at `:1681`, and the stepwise copy compared at `:1688-1689`) |
| The helper's other callers compare only Studio or voice tables | `schema.rs:1330`, `:1393`, `:1858`, `:1971` |
| The plain list is ordered `updated_at DESC, id DESC`; the summary has no pin or project | `crates/store/src/chats.rs` (`ChatSummary`, `list_chats`) |
| `list_chats` builds `ChatSummaryDto` inline (there is no `From` conversion) | `src-tauri/src/chat.rs:383-405`, struct at `src-tauri/src/dto.rs:25` |
| `list_chats`, `create_chat` and `rename_chat` do not call `only_main_window` | `chat.rs:383`, `:408`, `:517` |
| Pins read NULL as "every chat" in seven places | `crates/store/src/pinned.rs:47-48` (`for_every_chat`), `:129-134` (`applying`), `:138` (`for_chat`), `:147-149` (count), `:209` (`room_in_every_chat`), `:252` (`next_position`, `chat_id IS ?1`), `:313` (`shift`, `chat_id IS ?1`) |
| Folders read NULL as "every chat" in four places | `crates/store/src/config.rs:213` (`add_approved_folder` dedupe), `:240-241` (`approved_folders_for_chat`), `src-tauri/src/permissions.rs:38-43` (Settings list), `src-tauri/src/mentions.rs:122-131` (`context_for` with no chat) |
| The "every approved folder" list keeps a coding app from running a program inside any approved folder | `src-tauri/src/outside_agent.rs:1222` |
| The folder sandbox of a turn is `approved_folders_for_chat` | `src-tauri/src/turns.rs:1777-1783` |
| A working folder must be approved for the chat | `permissions.rs:244-266` |
| `remove_approved_folder` removes any row by id | `permissions.rs:268-275` |
| `approve_folder` holds its picker and checks inline: the native picker, `dunce::canonicalize`, the overlap check against `forbidden_folders`, and the `is_broad` ask | `permissions.rs:170-232` |
| Every pin command takes a `chat_id`; the event `pinned-changed` carries a chat id or null; `PinDto.every_chat` | `src-tauri/src/pinned.rs:43`, `:61`, `:196-322`; webview `src/components/context/api.ts:10-28` |
| A new chat's tools are not copied at creation: `chat_tool_list` uses the chat's own choice, or the live last choice `DEFAULT_TOOLS` | `src-tauri/src/mcp_cmd.rs:1437-1470`; `set_chat_tools` writes `DEFAULT_TOOLS` at `:1819-1841` |
| `user_switches`, `PREFS_WRITES` and `change_chat_prefs` are private, and `change_chat_prefs` takes the lock itself; the only public writer of a chat's tool choice, `set_chat_tools`, also writes `DEFAULT_TOOLS` | `mcp_cmd.rs:1372`, `:1388`, `:1391-1396`, `:1819-1841` |
| A tool list with no chat exists only inside the file; `list_chat_tools` needs a chat | `tool_list(state, &Selection::NoChat)` (`mcp_cmd.rs:1692`, used at `:1782`); `list_chat_tools` (`:1746`) |
| Two start-up routines rewrite every saved tool choice (`DEFAULT_TOOLS` and each chat's) | `carry_added_tools` (`mcp_cmd.rs:654`), `carry_tool_choices` (`:758`) |
| "Start a new chat from this one" makes the new chat with the old chat's model, then copies only its tools and folder | `src-tauri/src/carry_over.rs:84-90`, `:109-117` (`fill`) |
| Any attachment in the turn makes it hold outside content (D9) | `crates/agent/src/turn/runner.rs:262-269` |
| A mention is stored as a text document | `src-tauri/src/mentions.rs:373`, `:406`; helpers `attachments::save_text_in` (`src-tauri/src/attachments.rs:1453`), `take_back` (`:1016`) |
| The MCP client advertises nothing and lists tools only | `crates/mcp-host/src/connection.rs:13-16`, `has_tools` `:315-320`, `list_tools` `:579` |
| The host's state is private to `host.rs`, and `lib.rs` declares `mod host;` and `mod connection;` | `Host` (`crates/mcp-host/src/host.rs:215`), `Inner` (`:228`), `Registry` (`:253`), `ServerSlot::External` (`:259-264`), `External` (`:299`), `connection_for_call` (`:860`); `crates/mcp-host/src/lib.rs:19`, `:22` |
| rmcp 3.9 has the calls | `list_prompts`, `list_resources`, `read_resource`, `get_prompt` (`rmcp-3.9.0/src/service/client.rs:1722`, `:1772`, `:1878`, `:2219`); `ServerCapabilities.prompts` and `.resources` (`model/capabilities.rs:239-241`) |
| `secure_config` always moves `env` and header values to the keychain; `move_found` only moves keys spotted in arguments and addresses | `mcp_cmd.rs:344-394` |
| `secure_config` keeps a value that is already a `${secret:…}` placeholder, so `add_mcp_servers` first refuses placeholders anywhere in a paste, then an existing name and a prefix clash, and only then secures, stores, acknowledges and starts each server | `is_placeholder` (`mcp_cmd.rs:338-341`, used at `:380` and `:387`); `refuse_secret_placeholders` (`:400-413`); `add_mcp_servers` (`:1041-1130`, checks at `:1057` and `:1076-1102`, adding at `:1103-1128`) |
| The paste form's "move credentials" box is on by default | `src/components/McpSettings.tsx:201`, `:292` |
| The webview can read any setting with `get_setting`, but `set_setting` writes only the keys on its `ALLOWED` list, and a test pins that list exactly | `src-tauri/src/models_cmd.rs:624-629`, `:654-677`; test `the_generic_setting_command_never_reaches_model_settings` (`:1428-1455`) |
| `send_message` takes flat arguments (`images`, `documents`, `mentions`, ...); the webview's `SendOptions` maps onto them | `src-tauri/src/chat.rs:653-665`; `src/lib/ipc.ts:121` |
| `zip`, `semver` and `sha2` are workspace dependencies; `src-tauri` already uses `semver` and `sha2`, but not `zip` | `Cargo.toml:120`, `:51`, `:101`; `src-tauri/Cargo.toml:53`, `:64` |
| `--jinja` is always passed | `crates/runtime/src/llama/launch.rs:444` |
| A model's launch settings and the restart rule | `ModelLoadSettings` (`src-tauri/src/load_settings.rs:188-205`), `ResolvedLoad` (`:515`), `same_launch` (`:642`); webview restart rule `src/components/ModelSettings.tsx:291-301` |
| The pinned engine turns `--jinja` on by default, and checks a `--chat-template` value against its built-in list only "unless --jinja is set before this flag" | `llama-server --help` of the pinned build (commit 1715275) on this Mac, the `--jinja` and `--chat-template` entries |
| The "Paste a configuration" form is the only way to add a server | `McpSettings.tsx:195-327` |
| The paperclip is the Attach button | `src/components/Composer.tsx:715-725` |
| The `@` picker and the key handler | `Composer.tsx:321`, `:504`, `:654` |
| The placeholder | `src/components/FolderChip.tsx:111-112` |
| The empty chat's two lines | `src/components/Welcome.tsx:214-215` |
| The shortcut sheet opens only from a key | `src/App.tsx:65`, `:298` |
| `app:open-settings` | `App.tsx:270-276` |
| The instructions dialog's state | `src/components/ChatView.tsx:276` |
| Drafts are kept per chat | `src/store/drafts.ts` (`editDraft`, `draftOf`) |

### Where the kit no longer matches the code, and what this plan does

1. **There is no `From` conversion for `ChatSummaryDto`.** `list_chats` builds it inline. B13.3 adds the field there.
2. **Pins and folders read NULL as "every chat" in more places than the kit lists.** The kit misses `next_position` and `shift` (pinned.rs:252, :313), `add_approved_folder`'s dedupe (config.rs:213), the Settings list (permissions.rs:38-43) and mentions with no chat (mentions.rs:122-131). C3.2a and C3.2b fix all of them (section 4).
3. **Tools are not copied when a chat is created today.** A new chat follows the live `DEFAULT_TOOLS` until its tools are changed. The kit's "Tools: copied at creation" is new behaviour for project chats only, and it is the only way a project's choice reaches a chat. This plan adds no live fallback from a chat to its project's tools, so a change to a project's tools never reaches a chat that already exists (the dialog says so).
4. **The kit forgets two places that keep saved tool choices.** `carry_added_tools` and `carry_tool_choices` rewrite every saved choice at start-up. A project's choice is a third saved list, so C3.3b adds it to both.
5. **The kit's `update_project` patch cannot set a project's tools.** C3.3b adds `list_project_tools` and `set_project_tools`.
6. **Every pin command needs a chat**, so the project dialog could not list or add a project's pins without one. C3.2b lets each pin command take a project instead of a chat.
7. **B1.1 already opens the Tools panel without clicking its button**, through the header store `src/store/header.ts`. B14 uses that store for **Tools…** and adds no `app:open-tools` event. The instructions dialog and the shortcut sheet get the kit's window events.
8. **The breakpoint for the "+" button's word.** B4.1's chips show their word from the container query `@min-[44rem]/box`, not from a 900 px window. The "+" button uses the same rule, so all the chips change together.
9. **D1.0 already records the engine's help.** It records `llama-server --help` as `crates/runtime/tests/fixtures/llama_server_help.txt`. C23 uses that file and does not add the kit's `llama_help.txt`.
10. **D1.1 changes the same files as C23.2.** Both change `ModelLoadSettings`, `ResolvedLoad`, `same_launch`, `launch.rs` and the model settings panel, so C23.2 follows D1.1.
11. **The model settings panel already has a "More options" fold** (`ModelSettings.tsx:731`). Chat format goes in it, and the fold shows for every local model. The kit's separate "Advanced" fold would make two folds.
12. **The C5b form keeps "move credentials" on.** The kit has the form call `addMcpServers(json, [name], false)`. With `false`, a key someone types into Arguments or Address would be stored in plain text. The form uses the same box as the paste form, on by default.
13. **There is no row menu in the chat list today.** Each row has icon buttons (Rename and Delete, plus Pin after B13.4). **Move to project…** is a fourth icon button that opens a menu. It shows only when at least one project exists.
14. **The four version-pinned schema tests.** The first schema step after version 5 that lands converts them (section 2). Whichever task lands first does it: B13.2 here, or another area's step.
15. **The only public writer of a chat's tools also writes the default for new chats.** `set_chat_tools` writes `DEFAULT_TOOLS` and then the chat's choice. A persona must set only its own chat's tools, so C5.2 adds `tool_switches` and `set_new_chat_tools` to `mcp_cmd.rs` (section 3).
16. **"Start a new chat from this one" keeps the old chat's model.** In a project, `create_chat_in_project` would put the project's default model in its place, so C3.3b's `fill()` copies `model_ref` too (section 4).
17. **The host's state is private to `host.rs`.** A new `prompts.rs` beside it cannot reach it, so C5.4a adds two `pub(crate)` accessors in `host.rs` (section 3).
18. **`add_mcp_servers` keeps its checks inline, and `secure_config` keeps an existing `${secret:…}` placeholder.** A bundle install that skipped the checks could hand another server's secret to the bundle's program, so C5b.4b moves the checks into one add path that pastes and bundles share (section 5).
19. **C1 builds only the command `library_delete`.** A command takes the window and the app state as arguments and checks the window, so it is not meant to be called from other Rust code. C3.9 moves its body into `delete_library` (section 4).
20. **`approve_folder` holds its picker and checks inline.** C3.3a moves them into one function that both folder approvals call.
21. **The kit's pin Known limit about exports.** The kit adds a Known limits line saying that exports made before pins existed hold no pins. Export (C2) and pins ship in the same release, and an export is a readable copy of a chat (Markdown, a web page or PDF) that never held the pin, so B13.4 leaves the line out.

---

## 2. B13.2-B13.4: pin a chat

### What the person gets
- Each chat row gets a Pin button beside Rename and Delete. It shows on hover and on keyboard focus.
- A pinned chat goes to a **Pinned** group at the top, newest pin first. Unpinning puts it back in its day or month group.
- A pinned row has a small pin mark after its title, and a screen reader hears "Pinned".
- Search keeps its own order, and a pinned chat in the results keeps its mark.

### How it works
- **Schema step** (the next free step at the end of `MIGRATIONS`): `chats.pinned_at INTEGER` (Unix ms, NULL means not pinned), and a partial index on `pinned_at` where it is not NULL. Every chat starts unpinned.
- **Store** (`crates/store/src/chats.rs`):
  - `ChatSummary` gets `pinned_at: Option<i64>`.
  - The plain list orders by `(pinned_at IS NULL), pinned_at DESC, updated_at DESC, id DESC`, so pinned chats always fall inside A6's limit.
  - Search returns `pinned_at` and keeps its order.
  - `set_chat_pinned(conn, id, pinned, now_ms)` sets `pinned_at` to `coalesce(pinned_at, now)` (a second pin keeps the first time) or NULL. It never touches `updated_at`, and it returns not-found for an unknown chat. It also has an async `Store` wrapper.
- **Command** `set_chat_pinned(chatId, pinned)` in `src-tauri/src/chat.rs`, with every place of the checklist.
  - `ChatSummaryDto` gets `pinnedAt` (camelCase), and TS `ChatSummary` gets `pinnedAt: number | null`.
  - The app store gets `setChatPinned(chatId, pinned)`, which calls the command, then `refreshChats()`.
- **Mock.** A `set_chat_pinned` case, and `pinnedAt` on every fake chat. Only chat 6 is pinned.
- **Sidebar** (B13.4):
  - `chatGroup(c, now)` in `src/lib/format.ts` returns "Pinned" for a pinned chat, otherwise B13.1's `dayGroup`. Search has no headings.
  - The Pin button (lucide `Pin`, or `PinOff` when pinned) is the first row button. Its name is "Pin <title>" or "Unpin <title>". Focus stays on it after the click.
  - The mark is lucide `Pin` at size 12, muted, with a hidden "Pinned".
  - Each row button is 28 px, so `ROW_ACTIONS_ROOM` grows to fit three.
- **Words.** The kit's `CHAT_GROUP_WORDS`. B13.1 may already have added the pin keys; add only what is missing.
- **At 720x480** the list is folded (B1.2). Screen `y13` opens it, then shows the Pinned group and the month groups.
- **CHANGELOG** (B13.4): "pin a chat" under Added. The kit's Known limits line about exports made before pins existed is left out (section 1, point 21).

### App rules
Nothing leaves the computer. No new setting, secret or recording.

### Decisions
None.

### Threats and failures
| What could go wrong | Answer |
|---|---|
| Someone on the same network | Nothing listens; no network use. By design. |
| A crash during the upgrade | The step runs in one transaction (schema.rs runner), so a crash leaves version 5 as it was, and A1.1's copy is there. By design, tested by the runner's existing tests. |
| An older app opens the upgraded database | It refuses with "too new" and A1.2's box. The copy made before the upgrade is the way back. Test: the converted `a_database_newer_than_…_is_refused`. |
| Pinning changes a chat's place by its `updated_at` | `pinning_keeps_updated_at` |
| A pinned chat older than the 500th is lost | `pinned_chats_fall_inside_the_limit` |
| Another window pins a chat | Capability is main window only, and the handler checks `only_main_window`. Test: `set_chat_pinned_is_for_the_main_window_only` (the `running_turn` test pattern, chat.rs:1588). |
| Another area's step breaks the version-5 tests | The conversion below, done once. |

**The version-pinned tests, converted by the first new step:**
- `migrate_to_latest` asserts `MIGRATIONS.len()`.
- `a_database_newer_than_v5_is_refused` becomes `a_database_newer_than_the_app_is_refused`. It sets `MIGRATIONS.len() + 1` and expects `TooNew { found: len + 1, known: len }`.
- `v5_adds_the_voice_tables_to_a_version_4_database` and `a_version_3_database_upgrades_through_v4_then_v5` run every upgrade they make through `MIGRATIONS.first(5)`, the test helper A1.1 adds: the database itself, the "opened again" check and the stepwise copy. Their "every other table is as it was" checks (`:1629`, `:1681`) and the stepwise comparison (`:1688-1689`) then still hold when another step adds a column to `chats`. Each test then upgrades its database once more with the whole `MIGRATIONS` and checks `user_version == MIGRATIONS.len()`.
- The helper's other callers (`:1330`, `:1393`, `:1858`, `:1971`) compare only Studio or voice tables, so they need no change once the helper asserts `MIGRATIONS.len()`.

### Tests
- **Rust, `crates/store/src/schema.rs`:**
  - `next_step_adds_pinned_at_to_a_database_with_data`: a database at the version just before this step, with two chats and some messages; after the upgrade both chats are there, unpinned, and `user_version == MIGRATIONS.len()`. The test finds the step's place in `MIGRATIONS` and never writes a number, so it still holds when other areas append steps. Every schema test in sections 4 and 5 works the same way.
  - The four conversions above. `migrations_validate` and `migrations_set_user_version` still pass.
- **Rust, `chats.rs`:**
  - `pinned_chats_come_first_newest_pin_first`, `pinned_chats_fall_inside_the_limit`, `pinning_keeps_updated_at`;
  - `pinning_twice_keeps_the_first_time`, `unpin_clears_pinned_at`, `pin_unknown_chat_is_not_found`;
  - `search_keeps_its_order_and_reports_pins`.
- **Rust, `src-tauri`:** `commands_list_matches_capabilities` passes, and `set_chat_pinned_is_for_the_main_window_only`.
- **Vitest:**
  - `app.test.ts`: `it("pins a chat and refreshes the list")`.
  - `format.test.ts`: `it("puts a pinned chat under Pinned")`.
  - `Sidebar.test.tsx`: `it("shows a Pinned group first")`, `it("pins and unpins from the row")`, `it("marks a pinned row for screen readers")`, `it("shows the title only outside search")`.
  - `ipc.test.ts`: the `set_chat_pinned` case.
- **Preview:** `y13` at three sizes, light and dark.

### What this Mac cannot check
- Pinning in the real window with a pointer (helpers cannot click in a real window).
- The upgrade of the owner's real Windows data.

The step is tried on a copy of this Mac's installed-app database, if one exists, with the installed app closed.

### Owner-only steps
1. Before installing the build on the Windows PC, note how many chats you have.
2. After the first start, check that `app.db.before-<version>` is next to `app.db`, and that the chat count is the same.
3. Pin two chats: they go under **Pinned**, newest pin first.
4. Send in an unpinned chat: it goes under Today, below Pinned.
5. Quit and reopen: the pins are kept.
6. Pin and unpin with only Tab and Enter.
7. On the Mac: the same, and VoiceOver reads "Pinned" on a pinned row.

### Tasks
| Id | Tier, agent | Effort, hours | Depends on | What |
|---|---|---|---|---|
| B13.2 | T4, critical-builder | S, 3 | A1.1, A6 | Schema step, store, version-test conversion; ARCHITECTURE 12 line |
| B13.3 | T2, builder | S, 1.5 | B13.2, B13.1 | Command, DTO, TS type, app store action, mock |
| B13.4 | T2, builder | S, 1.5 | B13.3, B13.1 | Sidebar, `chatGroup`, words, `y13`; CHANGELOG, SPEC, preview README |

**Chain:** B13.2 → B13.3 → B13.4 = 6 h. **Item time:** 7.2 h. **Built now.**

---

## 3. B14 and C5: the "+" menu, the "/" list, saved prompts and MCP prompts

B14 and C5 are built together: C5 adds sources to the list B14 makes.

### What the person gets
- **The "+" menu.** The paperclip becomes a "+" button named **Add to this message**. It shows the word "Add" when the other chips show theirs. It opens five items:
  - **Attach files…**, the same file picker;
  - **Add a folder…**, the same approval as the Tools panel;
  - **Use a skill**, a submenu of the enabled skills that puts "Use the <name> skill for this. " at the start of the box. When the chat's skill tool is off, the submenu says skills are off and offers **Open Tools…**;
  - **Tools…**;
  - **Instructions for this chat…**.
- **The "/" list.** "/" at the start of the box or after a space opens a list of the same actions, the skills, the saved prompts and the running MCP servers' prompts. Typing filters it. Up and Down move; Enter or Tab chooses; Esc closes it and keeps the text. A "/" inside a word or a path (`src/lib`, `and/or`) opens nothing.
- **The empty chat** has two links: **What can this chat do?** opens the "/" list, and **Keyboard shortcuts** opens the sheet. With no folder, the placeholder tells about "/" and "@".
- **Settings → Saved prompts:**
  - It explains the difference from a pinned instruction.
  - It has five starters (Summarise, Proofread, Explain simply, Translate with a `{language}` blank, Review my code).
  - Prompts can be added, edited, duplicated and deleted, and **Put the starters back** restores the starters.
  - A saved prompt with blanks asks for them first. Nothing is sent until Send.
  - A saved prompt with its own model or instructions is a persona: it says "Starts a new chat" and opens a new chat with that model, those instructions and those tools, with the text in the new chat's box. Its tools are that chat's only: the tools other new chats start with do not change.
- **MCP prompts.** Choosing an MCP prompt asks for its arguments, then shows its full text in a panel marked "From <server>, outside text". **Attach** adds a chip, and exactly the text the person saw is sent, as an attached document inside the untrusted-data markers. If the box is empty, the message says to use the attached prompt.
- **MCP resources.** "@" also lists the running servers' text resources, which attach the same way.
- **A server that cannot help** (no prompts or resources, or no answer within 5 seconds) adds nothing and shows no error box.

### How it works

**Opening things without clicking another component's button** (B14.2):
- **Tools…** calls `openToolsPanel()`, which after B1.1 sets the header store's `toolsOpen`.
- **Instructions for this chat…** dispatches `app:open-chat-instructions` (detail: the chat id). ChatView listens and opens its dialog when the id is its own.
- **Keyboard shortcuts** dispatches `app:open-shortcuts`. App listens and opens the sheet.
- **What can this chat do?** (B14.4, on the empty chat) dispatches `app:open-slash`. The Composer listens (B14.3 adds the listener): it focuses the box and, when the box is empty, puts "/" in it and opens the list. B14.4 then only touches `Welcome.tsx`, never `Composer.tsx`.
- All three events follow the `app:open-settings` pattern (App.tsx:270-276).

**One list for both menus.** `src/components/composerActions.ts` (new) keeps the action list:
- `composerActions(ctx)` takes `{ skills, skillsOn, savedPrompts?, mcpPrompts? }` and returns rows in this order: actions, skills, saved prompts ("Saved prompts"), then MCP prompts ("From <server>").
- The ids are `attach`, `folder`, `tools`, `instructions`, `skill:<name>`, `prompt:<id>` and `mcp:<server>:<name>`.
- Each row has a one-line hint:
  - an action's own hint, or the skill's description;
  - for a saved prompt, the first 80 characters of its text, or "Starts a new chat with <model>" for a persona;
  - for an MCP prompt, the server's description.
- `slashQueryAt(text, caret)` uses `/(^|\s)\/([^\s/]*)$/` on the text before the caret.
- `filterActions` matches the label and the keywords.
- `skillSentence(name)`.

Skills load when the menu or the list opens: `listSkills()` (enabled only) and `listChatTools(chatId)`, where `skillsOn` means the `load_skill` tool is on in the chat. Nothing polls, and the backend does not change: the model reads the sentence and calls `load_skill` itself.

**The "/" list as a screen reader hears it.** `SlashMenu.tsx` (new) is a listbox with the same look and the same `aria-activedescendant` pattern as `MentionPicker`:
- The message box keeps `aria-autocomplete="list"`, sets `aria-expanded` while a list is open, and points `aria-controls` at the open list.
- Each option's hint is in its accessible description.
- Only one list can be open at a time, because the "@" and "/" patterns cannot both match at the caret.

**Keys** (B14.3):
- In the key handler, the "/" branch comes before the "@" branch.
- Esc calls `preventDefault()` so the window's Esc does not stop a reply.
- While an input method is composing (`isComposing`), neither list reacts.
- Choosing removes the typed `/word`, then runs the action.

**The "+" menu** uses `MenuButton` and `MenuItem` (`src/components/ui/MenuButton.tsx`). The skills submenu is a Radix `DropdownMenu.Sub`.

**Saved prompts in Rust** (`src-tauri/src/saved_prompts.rs`, new; C5.2):
- They are stored in the setting `savedPrompts1` and checked on save and on load. A bad entry is left out on load, with a log line that holds no text. A load never writes the setting back: only the first list (which writes the starters) and the commands below write it, and a save replaces only its own entry in the list as stored, so every other prompt keeps exactly what it holds.
- Each prompt has:
  - an id: `sp_` and 12 random hex digits;
  - a name: 1-60 characters, unique ignoring case;
  - a text: 1-8,000 characters;
  - optionally a model (a model the app lists when it is saved), instructions (1-4,000 characters) and tools. On save, a tool name is kept when it is one of the switches the app offers now (`tool_switches`, below) or was already stored for this prompt, so the tools of a server that is stopped or still starting are not lost. On load, names not offered now are left out of what is returned, but stay stored;
  - a starter key.
- **Blanks** are `{name}`, where the name is 1-30 letters, digits or spaces. `{{` and `}}` are literal braces. At most 5 different blanks. A lone `{` that starts no blank is refused with a sentence (new word key `badBrace`).
- The Rust parser and the TS filler run the same cases from one fixture file, `src/components/settings/blanks-cases.json`. Vitest imports it, and the Rust test reads it with `include_str!`, so the two can never disagree.
- **Storage rules.** A missing setting means "never used", and the first list writes the five starters. An empty list stays empty. At most 100 prompts.
- **Only these commands write `savedPrompts1`.** The key is not added to `set_setting`'s `ALLOWED` list (models_cmd.rs:654), and the existing exact-list test keeps it off. The check on load still runs, for a database edited by hand.
- **Starter texts** are stored data, so they are Rust constants in this module, not words.
- **Commands** (six):
  - `list_saved_prompts`;
  - `save_saved_prompt(prompt)` (new when the id is empty);
  - `delete_saved_prompt(id)`;
  - `restore_starter_prompts`;
  - `list_prompt_tools`: the tool switches with no chat, for the editor (`list_chat_tools` needs a chat);
  - `start_chat_with_prompt(id)`. It makes the chat with the store's `create_chat` (the prompt's model, and its instructions as the system prompt), then, only when the prompt has tools, calls `set_new_chat_tools` with them. With no tools, the chat follows the last choice like any new chat. It refuses a model the app no longer lists, with a sentence (new key `modelGone`), and returns the chat. *Changed in 1.1.0 (V6):* the refusal is gone. A model the app no longer lists is replaced by the fallback the window sends (or none). For a model that ran elsewhere that is the model a new chat would take, if it is listed and can be used. For a model file on this computer (`local:`) it is only another one, the loaded one first; for a model of an endpoint at this computer's address (such as Ollama) it is the one a new chat would take of those that run on this computer. So nothing written for either goes to another computer unasked; with none, the person picks. Where an endpoint is, the list says only while it has another model of that endpoint: with none left, its gone model counts as one that ran elsewhere. The window says at once that the model is gone, which one the chat has instead, and where that one runs when not here. If the models cannot be read, the prompt keeps its model. Saving a prompt with a model that is not listed is still refused.
- **A persona's tools touch only its own chat** (`src-tauri/src/mcp_cmd.rs`). `set_chat_tools` (`:1819-1841`) writes `DEFAULT_TOOLS`, the last choice that every new chat made afterwards starts with, and then the chat's own choice, so `saved_prompts.rs` never calls it. C5.2 adds two `pub(crate)` functions and keeps `user_switches`, `PREFS_WRITES` and `change_chat_prefs` private:
  - `tool_switches(state)`: the registered switches that `user_switches` accepts (no companions), from `tool_list(state, &Selection::NoChat)`;
  - `set_new_chat_tools(state, chat_id, enabled)`: passes the names through `user_switches` and writes only that chat's `tool_prefs.enabled` through `change_chat_prefs`. That function takes `PREFS_WRITES` itself, so the caller does not take it again (a tokio mutex is not re-entrant). It never writes `DEFAULT_TOOLS`. *Changed in 1.1.0 (V6):* it is now `create_chat_with_tools_in`, which writes the choice in the same insert as the chat, so a failed second write or a quit in between cannot leave a chat with the usual tools.

  C5.2 is first in the plan's `mcp_cmd.rs` chain (C5.2 → C3.3b → C5b.4b), and this write gets a T4 read.

**Saved prompts in the webview:**
- **The Settings page** (C5.3a): `src/components/settings/SavedPrompts.tsx` and `SavedPromptEditor.tsx`. The editor's tools come from `listPromptTools()`.
  - It is added to B15's `sections.ts` (value `prompts`, in the basics group, with its keywords). B15.2 and B15.3 also change `sections.ts`, `SettingsDialog.tsx` and `e2e/scripted_agent.py`, so C5.3a follows B15.3.
  - Its tab is added to `e2e/scripted_agent.py` (`p_settings`) and to `e2e/m8_offline.py` (`SETTINGS_PAGES`, in the dialog's order).
  - B15's page-count test goes up by one.
- **In the "/" list** (C5.3b):
  - `FillBlanks.tsx` asks for each blank, then puts the filled text in the box where the `/word` was.
  - A persona calls `start_chat_with_prompt`, writes the text into the new chat's draft (`editDraft(chat.id, …)`), refreshes the list and opens the chat. No change to `src/store/app.ts`.

**MCP prompts and resources in the host** (`crates/mcp-host/src/prompts.rs`, new; C5.4a). There are four `Host` methods: `prompts()`, `get_prompt(server, name, args)`, `resources(query)` and `read_resource(server, uri)`.
- **Reaching the host's state.** It is private to `host.rs` (`Host.inner`, `Registry`, `External` and `connection_for_call`), and a module beside it cannot reach it. C5.4a adds two `pub(crate)` accessors in `host.rs`, and nothing else there:
  - `ready_externals()`: the external servers that are ready, each with its live connection (built-in servers never);
  - `external_connection(server)`: one server's connection through `connection_for_call`, so a server marked for a restart restarts as it does for a tool call. A built-in or unknown name is an error.

  The four methods sit in `prompts.rs`, in an `impl Host` block that uses only these two.
- A server is asked only if it declared `prompts` or `resources` (checked like `has_tools`). Built-in servers are never asked.
- Each call has a 5-second timeout. A listing takes at most 3 pages and 200 items per server.
- **Cleaning,** before anyone sees anything:
  - control characters other than newline and tab are removed;
  - the invisible formatting characters U+200B-U+200F, U+202A-U+202E, U+2060-U+2064 and U+FEFF are removed;
  - text is cut at 64 KB on a character boundary, with `truncated: true`;
  - names, titles and descriptions in listings are cleaned too, and cut to 200 characters (names) and 500 (descriptions).
- **`get_prompt`** joins the text parts as "<role>: <text>" lines. A picture or an embedded resource becomes a fixed sentence and is never attached. A server that asks for more input in the middle (`input_required`) gets no answer: the prompt fails with a sentence.
- **`read_resource`** keeps text only. A blob gives the "not text" sentence. Resource templates are not listed.
- **Arguments:** at most 20, each value at most 4,000 characters.

**MCP prompts and resources in the app** (`src-tauri/src/mcp_prompts.rs`, new; C5.4b):
- **Commands:** `list_mcp_prompts`, `preview_mcp_prompt(server, name, arguments)`, `list_mcp_resources(query)` (at most 30) and `preview_mcp_resource(server, uri)`.
- **The preview cache** keeps what was shown, so exactly that is sent. It lives in `AppState` (`src-tauri/src/state.rs`):
  - at most 20 entries, each kept 10 minutes;
  - an entry is reached by a random 128-bit `previewId`.
- **On send** (a new optional `mcp_items` argument of `send_message`; in the webview, `SendOptions.mcpItems: { previewId }[]`):
  - Rust first looks up every id and refuses an unknown or expired one ("That attachment expired. Choose it again.") before anything is stored.
  - It stores each text as a document of the message through `attachments::save_text_in`. The part is `{ type: "document", attachment_id, name, mcp: { server, kind, name } }`, titled "Prompt "<name>" from <server>" or "<resource> from <server>". The stored content is plain JSON, and the `mcp` key sits there the way a mention's `mention` key does (mentions.rs:442-456), so no Rust message type changes. The transcript shows it like any attached document.
  - Only after the message is stored does it remove the entries it used. A failed store leaves them in the cache.
  - The runner treats any attachment as outside content (runner.rs:262-269), so the turn's flag is set, also after a restart and on Regenerate. No change to `mentions.rs`.
- **Context share.** These items count in the share of the context that documents and mentions already share. If a previewed text is longer than its share, the send is refused with a sentence (new key `tooLongForModel`). Cutting it would break "what you saw is what is sent".
- **Logs** hold the server, the name and sizes, never the text or argument values.

**MCP prompts and resources in the webview** (C5.3c):
- The "/" list gets the MCP prompts source.
- `McpPreviewPanel.tsx` sits above the box. At 720x480 it is at most about 12rem high and scrolls inside. **Attach** adds a chip next to the mention chips.
- When only MCP items are attached, the Composer sends the default sentence.
- `MentionPicker` gets a second group, "From MCP servers", from `listMcpResources(query)`. The query waits 200 ms after typing stops, and a stale answer is dropped.
- **Loading.** When the "/" list opens it shows actions, skills and saved prompts at once; MCP prompts join when they arrive.

**Screens** (each at three sizes, light and dark):
- `y14-plus` (the menu, then the skills submenu);
- `y14-slash` ("/" and "/sk");
- `y14-empty`;
- `c5-settings`, `c5-slash`, `c5-fill`, `c5-mcp-preview`.

At 720x480, the "+" menu and the "/" list open above the box and scroll inside a fixed height. The Saved prompts editor scrolls, with its buttons always visible.

**Words.** `COMPOSER_ACTION_WORDS` and `SAVED_PROMPT_WORDS` from the kit, plus three new keys: `badBrace`, `modelGone` and `tooLongForModel`. The new keys are written in the house style. (1.1.0, V6: `modelGone` moved to `PERSONA_WORDS`, for the chat that starts without the model, and names the one it has instead.)

### App rules
- **Offline.** Saved prompts are stored in the app's database and nothing goes out. MCP calls go only to servers the person added.
- **Secrets.** None are involved: argument values go to the server the person chose, and are not stored.
- **No telemetry.**

### Decisions
**OD-28, safe default.** "+" holds Attach files…, Add a folder…, Use a skill, Tools… and Instructions for this chat…. Ask first and Panel stay only in the header. Tools and the instructions keep their header entries too. Saved prompts and MCP prompts join the "/" list only, not "+". This affects B14.2, B14.3, C5.3b and C5.3c.

### Threats and failures
| What could go wrong | Answer |
|---|---|
| An MCP prompt or resource carries instructions to the model | It is stored as an attachment, so the turn holds outside content, and Allow all asks again (D9). Test: `an_mcp_prompt_is_stored_as_a_document_and_marks_the_turn_untrusted`. |
| Hidden characters change what the person reads (right-to-left override, zero-width) | Removed before preview. Tests: `invisible_and_control_characters_are_removed`, `listing_names_and_descriptions_are_cleaned_and_capped`. |
| The server changes its answer between preview and send | The cache sends the previewed text. Test: `the_text_sent_is_the_text_previewed`. |
| A forged or old preview id | Refused before anything is stored. Test: `an_unknown_or_expired_preview_id_fails_the_send_before_anything_is_stored`. |
| A huge prompt fills the model's memory | 64 KB cut at preview, and the share rule at send. Tests: `text_over_64kb_is_cut_and_marked`, `an_mcp_item_longer_than_its_share_fails_the_send`. |
| A slow or hostile server hangs the "/" list | 5-second timeout, page and item caps, and the list never waits for it. Test: `a_slow_server_is_left_out_after_5_seconds`. |
| A server that did not offer prompts is asked anyway | Test: `a_server_without_the_prompts_capability_is_never_asked`. |
| A bad saved-prompt value reaches the box or starts a chat with an unknown model or tools | Checked in Rust on save and load. Tests: `unknown_tools_are_dropped_on_load`, `start_chat_with_prompt_takes_the_fallback_for_a_model_the_app_does_not_list` (1.1.0; it was refused before), `start_chat_with_prompt_turns_on_only_tools_the_app_offers`, and the other `saved_prompts` tests. |
| A persona changes the tools that every new chat made afterwards starts with | It never calls `set_chat_tools`; `create_chat_with_tools_in` (`set_new_chat_tools` before 1.1.0) writes only its own chat. Tests: `start_chat_with_prompt_leaves_the_global_tool_default_alone`, `a_personas_chat_is_never_there_with_the_usual_tools`. |
| A server that is stopped or still starting loses its tools from every saved prompt | A load never writes the setting, and a save keeps names already stored. Tests: `a_stopped_servers_tools_stay_in_a_saved_prompt`, `saving_one_prompt_keeps_the_others_as_stored`. |
| `prompts.rs` reaches more of the host than it needs, or asks a built-in server | Two `pub(crate)` accessors only, and a built-in or unknown name is refused. Test: `a_built_in_or_unknown_server_name_is_refused`. |
| The model makes itself a persona or saved prompt | No tool reaches these commands, and they are main window only. Test: `saved_prompt_commands_are_for_the_main_window_only`. |
| Prompt text or arguments end up in a log | Logs hold names and sizes only. Reviewed; test `preview_logs_hold_no_text` (captures the trace output). |
| Esc in the list stops a reply | `preventDefault`. Test: `closes the / list with Esc and keeps the text`. |
| A crash halfway through a send | The send is all or nothing (`take_back`), and cache entries stay until the message is stored. By design; covered by the expiry test. |
| An older app reads `savedPrompts1` | It ignores the unknown setting. No schema step. By design. |

### Tests
The kit's lists, with the additions above:
- **`composerActions.test.ts`:** the B14 cases, `lists saved prompts and MCP prompts after the actions and skills` and `marks a persona as Starts a new chat`.
- **`Composer.test.tsx`:**
  - the B14 cases, plus `sends the default sentence when only an MCP prompt is attached` and `lists MCP resources under @`;
  - the two existing "Attach files" tests, updated: the order becomes "…then Add to this message, then Send", and the title test checks the "+" button.
- **`Composer.test.tsx`** also gets `Tools… sets the header store's toolsOpen` and `app:open-slash puts / in an empty box and opens the list`. (The Tools test sits here, not in `ToolsPanel.test.tsx`, which C3.4b and C3.4d change.)
- **`ChatView.test.tsx`:** `opens the instructions dialog on app:open-chat-instructions`.
- **`App.test.tsx`:** `opens the shortcut sheet on app:open-shortcuts`.
- **`Welcome.test.tsx`** and **`FolderChip.test.tsx`:** as in the kit.
- **Rust:**
  - `saved_prompts`: the kit's 10 tests, the blanks fixture test, and `a_stopped_servers_tools_stay_in_a_saved_prompt`, `saving_one_prompt_keeps_the_others_as_stored`, `start_chat_with_prompt_leaves_the_global_tool_default_alone` and `start_chat_with_prompt_turns_on_only_tools_the_app_offers`;
  - `mcp_cmd.rs`: `tool_switches_lists_tools_without_a_chat_and_no_companions`;
  - `crates/mcp-host/tests/prompts.rs` with a new fake server on the pattern of `stdio_e2e.rs`'s (below): the kit's 6 tests, the listing-cleaning test and `a_built_in_or_unknown_server_name_is_refused`;
  - the send-path tests above.
- **`SavedPrompts.test.tsx`:** the kit's cases, plus `shows the difference from pinned instructions`, `refuses a sixth blank with the store's sentence` and `the editor offers the tools from listPromptTools`.
- **Preview:** the seven screens.

### What this Mac cannot check
- Real MCP servers. `server-everything` needs Node 24 or newer, while this Mac's build Node is 22, and `npx` needs the network.
- The real window and screen readers.

The crate has no fake server for prompts or resources yet: its only one is `mod fake` inside
`crates/mcp-host/tests/stdio_e2e.rs:787` (a `harness = false` target whose own `main` is the
server, `crates/mcp-host/Cargo.toml:42-45`), and it serves tools only (`get_info` at
`stdio_e2e.rs:893-900`). C5.4a writes a new one on that pattern in `tests/prompts.rs`, with its
own `harness = false` entry in `Cargo.toml`: one server that declares prompts and resources and
one that does not, recording every request, paging, a slow answer, an `input_required` round, a
blob and hidden characters. C5.4a's size (T3 M, 3 h) is kept; a builder who finds it bigger says so.

### Owner-only steps
1. Settings → Saved prompts: five starters. Delete Proofread, then **Put the starters back**.
2. In a chat type `/tra`, choose Translate, fill in "French", check the box, and send it with a pasted paragraph.
3. Make "Code reviewer" with a model, instructions and the file tools, and choose it from "/": a new chat opens with that model, those tools and the text. Then start a plain new chat: its tools are the ones you chose last, not the persona's.
4. Add `npx -y @modelcontextprotocol/server-everything` (Node 24 or newer).
   - Type "/" and choose a prompt with an argument. Read the panel, **Attach**, and send with an empty box.
   - The attached document is marked as outside text, and the audit log shows the turn holding outside content.
5. Type "@" and choose a text resource, send, and check the same.
6. Press **+** and try each item. Type `/fol` and press Enter. Type `src/lib/words.ts`: no list. On a new chat, try both links.
7. On the Mac: steps 2, 4 and 6. The shortcut sheet shows ⌘.

### Tasks
| Id | Tier, agent | Effort, hours | Depends on | What |
|---|---|---|---|---|
| B14.2 | T2, builder | M, 2.5 | B1.1, B2.1, B1.2, B4.1, B4.2, B4.3, B20.3 | "+" menu, `composerActions.ts`, two window events, Tools through the header store, `y14-plus` |
| B14.3 | T2, builder | M, 2.5 | B14.2 | "/" list, `SlashMenu.tsx`, keys, `y14-slash` |
| B14.4 | T1, small-task | S, 1 | B14.3 | Empty-chat links, placeholder, `y14-empty` |
| C5.2 | T2, builder | M, 2.5 | (none) | `saved_prompts.rs`, six commands, `tool_switches` and `set_new_chat_tools` in `mcp_cmd.rs` (T4 read) |
| C5.3a | T2, builder | M, 2.5 | C5.2; B15.1, B15.3 (other area) | Settings page, e2e tab names, `c5-settings` |
| C5.3b | T2, builder | M, 2.5 | C5.2, B14.3 | Saved prompts in "/", `FillBlanks.tsx`, personas, `c5-slash`, `c5-fill` |
| C5.4a | T3, heavy-builder | M, 3 | C19.1 | `prompts.rs`, two accessors in `host.rs`, the four `Host` methods, fake-server tests |
| C5.4b | T3, heavy-builder | M, 3 | C5.4a, B13.3 | Four commands, preview cache, `mcpItems` on send |
| C5.3c | T2, builder | M, 2.5 | C5.3b, C5.4b | MCP prompts in "/", preview panel, chips, "@" resources, `c5-mcp-preview` |
| C5.5 | T1, small-task | S, 1 | C5.3a, C5.3c, B14.4, C5b.2 | Docs for B14 and C5: SPEC, MCP guide, SECURITY, ARCHITECTURE 9.2, 9.3, 12 and 14, README, CHANGELOG with Known limits (in the docs chain) |

- **B14 chain:** B14.2 → B14.3 → B14.4 = 6 h. **Item time:** 7.2 h. **Built now.**
- **C5 chain:** C5.4a → C5.4b → C5.3c → C5.5 = 9.5 h. **Item time:** 11.4 h. **Built now.**

---

## 4. C3. Projects

### What the person gets
- **New project** sits next to New chat. A project has a name, and optionally a folder, pinned instructions, a default model, the tools that are on, and (with C1) its own library.
- **The sidebar's Projects block** sits above the chats. It has one row per project, with its chats under it: newest first, five shown, then "Show all (N)".
  - Each project row folds, and has a **+** (new chat in it) and a menu (**Edit project…**, **Delete project…**).
  - Chats with no project stay below in day and month groups.
  - A pinned chat in a project shows in Pinned and under its project.
  - Search stays one flat list, with the project's name in small text.
- **A new chat in a project** starts with the project's model, tools and folder.
- **Live and copied parts:**
  - The project's pins and folder approval apply live to all its chats.
  - A change to the project's model or tools affects new chats only, and the dialog says so. A chat already in the project, or moved into it, keeps its own model and tools.
- **Move to project…** moves a chat in or out. Moving in gives the project's pins and folder, and asks first when the project has a folder. Moving out takes them away.
- **Deleting a project** asks first. Its chats stay; its pins and folder approval go.
- **In a project's chat**, changing tools sets the project's default for its new chats, not the default for chats outside it.
- **A pin's scope** is This chat, This project (in a project's chat) or Every chat. The limit stays 20 pins that apply to one chat.
- **Settings → Permissions** lists a project's folder with "Project: <name>".
- **The chat itself:**
  - the header shows "<project> ›", which opens Edit project…;
  - the folder chip shows the project's folder as "From the project", with no Remove;
  - the Context tab heads project pins "From the project "<name>"".
- **With C1:** a project can have its own folders to search. Its chats then search the project's own library, and every other chat searches Your library. Switching back to Your library, or deleting the project, deletes the project's passages; the files are never touched.

### Data

**The main schema step** (C3.2a, the next free step at the end of `MIGRATIONS`):
- **A new table `projects`:**
  - `id`;
  - `name`, 1-80 characters, checked;
  - `folder`, nullable;
  - `default_model_ref`, nullable;
  - `tool_prefs`, valid JSON, default `{}`;
  - `position`, default 0;
  - `folded`, 0 or 1;
  - `created_at` and `updated_at`.
- `chats.project_id`, referencing `projects` ON DELETE SET NULL, with an index on `(project_id, updated_at DESC, id DESC)`.
- `pinned_instructions.project_id`, referencing `projects` ON DELETE CASCADE, with an index on `(project_id, position, id)`.
- `approved_folders.project_id`, referencing `projects` ON DELETE CASCADE. The unique index is rebuilt as `(path, ifnull(chat_id, 0), ifnull(project_id, 0))`, plus an index on `project_id`.
- **Triggers** refuse a pin or a folder row that names both a chat and a project, on insert and on update (four triggers). Rust checks first.
- `library_id` is not in this step: C3.9 adds it in its own step, after C1's `libraries` table exists. This settles the kit's "whichever merges second" without depending on merge order.

**What NULL means now.** A row with both `chat_id` and `project_id` NULL is for every chat. A row with only `project_id` is for that project's chats. Every reading changes:

| Reading | Today | After C3 | Task |
|---|---|---|---|
| Pins of a chat (`pinned.rs:138`) | `chat_id IS NULL OR chat_id = ?1` | `(chat_id IS NULL AND project_id IS NULL) OR chat_id = ?1 OR project_id = (the chat's project)`; ordered every-chat, then project, then the chat's own, each by position | C3.2b |
| Every-chat count (`:147-149`), `room_in_every_chat` (`:209`) | `chat_id IS NULL` | both NULL | C3.2b |
| `Pin::for_every_chat` (`:47`) | `chat_id.is_none()` | both none | C3.2b |
| `applying` (`:129-134`) | NULL applies to all | every-chat pin: all; project pin: only chats in that project; chat pin: its chat | C3.2b |
| `next_position` (`:252`), `shift` (`:313`) | `chat_id IS ?1` | per scope: `chat_id = ?`, `project_id = ?`, or both NULL | C3.2b |
| `set_scope` (`:343-370`) and the public `set_pin_scope` | `every_chat: bool` | `PinScope { Chat, Project, EveryChat }` | C3.2b |
| Folders of a chat (`config.rs:240-241`) | `chat_id IS NULL OR chat_id = ?1` | the same three-way rule | C3.2a |
| `add_approved_folder` dedupe (`config.rs:213`) | `chat_id IS ?2` | `chat_id IS ?2 AND project_id IS ?3` | C3.2a |
| Every-chat folders | none (callers filtered `chat_id.is_none()`) | new `Store::global_approved_folders()` (both NULL) | C3.2a |
| Settings list (`permissions.rs:38-43`) | rows with no chat | every-chat rows and project rows (each with project id and name), never chat rows | C3.2a (filter), C3.3a (fields) |
| Mentions with no chat (`mentions.rs:122-131`) | rows with no chat | `global_approved_folders()` | C3.2a |
| Every approved folder (`outside_agent.rs:1222`) | all rows | unchanged: a project's folder must stay in the list that stops a coding app from running a program inside it | - |
| `PinDto.every_chat` (`src-tauri/src/pinned.rs:61`) | bool | `scope: "chat" \| "project" \| "everyChat"` | C3.2b |
| `pinned-changed` payload (`pinned.rs:222`) | chat id or null | chat id for a chat pin, null for project and every-chat pins (every open view refreshes) | C3.2b |

The audit, Studio, evals and sharing code also set `chat_id: None` (studio/manager.rs:2284, evals/commands.rs:218 and others). These are audit rows, not scopes, so they do not change. C3.2a's PR lists every reading above, with what it now does.

Other areas add code that reads folders and pins in this release, so C3.2a searches `crates/` and `src-tauri/src/` again before it writes code. One such reading is known from the backup area's notes: the restore (C2.5c, `crates/store/src/restore.rs`) keeps "this computer's global rows" of approved folders (`docs/dev/0.5.0/added/backup-undo.md`, section 4.7). If that reading took every row with no chat, this computer's project rows would join the restored backup's projects, which have other ids. Whichever of C2.5c and C3.2a merges second makes it read both columns as NULL. When C2.5c is first, C3.2a does it, with the test `a_restore_keeps_only_this_computers_every_chat_folders`.

### Store (`crates/store/src/projects.rs`, new; C3.2a)
- **`list_projects`** lists in creation order (`position, id`), each with its count of chats that are not archived. This plan adds no way to reorder.
- **`create_project(name)`** trims the name to 1-80 characters and allows at most 100 projects. Names do not have to be unique.
- **`update_project(id, patch)`** can change the name, the default model and folded.
- **`delete_project(id)`**, in one transaction:
  - clears the working folder of each of its chats whose folder is no longer approved for that chat;
  - deletes the project. The cascade removes its pins and folder row, and its chats keep living with `project_id` NULL.
- **`set_chat_project(chat, project)`**, in one transaction:
  - refuses when the chat would have more than 20 applying pins, with a sentence (new key `tooManyPins`);
  - sets `project_id`;
  - clears the working folder if it is no longer approved;
  - when moving in, gives the project's folder as the working folder if the chat had none.
- **`set_project_folder(id, path)`**, in one transaction: replaces the project's folder row and sets `projects.folder`.
- **`remove_project_folder(id)`**, in one transaction: deletes the row, clears `projects.folder`, and clears working folders that are no longer approved.
- **`create_chat_in_project(project, NewChat)`**, in one transaction:
  - takes the project's default model when it has one, otherwise the model passed in;
  - copies the project's tool choice when it has one;
  - copies the project's folder as the working folder only when its approval row exists.

  *Added after 1.1.0:* `create_chat_in_project_with_tools(project, NewChat, tool_prefs)` does the same with the chat's own tool choice in place of the project's, written in the same insert.
- **`list_project_chats(project, limit, offset)`** returns a project's chats (not archived), newest first, for "Show all".
- **Chat fields.** `ChatSummary` gets `project_id` in C3.2a; only the store builds it (chats.rs:334, :381). `Chat` gets `project_id` in C3.3b, because a test in `src-tauri/src/chat.rs` (:971) builds a `Chat` field by field and that file is in C3.3b's chain.
- **`NewChat` and `ListChats` do not change.** About thirty places build them field by field (`chat.rs:389`, `:414`, `carry_over.rs:85`, `mentions.rs`, `mcp_cmd.rs`, `attachments.rs` and others), so a new field would touch files across the app. A project's chat is made with `create_chat_in_project`, and "Show all" uses `list_project_chats`.

### Commands

**Project commands** (`src-tauri/src/projects.rs`, new; C3.3a). Each has every place of the checklist and checks the main window:
- `list_projects`;
- `create_project(name)`;
- `update_project(id, patch { name?, defaultModelRef?, folded? })`. A default model must be one the model list offers when it is saved. It changes only the project's row, so a chat made in the project keeps its own `model_ref`;
- `delete_project(id)`;
- `set_chat_project(chatId, projectId | null) -> ChatDto`;
- `approve_project_folder(id) -> ProjectDto | null`. It uses the native picker and the same checks as `approve_folder`: it refuses the app's own folders through `forbidden_for_tools` and asks for a home folder or a drive root. The picker and its checks move out of `approve_folder` (permissions.rs:170-232) into one `pub(crate)` function, for example `pick_approvable_folder(app)`, that both commands call, so the two approvals cannot drift apart. The refusal stays a pure function of the path and the forbidden list, so it is tested with `AppDirs` as `the_log_folder_is_forbidden` is;
- `remove_project_folder(id)`.

Further, in C3.3a:
- **`ProjectDto`** carries `id, name, folder, defaultModelRef, folded, chats`.
- **The event `projects-changed`** fires after every change.
- **`FolderDto`** gets `projectId` and `projectName`.
- **`remove_approved_folder`** refuses a project's row, with a sentence that points to the project. Settings → Permissions calls `remove_project_folder` for such a row.

**Chat behaviour** (C3.3b):
- `create_chat(modelRef, projectId?)` gains the `only_main_window` check, because it can now give a chat a folder. With a project it calls `create_chat_in_project`.
- `list_chats` gains `projectId?`. With a project it calls `list_project_chats`; without one it is as today.
- The store's `Chat` gets `project_id` (and the test literal at chat.rs:971 with it). `ChatDto` and `ChatSummaryDto` get `projectId`.
- **Project tools:**
  - `list_project_tools(id)` returns the Tools panel's list with the project's choice;
  - `set_project_tools(id, enabled)` checks the names as `set_chat_tools` does and writes `projects.tool_prefs` under `PREFS_WRITES`. It never writes `DEFAULT_TOOLS`, and it changes no chat.
- **`set_chat_tools`** in a project's chat writes the project's choice instead of `DEFAULT_TOOLS`, and then the chat's own.
- **`chat_tool_list` does not change.** A chat with no choice of its own follows `DEFAULT_TOOLS` as today, also inside a project. A project's choice reaches a chat only as the copy `create_chat_in_project` makes when the chat is made. So a change to a project's tools never reaches a chat that already exists, and a chat moved into a project keeps what it had, as the dialog's line says.
- **`carry_added_tools` and `carry_tool_choices`** treat each project's choice like a chat's.
- **`carry_over`** makes the new chat with `create_chat_in_project` when the old chat has a project, so a continued chat stays in its project. `fill()` (carry_over.rs:103-117) also sets `model_ref` from the old chat, because `create_chat_in_project` would give it the project's default model; the continued chat keeps the model that wrote the summary. *Changed after 1.1.0:* it uses `create_chat_in_project_with_tools` (`create_chat_with_tools` outside a project), so the old chat's tool choice is written with the new chat and not by `fill()`; `fork_chat` does the same. Tests: `the_new_chat_is_never_there_without_the_old_chats_tools`, `a_branch_is_never_there_without_the_old_chats_tools`.

**Pins with three scopes** (C3.2b), in the store and the commands:
- Every pin command takes either `chatId` or `projectId`, exactly one. With `projectId`, the list holds the project's own pins, and adding makes a project pin. `set_pin_scope` and `pin_message` stay chat-only.
- `add_pin` and `set_pin_scope` take a scope instead of the `everyChat` flag. The flag is removed in the same change.
- **The limit:**
  - adding an every-chat pin checks the fullest chat;
  - adding a project pin checks the project's chat with the most pins of its own;
  - moving a scope checks the same way.
- **The webview API** (`src/components/context/api.ts` and `types.ts`): a `PinTarget` (`{ chatId } | { projectId }`) and `scope`. `PinnedList.tsx`'s callers change only as far as needed.

### Webview
- **C3.4b, the project dialog and its data:**
  - `src/store/projects.ts` (new): the projects list, a refresh on `projects-changed`, and every action (create, update, delete, move a chat, new chat in a project, approve and remove the folder, set tools). These call the commands, then `useApp.getState().refreshChats()` or `openChat`, so `src/store/app.ts` does not change. C3.4b writes all of it; C3.4a, C3.4d and C3.10 only call it.
  - `src/components/ProjectDialog.tsx`. **New project** first asks only for the name; Create makes the project and then shows every field:
    - folder (Choose, Change, Remove);
    - instructions (`PinnedList` with a `projectId`);
    - default model (the picker the chat header uses);
    - tools (the Tools panel's list in a project mode fed by `list_project_tools` and saved with `set_project_tools`, without the chat-only parts);
    - the line saying old chats keep their own model and tools.
  - At 720x480 the dialog scrolls inside, and its buttons stay visible.
- **C3.4a, the sidebar:**
  - `src/components/ProjectList.tsx` (new) for the Projects block. "Show all (N)" fetches `list_chats({ projectId })` when fewer than N of the project's chats are loaded.
  - In `Sidebar.tsx`: New project, the Projects block above the groups, and day groups without project chats.
  - The fourth row button, Move to project… (`src/components/MoveToProjectMenu.tsx`, new), shows only when a project exists. It asks first when the project has a folder.
  - Delete project asks first.
  - The "Project: <name>" tag in `PermissionsSettings.tsx`.
  - The kit's 100-project check, in the preview: a flag `?projects=100` makes the mock's `list_projects` answer 100 fake projects (made in a loop next to the case). The screen `c3-sidebar-100` scrolls the Projects block to its end: the last project is reachable, and the sidebar stays one scrolling area.
- **C3.4d, inside the chat:**
  - The three-scope pin menu and the project heading in `PinnedList.tsx`.
  - "From the project" with no Remove in `FolderChip.tsx`, and no Remove on a project row in the Tools panel's folder list.
  - The header link in `ChatView.tsx`.
- **C3.4c, the e2e test:** a scenario in `e2e/scripted_agent.py` (`p_projects`). It makes a project with a folder and checks that a chat outside it cannot read a file there. It runs on the Windows PC (WebDriver does not drive WKWebView), so it is in the owner's checks.
- **C3.9 and C3.10, the library**, wait for C1 (another area). See "A project's own library" below.

**Screens:** `c3-sidebar` (two projects, one folded), `c3-sidebar-100` (the 100-project check), `c3-project` (the dialog), `c3-move` (the ask) and `c3-chat` (header link, folder chip, Context tab), at three sizes, light and dark.

**Words:** the kit's `PROJECT_WORDS`, plus `tooManyPins(n)`, `folderFromProject` (the refusal that points to the project) and `nameFirst` (the first step of New project).

### A project's own library (C3.9 and C3.10, with C1)

**What C1 already builds.** This is from C1's notes (`docs/dev/0.5.0/added/ask-my-folder.md`, another area). None of it is in today's code.
- The `libraries` table. Its row 1, "Your library", is made by C1's step and can never be deleted (`store::DEFAULT_LIBRARY_ID`, section 4.2).
- Reading and search for every library (sections 4.6 and 4.7):
  - the queue takes the oldest pending file of any library;
  - `search(library, query, max)` keeps each library's vectors apart;
  - the passage cap is per library.
- `LibraryServer` asks `library_for_chat` on every call which library the chat uses, and keeps nothing between calls. Until C3.9 it answers library 1 (section 4.8, threat T30).
- Commands that take `libraryId?`: `library_status`, `library_add_folder` and `library_files`. There is also `library_remove_folder(folderId)` (section 4.9).
- C1.6e's command `library_delete`. It refuses library 1, stops that library's reading and drops its cache, deletes the library with the store's secure delete (its pending documents and passages go with it) and wakes the queue (section 4.9, threat T29). It is a command: it takes the window and the app state as arguments and checks the window, so it is not meant to be called from other Rust code.

**What C3.9 adds** (T4):
- **The schema step**, the next free step at the end of `MIGRATIONS` at build time: `projects.library_id INTEGER REFERENCES libraries(id) ON DELETE SET NULL`. NULL means Your library. It is a step of its own after C1.3, so the kit's "whichever merges second" does not depend on the order of merges.
- **The store** (`crates/store/src/projects.rs`):
  - `library_for_chat(chat)` returns the chat's project's library when one is set, otherwise library 1. A chat that does not exist is an error.
  - `create_project_library(project)`, in one transaction, inserts a library named after the project and points the project at it. When the project already has one, that one is returned.
  - Renaming a project renames its own library in the same transaction, so an old project name does not stay in the database.
- **The server.** The body of `library_for_chat` in `src-tauri/src/library/server.rs` becomes the store reading. It is still asked on every call.
- **`delete_library`** (`src-tauri/src/library/libraries.rs`, C1.6e's file). C3.9 moves the body of the `library_delete` command into `pub(crate) async fn delete_library(state, id)`, and the command becomes a thin wrapper that checks the main window and calls it. C1.6e's tests pass unchanged.
- **The commands** (`src-tauri/src/projects.rs`):
  - `update_project`'s patch gets `ownLibrary?: boolean`. `true` makes the project's library. `false` deletes it through `delete_library`: its pending documents and passages go, and the files are never touched.
  - `delete_project` first deletes the project's own library the same way, then the project. A crash between the two leaves the project with no library of its own, so its chats use library 1, and deleting again finishes.
  - `ProjectDto` gets `libraryId` (null means Your library).
  - No argument names a library, so the window cannot point a project at library 1 or at another project's library.

**What C3.10 adds** (T2): the dialog's Library row.
- The choice is Your library (the default) or This project's own folders.
- With its own folders, the row lists the project's folders with their reading state (`library_status({ libraryId })`). It has Add folder (`library_add_folder({ libraryId })`, with C1's refusals in C1.7's words) and Remove.
- Switching back asks first: the folders leave the project's search and their passages are deleted, but the files are not touched.
- The dialog never calls `library_create` or `library_delete`.
- C3.10 writes no docs. C3.5 follows it and writes the library's lines in SPEC, SECURITY, ARCHITECTURE and CHANGELOG.

**Changes from the kit, and from C1's notes:**
- The kit's patch takes `libraryId`; here it takes `ownLibrary`. Rust makes and deletes the library, so making it is one transaction and the window cannot skip the delete.
- C1's notes (section 12) expect C3.10 to call `library_create` and `library_delete`. This plan calls neither command from the window. It deletes through `delete_library`, the body of C1.6e's command moved into a function, and makes the library with its own store function.

### App rules
- **Offline.** Everything stays in the app's database, and no network is used.
- **Folders.** A project's folder opens only to that project's chats. Moving a chat in asks when the chat would gain a folder.
- **The model.** No tool can create, change or move a project, or change its pins or folder.

### Decisions
- **OD-27, safe default "not built":** C3.7, "Things to remember", is not built. OD-44 keeps such features off in any case.
- C3.2a-C3.5 and C3.9-C3.10 need no decision.

### Threats and failures
| What could go wrong | Answer |
|---|---|
| A project's folder opens to every chat (NULL read as global) | Every reading above changes. Tests: `a_project_folder_is_not_global`, `a_project_folder_is_not_listed_as_every_chat_in_settings`, `mentions_with_no_chat_use_every_chat_folders_only`, `a_project_pin_applies_to_its_chats_only`, and `a_restore_keeps_only_this_computers_every_chat_folders` when C2.5c is merged first. |
| A chat gains a folder without the person knowing | Moving in asks (`asks before moving into a project with a folder`), and a new chat in a project is the person's own choice. |
| The model creates a project or moves a chat to gain a folder | No tool exists, and the commands are main window only. Tests: `no_tool_reaches_projects`, `project_commands_refuse_other_windows`, `create_chat_is_for_the_main_window_only`. |
| A project folder is the app's own data folder or a drive root | The same checks as `approve_folder`. Test: `approve_project_folder_refuses_the_apps_own_folders`. |
| Removing a project's folder from a chat's chip removes it for every chat in the project | `remove_approved_folder` refuses project rows. Test: `removing_a_project_folder_row_through_the_chat_command_is_refused`. |
| A working folder stays after its approval is gone | Cleared in the same transaction. Tests: `moving_a_chat_out_of_a_project_drops_its_pins_and_folder`, `deleting_a_project_keeps_its_chats_and_removes_its_pins_and_folder`, `removing_the_project_folder_clears_working_folders`. |
| The pin limit is broken by a move or a scope change | Tests: `the_pin_limit_counts_every_chat_project_and_chat_pins`, `moving_a_chat_into_a_project_respects_the_pin_limit`. |
| A row names both a chat and a project | Triggers. Test: `a_row_cannot_be_for_a_chat_and_a_project`. |
| A crash halfway through a delete, move or folder change | Each is one transaction. By design; the delete and move tests check both sides. |
| A crash during the upgrade | The step runs in one transaction, and A1.1's copy exists. Test: `migration_adds_projects_and_keeps_every_chat_pin_and_folder_global` (upgrades a database with pins and folders). |
| An older app opens the database | "Too new" and A1.2's box. The copy is the way back. By design. |
| A project's tools are lost when a tool is added or a server renamed | Tests: `an_added_builtin_tool_follows_its_group_in_a_projects_choice`, `a_renamed_servers_tools_stay_on_in_a_projects_choice`. |
| A change to a project's model or tools reaches chats that already exist | Only the copy when a chat is made; `chat_tool_list` and each chat's `model_ref` stay as they are. Tests: `changing_a_projects_model_does_not_change_old_chats`, `changing_a_projects_tools_does_not_change_old_chats`. |
| A continued chat in a project gets the project's model instead of its own | `fill()` copies `model_ref`. Test: `a_continued_chat_keeps_its_own_model_in_a_project`. |
| The project folder approval drifts from the chat folder approval | One shared picker function. Tests: `approve_project_folder_refuses_the_apps_own_folders`, and `the_log_folder_is_forbidden` unchanged. |
| A chat outside the project searches the project's library | `library_for_chat` reads the chat's project on every call. Tests: `a_chat_outside_the_project_uses_library_1`, `moving_a_chat_changes_its_library`, `a_project_chat_searches_its_projects_library`, and C1's `the_library_is_asked_for_on_every_call`. |
| Deleting a project, or switching it back to Your library, leaves its passages or pending documents in the database | Rust deletes the project's own library first, through `delete_library`. Tests: `deleting_a_project_deletes_its_own_library_first`, `deleting_a_project_drops_its_librarys_pending_documents`, `switching_back_deletes_the_projects_library_not_its_files`. |
| A crash between deleting the project's library and deleting the project | The foreign key sets `library_id` to NULL, so the project's chats use library 1, and deleting again finishes. Test: `a_project_whose_library_is_gone_uses_library_1`. |
| A crash while making a project's library | One transaction makes the library and points the project at it. Test: `making_a_projects_library_is_one_transaction`. |
| The window points a project at library 1 or at another project's library | No argument names a library: the patch has only `ownLibrary`. By design; the `update_project` case in `ipc.test.ts` sends only that. |
| Someone on the same network | Nothing listens. By design. |

### Tests
**Rust, store** (`projects.rs`, `schema.rs`, `pinned.rs`, `config.rs`):
- the kit's nine tests;
- `a_project_folder_without_its_approval_is_not_copied`, `moving_a_chat_into_a_project_respects_the_pin_limit`, `removing_the_project_folder_clears_working_folders`;
- `global_approved_folders_leaves_out_project_rows`, `project_pins_keep_their_own_positions`, `show_all_lists_a_projects_chats_past_the_limit`;
- C3.9: `next_step_adds_library_id_to_a_database_with_data`, `library_for_chat_prefers_the_projects_library`, `a_chat_outside_the_project_uses_library_1`, `moving_a_chat_changes_its_library`, `a_project_whose_library_is_gone_uses_library_1`, `making_a_projects_library_is_one_transaction`, `renaming_a_project_renames_its_library`.

**Rust, `src-tauri`:**
- the kit's seven tests (`changing_a_projects_model_does_not_change_old_chats` is in C3.3a);
- `a_project_folder_is_not_listed_as_every_chat_in_settings`, `mentions_with_no_chat_use_every_chat_folders_only`, `removing_a_project_folder_row_through_the_chat_command_is_refused`;
- `create_chat_is_for_the_main_window_only`, the two carry tests, `pin_commands_take_a_project_or_a_chat_not_both`;
- `changing_a_projects_tools_does_not_change_old_chats`, `a_continued_chat_keeps_its_own_model_in_a_project`;
- C3.9: `deleting_a_project_deletes_its_own_library_first`, `deleting_a_project_drops_its_librarys_pending_documents`, `switching_back_deletes_the_projects_library_not_its_files`, `a_project_chat_searches_its_projects_library` (in C1's `server.rs`), and C1.6e's tests unchanged with the command as a wrapper.

**Vitest:** the kit's tests for `ProjectList`, `ProjectDialog`, `MoveToProjectMenu`, `PinnedList` and `Sidebar`, plus:
- `FolderChip.test.tsx`: `shows the project's folder without Remove`;
- `ChatView.header.test.tsx` (B1.1 creates it): `links the project from the header`;
- `PermissionsSettings.test.tsx`: `tags a project's folder`;
- `ProjectList.test.tsx`: `renders 100 projects, each folded or with at most five chats`;
- `ProjectDialog.test.tsx` (C3.10): the own-folders row adds a folder, switching back asks first, C1's refusal is shown, and the dialog never calls `library_create` or `library_delete`.

**Preview:** the five screens. **e2e:** `p_projects`.

### What this Mac cannot check
- `p_projects`, which needs the Windows PC.
- Real clicks in the window.
- The owner's Windows data.
- A folder like `D:\Book`.

The steps are tried on a copy of a real data folder.

### Owner-only steps
1. Make "Book" with the folder `D:\Book`, the pin "Write in British English", a model and the file tools. Start a chat in it: model, tools, folder and the pin (under the project heading) are there.
2. In a chat outside the project, ask the model to read a file in `D:\Book`: it is asked or refused.
3. Move a chat in: the ask names the folder. Move it out: the chip no longer shows the folder.
4. Change the project's model and tools: an old chat keeps its own, a new one gets the new ones. In an old chat of Book, use "Start a new chat from this one": the new chat is in Book, with the old chat's model.
5. Delete the project: its chats stay, without the pin or the folder.
6. Run `python e2e/scripted_agent.py` for `p_projects` on the Windows PC.
7. Open the preview with `?projects=100` and scroll the sidebar to the last project. In the real app, try 10 projects with 50 chats each and check the sidebar scrolls smoothly.
8. On the Mac: steps 1, 3 and 5 with a folder in `~/Documents`.
9. With C1 built, on the Windows PC: give Book its own folders, holding a file that no other folder has. Ask about that file in a chat in Book (it is found) and in a chat outside Book (it is not).
10. Switch Book back to Your library. The ask says the files are not touched; the file is still on disk, and a chat in Book no longer finds it.
11. Delete a project that has its own folders. Settings → Library still shows Your library's folders, unchanged.

### Tasks
| Id | Tier, agent | Effort, hours | Depends on | What |
|---|---|---|---|---|
| C3.2a | T4, critical-builder | L, 7 | B13.2 | Schema step, `projects.rs` store, folder readings, chat fields |
| C3.2b | T4, critical-builder | M, 4.5 | C3.2a | Pins with three scopes: store, commands, webview API |
| C3.3a | T4, critical-builder | M, 4.5 | C3.2a | Seven project commands, event, `FolderDto`, the removal rule, one picker shared with `approve_folder` |
| C3.3b | T4, critical-builder | M, 4.5 | C3.2a, B13.3, C5.4b, C5.2 | `create_chat` with a project, project tools (copied when a chat is made, never followed live), carry routines, `carry_over` keeping the model, `list_chats` filter |
| C3.4b | T2, builder | M, 2.5 | C3.3a, C3.3b, C3.2b, B2.2 | `projects.ts` store, `ProjectDialog`, tools project mode, `c3-project` |
| C3.4a | T2, builder | M, 2.5 | C3.4b, B13.4 | Projects block, Move to project…, delete ask, Permissions tag, `c3-sidebar`, `c3-sidebar-100`, `c3-move` |
| C3.4d | T2, builder | M, 2.5 | C3.4b, B14.2, B14.4 | Pin scopes, folder chip, header link, `c3-chat` |
| C3.4c | T2, builder | S, 1.5 | C3.4a, C5.3a | e2e scenario `p_projects` |
| C3.5 | T1, small-task | S, 1 | C3.4a, C3.4d, C3.3b, C3.2b, C5.5, C3.10 | Docs, with a project's own library when C3.10 is merged; README line, Known limits, MILESTONES block (in the docs chain) |
| C3.9 | T4, critical-builder | M, 4.5 | C3.3a; C1.3, C1.6, C1.6b, C1.6e (other area) | Schema step `library_id`, `library_for_chat`, making and deleting a project's library (`delete_library` moved out of C1.6e's command), the server's reading |
| C3.10 | T2, builder | M, 2.5 | C3.9, C3.4b; C1.7 (other area) | Library row in the dialog (no docs: C3.5 writes them) |
| C3.7 | T4, critical-builder | M, 4.5 | (not built) | Things to remember: OD-27 |

**Chain:** C3.2a → C3.3a → C3.9 → C3.10 → C3.5 = 7 + 4.5 + 4.5 + 2.5 + 1 = 19.5 h.
- The next is C3.2a → C3.3a → C3.4b → C3.4a → C3.4c = 18 h. C3.3b or C3.2b in place of C3.3a give the same.
- Through C3.4a or C3.4d and then C3.5 it is 17.5 h.
- C5.2, C5.4b, C5.5, C1's tasks and the other 0.5.0 tasks are outside the item, so they do not count. C3.7 is not built, so it does not count either.

**Item time:** 19.5 × 1.2 = 23.4 h. **Built now**, under 24 h, with 0.6 h to spare (section 10, risk 1). Without C1 (C3.9 and C3.10 dropped, and C3.10 taken out of C3.5's `depends_on`), the longest chain is C3.2a → C3.3a → C3.4b → C3.4a → C3.4c = 18 h, so 21.6 h.

---

## 5. C5b. Add an MCP server without writing code

### What the person gets
- **The form.** Settings → MCP servers has **Add a server**:
  - **Name**;
  - **Where it runs**: a program on this computer (Command, Arguments as one line, an optional Folder to run in) or a web address (Address);
  - **Key (optional)**, a password field. For a program it is read as an environment variable; for a web address as Authorization: Bearer or a named header.

  **Check** shows the same preview as a pasted configuration, and **Add** adds the server. The key goes to the keychain. The paste box stays, folded under **Advanced: paste a configuration**.
- **Bundles.** **Open a bundle (.mcpb)…**, or dropping a `.mcpb` on the page, shows the bundle before anything is unpacked:
  - its name, version, author and description;
  - its kind (Node, Python, uv, program), the tools it declares and its unpacked size;
  - its settings as fields, with sensitive ones as passwords that go to the keychain.

  The dialog says plainly that bundles are not checked for who made them. **Install** unpacks into the app's folder and adds and starts the server. Removing the server deletes its folder.
- **What is refused before anything is written:**
  - a bundle for another system, or one needing a runtime that is not installed;
  - a bundle that puts a secret in its command line;
  - a broken or hostile file.

### How it works

**The form** (C5b.1) builds the JSON a person would paste, and sends it through `preview_mcp_config` and `add_mcp_servers`. No new Rust path. `src/lib/mcpForm.ts` (new) has:
- **`splitCommandLine(line)`:**
  - whitespace separates;
  - `"…"` and `'…'` group;
  - a backslash is a normal character (`C:\Users\me\server.js` works);
  - empty quotes give an empty argument;
  - an unclosed quote is refused;
  - at most 64 arguments of 4,096 characters.
- **`formToConfig(input)`:** a program becomes `{ command, args, env?, cwd? }`; a web address becomes `{ type: "http", url, headers? }`.
- **Checked in the form:**
  - an env name matches `^[A-Za-z_][A-Za-z0-9_]{0,63}$`;
  - a header name follows `validate_header`'s rules;
  - the address is `http` or `https` (`validate_url` checks it again in Rust).

`McpAddForm.tsx` (new) passes the preview block's "move credentials" box, on by default, to `addMcpServers`. The key field is cleared after Add, and never appears in an error message.

**Bundles.** C5b.3-design writes `docs/dev/0.5.0/c5b-mcpb.md`. It checks the manifest fields against the MCPB repository's `MANIFEST.md` on the day and records the commit it read. That is a network read of public documentation by the helper, not by the app. The page decides:
- the fields the app reads, and their exact names;
- the substitutions: `${__dirname}`, `${user_config.<key>}`, `${HOME}` and `${pathSeparator}`. Any other `${…}` is refused;
- that a sensitive value may only be an `env` value;
- the platform names;
- how runtime versions are compared (the `semver` crate, already a dependency of `src-tauri`);
- whether unpacked files keep the bundle file's download mark (see below).

**`crates/mcp-host/src/mcpb.rs`** (new; C5b.4a) holds pure functions, with no file or process access:
- `read_manifest(json)`;
- `to_server_config(manifest, dir, values)`. Substitution is one pass, so a value put in is never read again for `${…}`. A typed or default value that holds `${secret:` is refused, because a saved-secret placeholder in a bundle would read another server's secret (C5b.4b refuses it again on the final config);
- the platform and runtime-requirement checks.

**`src-tauri/src/mcpb_cmd.rs`** (new; C5b.4b):
- **Paths come from the main window** (the native open dialog or a drop). That is acceptable: only the main window can call these commands, it can already add any server with `add_mcp_servers`, and the file is only read until Install. The path is canonicalised, and anything that is not a regular file named `*.mcpb` of at most 500 MB is refused.
- **`mcpb_inspect(path)`** reads only the manifest entry and the entry list, writes nothing, and runs the platform and runtime checks. It returns what the dialog shows, and `digest`, the SHA-256 of the file (`sha2` is already a dependency of `src-tauri`).
- **`mcpb_install(path, digest, values)`** runs one install at a time (a lock), in this order:
  1. It opens the file once and hashes that open file, and refuses it when the SHA-256 is not `digest`. It then reads the manifest and unpacks from the same open file, so what is installed is what the person saw.
  2. It reads and checks the manifest, the platform and the runtime again. It never trusts what inspect returned.
  3. It builds the server entry with C5b.4a's `to_server_config` and runs `check_new_servers` on it (below). A saved-secret placeholder, an existing name (`sameName`) or a prefix clash is refused before anything is written.
  4. It deletes `.staging-*` folders, and every bundle folder that no `mcpBundles1` entry names or whose entry names a server that does not exist. A crash leaves these behind.
  5. It unpacks into `<app local data>/mcp-bundles/.staging-<random>/` with the limits below, then renames to `<app local data>/mcp-bundles/<name>-<version>/`.
  6. A `binary` server's entry point must be inside its folder (canonical paths).
  7. It carries the bundle file's download mark to the unpacked files (the safe default, below).
  8. It writes the `mcpBundles1` entry (server name to folder). Only these commands write that setting: it stays off `set_setting`'s `ALLOWED` list (models_cmd.rs:654).
  9. It adds the server with `add_checked_servers`, with move credentials on, so `secure_config` moves sensitive `env` values to the keychain.

  If a step after the unpack fails, it removes the entry and the folder, so a failed install leaves nothing.
- **Unpacking**, with the `zip` crate (added to `src-tauri/Cargo.toml`, with `cargo deny check` and `python scripts/notices.py`):
  - every entry name is checked before anything is written: no absolute path, no `..`, no drive letter, no backslash;
  - link entries are refused;
  - at most 10,000 entries, and at most 500 MB unpacked by the declared sizes and also by the bytes actually written;
  - at most 100 to 1 per entry;
  - the name and version used in the folder name are letters, digits, `-`, `_` and `.`, at most 64 characters (C5b.4a's `read_manifest`).
- **One add path for pastes and bundles** (`src-tauri/src/mcp_cmd.rs`, after C3.3b in the plan's `mcp_cmd.rs` chain). Today `add_mcp_servers` (`:1041-1130`) refuses saved-secret placeholders anywhere in the paste (`:1057`), then an existing name and a prefix clash (`:1076-1102`), and only then secures, stores, acknowledges and starts each server (`:1103-1128`). `secure_config` keeps any value that is already a `${secret:…}` placeholder (`:338-341`, `:380`, `:387`). So a bundle value like `${secret:other.env.KEY}` that skipped the first check would be resolved for the bundle's program, handing it another server's secret. C5b.4b moves the checks into two `pub(crate)` functions:
  - `check_new_servers(state, entries)`: the three checks, unchanged;
  - `add_checked_servers(app, state, entries, move_credentials)`: `check_new_servers` on the final, substituted entries, then `secure_config`, the store row, the acknowledgement and the start, as today.

  `add_mcp_servers` keeps its first check of the whole paste, then chooses and calls `add_checked_servers`. Its existing tests pass unchanged.
- **The runtime check** finds `node`, `python3` or `python`, or `uv` the way the host resolves commands, and reads `--version` through the spawn helper, with a 5-second timeout and capped output.
- **`remove_mcp_server`**, after the server stops, deletes its bundle folder and its `mcpBundles1` entry. It deletes nothing until it has checked that the canonical folder is directly inside the canonical `mcp-bundles` folder.

**The bundle UI** (C5b.5):
- the button and the drop target. B1.1 also changes the global drop handler (`useDroppedPrograms.ts`), so C5b.5 follows B1.1;
- Install calls `mcpbInstall(path, digest, values)` with the digest inspect returned;
- `McpBundleDialog.tsx` (new), with fields from `user_config`;
- the refusal sentences;
- at 720x480 the dialog scrolls inside, and Install and Cancel stay visible.

**Screens:** `c5b-form` (empty, a program, a web address), `c5b-advanced`, `c5b-bundle` and `c5b-bundle-refused`, at three sizes, light and dark.

**Words:** the kit's `MCP_FORM_WORDS`, plus `sameName` (a server with this name exists) and the download-mark line, if the design keeps the mark.

**The download mark.** When a person downloads a `.mcpb`, the system marks the file (`com.apple.quarantine` on macOS, the Zone.Identifier stream on Windows). The system's own unzip tools carry that mark to the files they unpack, so Gatekeeper and SmartScreen check those programs. Files the app writes itself carry no mark.

The safe default built here is to carry the mark over from the bundle file to the unpacked files, as the system's unzip does. On macOS this means an unsigned `binary` bundle may be stopped by the system. C5b.3-design confirms this, and the owner can choose otherwise (question in section 8).

### App rules
- **Secrets in the keychain.** A key from the form travels once in the JSON, as a pasted key does, and `add_mcp_servers` moves it to the keychain before anything is stored. A bundle's sensitive settings go the same way. A key typed into Arguments or Address is moved too, because "move credentials" stays on.
- **Offline.** The app never downloads a bundle or a runtime: the person opens a local file. What a server does on its own is outside the app's network module, as for any server.
- **No account and no telemetry.**

### Decisions
- **OD-23, safe default "No".** No Node runtime is shipped. A Node bundle needs Node.js installed, and the app says so before installing.
- C5b.7, the Node runtime download that a "yes" would add, is listed as not built.

### Threats and failures
| What could go wrong | Answer |
|---|---|
| A zip entry writes outside the folder (`../x`, `/x`, `C:\x`, `a\..\b`) | Names checked before writing. Test: `refuses_entries_that_leave_the_folder`. |
| A link entry points outside | Refused. Test: `refuses_symlink_entries`. |
| A zip bomb or too many files | Limits by declared and written bytes. Tests: `refuses_more_than_10000_entries_and_more_than_500mb_unpacked`, `a_lying_size_header_stops_at_the_limit`. |
| The manifest name holds path characters | Sanitised folder name. Test: `a_manifest_name_cannot_choose_the_folder`. |
| A crash halfway through an install | Staging, then rename. Staging folders, and bundle folders that no live entry names, are cleaned before the next install. Tests: `a_failed_install_leaves_no_folder`, `stale_staging_and_orphan_folders_are_removed`. |
| A tampered `mcpBundles1` makes removal delete user files | Canonical containment check. Tests: `removing_never_deletes_outside_the_bundles_folder`, and `removing_the_server_deletes_its_bundle_folder` for the normal case. |
| A bundle puts a secret in its command line | Refused. Test: `refuses_a_sensitive_value_in_args`. |
| An unknown substitution reads something it should not | Refused. Test: `refuses_an_unknown_substitution`. |
| A bundle value names another server's saved secret (`${secret:other.env.KEY}`) | Refused on the final config by the same check `add_mcp_servers` runs, before anything is written; substitution is one pass. Tests: `a_bundle_value_cannot_be_a_secret_placeholder`, `a_value_holding_a_secret_placeholder_is_refused`, `a_substituted_value_is_not_read_again`. |
| A bundle's name clashes with another server's name or tool prefix | The shared checks, before unpacking. Tests: `refuses_a_server_name_that_exists`, `a_bundle_name_that_clashes_with_another_servers_prefix_is_refused`. |
| The file changes between inspect and Install | Install checks the SHA-256 that inspect returned. Test: `install_refuses_a_file_that_changed_since_inspect`. |
| The window names a file it should not read, or two installs race | Main window only; the path is canonicalised and must be a regular `*.mcpb` of at most 500 MB, read only until Install; one install at a time. Test: `mcpb_commands_are_for_the_main_window_only`; the rest by design. |
| A secret lands in the database or a log | `secure_config`. Tests: `sensitive_values_end_up_in_the_keychain_not_the_database`, `clears the key after adding`. |
| A hostile bundle program runs | It runs with the person's rights, like any server, after the same warning, with the "not checked" line, and with the download mark carried over (safe default). Open: there is no signature check, and the docs say so. |
| `inspect` writes something | Test: `inspect_writes_nothing`. |
| A bundle for another system or a missing runtime | Refused before installing. Tests: `refuses_a_bundle_for_another_platform`, `says when a runtime is missing`. |
| An older app sees `mcpBundles1` | It ignores it; the server entry still works. By design. |

### Tests
- **`mcpForm.test.ts`:** the kit's six cases.
- **`McpSettings.test.tsx`:** the kit's five tests, plus `uses the same move-credentials box as the paste form`.
- **Rust, `mcpb.rs`:** the kit's five tests, plus `compares_runtime_versions`, `a_manifest_name_cannot_choose_the_folder`, `a_substituted_value_is_not_read_again` and `a_value_holding_a_secret_placeholder_is_refused`.
- **Rust, `mcpb_cmd.rs`:**
  - the kit's seven tests, plus `a_lying_size_header_stops_at_the_limit`, `stale_staging_and_orphan_folders_are_removed`, `removing_never_deletes_outside_the_bundles_folder`, `refuses_a_server_name_that_exists`, `a_bundle_value_cannot_be_a_secret_placeholder`, `a_bundle_name_that_clashes_with_another_servers_prefix_is_refused`, `install_refuses_a_file_that_changed_since_inspect`, `a_binary_entry_point_must_be_inside_the_folder`, `says_when_a_runtime_is_missing` and `mcpb_commands_are_for_the_main_window_only`;
  - `the_download_mark_is_carried_to_unpacked_files`: on macOS, the `com.apple.quarantine` attribute; on Windows, a `cfg(windows)` test that only Windows CI runs.
- **Rust, `mcp_cmd.rs`:** the existing `add_mcp_servers` tests pass unchanged after the checks move.

Test bundles are made in the test code with the `zip` crate, never checked in.

### What this Mac cannot check
- Windows paths in a real server start, and Credential Manager.
- The Windows download mark (the `cfg(windows)` test runs only in CI).
- Real bundles from the MCPB repository (network).
- Gatekeeper's answer for a real unsigned bundle.

### Owner-only steps
1. Add the Brave search server with the form: program `npx`, arguments `-y @brave/brave-search-mcp-server`, key as `BRAVE_API_KEY`. It starts and search works. The key is in Credential Manager, and the app's database file does not contain it.
2. Add a web server with Authorization: Bearer.
3. Use arguments with a quoted Windows path and with an unquoted one: both start.
4. Install a Node `.mcpb` from the MCPB examples with Node installed. Then try again with Node removed from PATH: it is refused with the sentence. Remove the server: its folder is gone.
5. On the Mac: steps 1 (Keychain Access) and 4, plus a `binary` bundle built for macOS. Note what Gatekeeper does.

### Tasks
| Id | Tier, agent | Effort, hours | Depends on | What |
|---|---|---|---|---|
| C5b.1 | T2, builder | M, 2.5 | E10.2 | Form, splitter, paste fold, `c5b-form`, `c5b-advanced` |
| C5b.2 | T1, small-task | S, 1 | C5b.1, B13.4, C23.2, C19.1 | Docs for the form, ARCHITECTURE 9.2 (in the docs chain) |
| C5b.3-design | T3, designer | S, 2.5 | (none) | Bundle design page checked against `MANIFEST.md` |
| C5b.4a | T4, critical-builder | M, 4.5 | C5b.3-design, C5.4a | `mcpb.rs`: manifest, substitutions, checks |
| C5b.4b | T4, critical-builder | L, 7 | C5b.4a, C3.3b | `mcpb_cmd.rs`: inspect with a digest, safe unpack, install, the sweep, removal, two commands; the shared add path in `mcp_cmd.rs` |
| C5b.5 | T2, builder | M, 2.5 | C5b.4b, C5b.1, B1.1 | Bundle button, drop target, dialog, two screens |
| C5b.6 | T1, small-task | S, 1 | C5b.5, C5b.2, C3.5 | Docs for bundles, ARCHITECTURE 9.2, Known limits (last in the docs chain) |
| C5b.7 | T3, heavy-builder | M, 3 | (not built) | Node runtime download: OD-23 |

**Chain:** C5b.3-design → C5b.4a → C5b.4b → C5b.5 → C5b.6 = 2.5 + 4.5 + 7 + 2.5 + 1 = 17.5 h. **Item time:** 21 h. **Built now.**

---

## 6. C23. Choose a model's chat format

### What the person gets
- In the settings for a local model, the **More options** fold has **Chat format**: Automatic (the default) and a list of the engine's built-in names. There is no text box.
- A hint says the format matters only for models whose own template is broken, and that tools may stop working.
- Choosing a format asks to apply and restart. After the restart, the tools notice follows what the new format supports.

### The check first (C23.1-design)
The pinned engine's help (build commit 1715275, read on this Mac) says two things:
- `--jinja` is on by default;
- a `--chat-template` value is checked against the built-in list only "unless --jinja is set before this flag".

The app always passes `--jinja` first (launch.rs:444). So with a built-in name the engine may read the name as a Jinja template's text, not as a format. That would turn every prompt into the bare word.

C23.1-design runs the pinned `llama-server` (`LLAMA_SERVER_BIN`) with the test model (`TEST_GGUF`) on this Mac:
- for each built-in name in D1.0's fixture, at least `chatml`, `llama3` and `gemma`, and all names if a script makes it cheap: `--jinja --chat-template <name>`;
- it reads `/props` (`chat_template` and `chat_template_caps`) and sends one chat request and one request with a tool.

It writes `docs/dev/0.5.0/c23-chat-format.md` with a table of results and the final list.

**Safe default for the list:**
- `--jinja` stays on every launch;
- the list holds only the names that behaved as their format in the check;
- every other name is left out, and the page says why.

Dropping `--jinja` for a launch with a built-in format would break the project spec's "start it with --jinja so tool calling works". It is not built here. The page may describe it for the T4 reader.

### How it works (C23.2)
- **The list.** `crates/runtime/src/llama/chat_formats.rs` (new) has `BUILTIN_TEMPLATES`, the checked names. A test checks that every name is in the built-in list of D1.0's fixture `llama_server_help.txt`, so an engine update that drops a name fails the test.
- **The setting.**
  - `ModelLoadSettings` gets `chat_format: ChatFormat { Automatic, Builtin(String) }`, with a serde default, left out of the JSON while it is Automatic.
  - A stored name that is not in the list reads as Automatic, with a log line that holds no path.
  - `set_local_model_settings` refuses a name that is not in the list.
- **The launch.**
  - `ResolvedLoad` carries the format, and `same_launch` compares it, so a change sets `olderSettingsLoaded`.
  - `LaunchConfig` gets `chat_template: Option<String>` (serde default), set in `runtime_manager.rs`.
  - `build_args` adds `--chat-template` and the name as two separate arguments, after `--jinja`.
  - `--chat-template-file` never appears.
- **The panel.** The model settings info gets the list of names. `ModelSettings.tsx` puts the select in the existing More options fold, and shows that fold for every local model.
- **Mock and screens.** The mock's model settings include the list. The screens show the fold, open, at three sizes.
- **Words:** the kit's `CHAT_FORMAT` without its "Advanced" key.

### App rules
No network or data change. The engine still gets only fixed words and checked names.

### Decisions
None.

### Threats and failures
| What could go wrong | Answer |
|---|---|
| A path or free text reaches the engine's command line | Only names from the compiled list, each as its own argument; unknown names read as Automatic. Tests: `a_builtin_format_adds_chat_template_and_its_name`, `never_emits_chat_template_file`, `an_unknown_chat_format_reads_as_automatic`, `set_local_model_settings_refuses_an_unknown_format`. |
| A name breaks prompts under `--jinja` | The C23.1 check keeps such names out of the list, and the hint warns about tools. By design, with the check doc. |
| A format change does not restart | `a_chat_format_change_needs_a_restart`. |
| An engine update changes the list | `the_list_matches_the_pinned_help` (subset check against the fixture). |
| An older app reads the setting | It ignores the unknown key (serde). By design. |
| Someone on the same network | Unchanged. The engine is on loopback. |

### Tests
- **Rust:** the kit's six tests, as named above, plus the refusal test.
- **Vitest:** `Chat format offers Automatic and the built-in names only` and `choosing one asks to apply and restart`.

### What this Mac cannot check
Whether Windows (Vulkan) gives the same `/props` answers. The list is the same, because it comes from the same engine build.

### Owner-only steps
1. On the PC, take a model whose answers show stray tags (or any small model), set Chat format to `chatml`, apply and restart, ask something, then set it back to Automatic.
2. On the Mac, check that the list is the same as the PC's.

### Tasks
| Id | Tier, agent | Effort, hours | Depends on | What |
|---|---|---|---|---|
| C23.1-design | T3, designer | S, 2.5 | D1.0 | Engine check with the test model; `c23-chat-format.md` with the final list |
| C23.2 | T2, builder | M, 2.5 | C23.1-design, D1.1 | `chat_formats.rs`, setting, launch argument, panel; CHANGELOG, ARCHITECTURE 7.3, SECURITY |

**Chain:** 5 h. **Item time:** 6 h. **Built now.** C23.2 gets a T4 read of the launch argument change.

---

## 7. Order of work, and the files tasks share

Orders run from 1000 to 1034 in `.cache/added/projects-prompts.json`. Tasks that are not in a chain can run in parallel lanes.

**Chains caused by files that are not shared lists:**
- **The store:**
  - `crates/store/src/schema.rs`: B13.2 → C3.2a → C3.9;
  - `crates/store/src/chats.rs`: B13.2 → C3.2a → C3.3b;
  - `crates/store/src/lib.rs`: C3.2a → C3.2b (C3.9 adds only a `Store` method and leaves it alone);
  - `crates/store/src/projects.rs`: C3.2a → C3.9.
- **Rust app files:**
  - `src-tauri/src/chat.rs`: B13.3 → C5.4b → C3.3b;
  - `src-tauri/src/dto.rs`: B13.3 → C3.3b;
  - `src-tauri/src/mcp_cmd.rs`: C5.2 → C3.3b → C5b.4b;
  - `src-tauri/src/permissions.rs`: C3.2a → C3.3a;
  - `src-tauri/src/projects.rs`: C3.3a → C3.9;
  - `src-tauri/src/library/server.rs` (C1's file): only C3.9 in this plan, after C1.6 and C1.6b;
  - `src-tauri/src/library/libraries.rs` (C1's file): only C3.9 in this plan, after C1.6e;
  - `crates/mcp-host/src/host.rs`: only C5.4a in this plan;
  - `crates/mcp-host/src/lib.rs`: C5.4a → C5b.4a.
- **The message box.** `src/components/Composer.tsx`, `composerActions.ts` and `SlashMenu.tsx`: B14.2 → B14.3 → C5.3b → C5.3c.
- **Chat UI files:**
  - `ChatView.tsx`: B14.2 → C3.4d;
  - `FolderChip.tsx`: B14.4 → C3.4d;
  - `Sidebar.tsx`: B13.4 → C3.4a;
  - `PinnedList.tsx` and `context/api.ts`: C3.2b → C3.4b → C3.4d;
  - `McpSettings.tsx`: C5b.1 → C5b.5;
  - `ToolsPanel.tsx`: C3.4b → C3.4d;
  - `ProjectDialog.tsx`: C3.4b → C3.10.
- **Test and mock files:**
  - `e2e/scripted_agent.py`: C5.3a → C3.4c;
  - `e2e/preview/mock/data.ts`: B13.3 → C3.3b → C3.4a. Fake data for a new command lives in `e2e/preview/mock/ipc.ts` next to its case, so no other task edits `data.ts`;
  - `src/components/ui/MenuButton.tsx`: only B14.2, and only if the skills submenu needs a submenu part there. C3.4a uses `MenuButton` as it is.
- **The docs chain** (`docs/SPEC.md`, `SECURITY.md`, `docs/mcp-guide.md`, `docs/MILESTONES.md`, `e2e/preview/README.md`): B13.4 and C23.2 (which share no file) → C5b.2 → C5.5 → C3.5 → C5b.6. C3.10 writes no docs. C3.5 follows it when C1 is built, so it can describe a project's own library; if C3.10 is dropped with C1, C3.5 leaves it out of `depends_on` and of the docs.

**0.5.0 tasks these depend on** (in `tasks-all.json`): A1.1, A6, B13.1, B1.1, B1.2, B2.1, B2.2, B4.1, B4.2, B4.3, B20.3, C19.1, D1.0, D1.1 and E10.2. Most are same-file waits: B14.2 waits for B1.2 (`src/App.tsx`), for B1.1, B2.1 and B20.3 (`ChatView.tsx`) and for B4.1, B4.2 and B4.3 (`Composer.tsx`); B13.2 for A1.1 (`schema.rs`) and A6 (`chats.rs`); C23.2 for D1.1 (the engine launch files); C3.4b for B2.2 (`ToolsPanel.tsx`).

**Other areas' tasks named by the kit:**
- B15.1 and B15.3 (`src/components/settings/sections.ts`, `SettingsDialog.tsx`, `e2e/scripted_agent.py`) before C5.3a;
- backup-undo's C2.5c (the restore) and C3.2a: whichever merges second makes "this computer's global" approved-folder rows mean both `chat_id` and `project_id` NULL (section 4, "What NULL means now");
- C20 (sync, in another area's plan): the kit says it must sync the `projects` table and builds after C3, but its notes do not mention projects yet, and its tasks do not wait for C3.2a;
- C1.3 (the `libraries` table), C1.6 and C1.6b (`LibraryServer`, registered) and C1.6e (deleting a library) before C3.9;
- C1.7 (the Library page and the `library_` wrappers in `ipc.ts`) before C3.10;
- C3.9 and C3.10 do not call C1.6e's `library_create` and `library_delete` commands from the window; C3.9 moves `library_delete`'s body into `delete_library` (section 4, "A project's own library").

**Same files as other areas' tasks, with no order between them.** These are not chained, because no task here needs the other's result. Whichever merges second rebases on the first. The T4 read of each safety task looks at the merged file, not only at its own diff.
- **Safety-relevant Rust:**
  - `src-tauri/src/mcp_cmd.rs` (C5.2, C3.3b, C5b.4b): C1.6 (ask-my-folder), C18.1a and C19.3b (automation), C6.3 (make-and-voice), E4.2 (network-safety). After a rebase, `set_chat_tools` must still be the only writer of `DEFAULT_TOOLS` from the window, and every add path must still reach `check_new_servers`.
  - `crates/mcp-host/src/host.rs`, `connection.rs`, `lib.rs` and `Cargo.toml` (C5.4a, C5b.4a): C19.3a and C19.3b (automation), E6.1 and E6.2d (network-safety). C5.4a only adds functions and opens no new network path.
  - `src-tauri/src/permissions.rs` (C3.2a, C3.3a): C1.5 (ask-my-folder), E3.3 (confinement), E2.6 (network-safety).
  - `crates/store/src/schema.rs` (B13.2, C3.2a, C3.9): C1.3, C14.2, C18.2, C20.2, C20.3, C21.3, C9.4a, E2.2 and E2.6. Each step takes the next free number at the end of `MIGRATIONS` when it is built.
  - `crates/store/src/restore.rs` (C3.2a): C2.5c (backup-undo), the every-chat folders (section 4).
- **Other Rust:** `crates/store/src/chats.rs` and `lib.rs`, `src-tauri/src/chat.rs`, `carry_over.rs`, `dto.rs`, `state.rs` and `mentions.rs` (B13.2, B13.3, C3.2a, C3.2b, C3.3b, C5.4b) with tasks of automation (C10.2, C10.4, C14.2, C14.4b, C15.2a, C17.1a, C18.2, C18.3, C19.3b), engine (D1.4b, D1.4c, D3.1, D3.2a, D3.4, D5.2a, D5.3a, D6.1, D6.2), network-safety (E2.2, E2.4, E4.1), connect (C20.2, C20.3, C20.9, CN1.7, CN1.8b), backup-undo (A1.5a, C2.5c), ask-my-folder (C1.3, C1.4), studio (C7.1, C9.1, C9.4a), make-and-voice (C21.3), languages-ci (C22.5a), screens (B19.1) and core (A7.1, D1.1). C23.2's engine files (`launch.rs`, `llama/mod.rs`, `load_settings.rs`, `runtime_manager.rs`) with C1.4 and C1.4c, D1.3, D1.4b, D1.4c, D2.2, D3.2a, D3.4, D5.2a, D5.3a, D7.2, F8.5, C17.1a and C22.5a. `src-tauri/Cargo.toml`, `Cargo.lock` and `THIRD-PARTY-NOTICES.md` (C5b.4b adds `zip`) with most areas: regenerate the lock file and the notices after a rebase.
- **The webview:** `ChatView.tsx`, `Composer.tsx`, `Welcome.tsx`, `Sidebar.tsx`, `FolderChip.tsx`, `ToolsPanel.tsx`, `PinnedList.tsx`, `MentionPicker.tsx`, `McpSettings.tsx`, `ModelSettings.tsx`, `PermissionsSettings.tsx`, `SettingsDialog.tsx`, `App.tsx`, `src/store/app.ts` and `useDroppedPrograms.ts`, with tasks of chat-ui (B1.4.1, B1.4.2, B4.4.1, B4.4.2, B6.1, B7.1, B9.1, B10.1), core (A3.2, A5, A7.2, B3.3, B3.4, B12, B21.1, E1.2, E2.1), screens (B16.1-B16.6b, B19.2a, B20.5), languages-ci (C22.2b1-C22.2b8, C22.3, C22.4b), ask-my-folder (C1.7, C1.7b), automation, connect, engine and network-safety. C5.3a and C1.7 both add a page to `sections.ts` and `SettingsDialog.tsx`, and both change the page lists in `e2e/scripted_agent.py` and `e2e/m8_offline.py`: whichever merges second raises the counts again.
- **Tests and mocks:** `e2e/scripted_agent.py`, `e2e/m8_offline.py` and `e2e/preview/mock/data.ts` with tasks of most areas (for `data.ts`: automation C14.6, C15.4, C16.1, C17.1b, C19.4; chat-ui B6.1, B6.2, B11.2; engine D9.2b; studio C7.1, C7.2). Each adds its own fake rows.
- **Docs:** `docs/SPEC.md`, `SECURITY.md`, `docs/MILESTONES.md`, `e2e/preview/README.md` and `docs/mcp-guide.md` (C19.3b) with most areas' docs tasks. Each adds its own lines.

---

## 8. Owner decisions

| OD | Question | Built here |
|---|---|---|
| OD-28 | What is in "+" and what stays in the header | The safe default list: "+" has Attach files…, Add a folder…, Use a skill, Tools…, Instructions for this chat…; Ask first and Panel stay in the header only |
| OD-27 | Projects' "Things to remember" | Not built (C3.7 listed, `build_now` false) |
| OD-23 | Ship a Node runtime for `.mcpb` | No: bundles are built, a Node bundle needs Node.js installed and the app says so; C5b.7 listed as not built |
| OD-44 | Experimental features on by default | Off; it touches only C3.7, which is not built |

**One question that is not an OD.** Should unpacked bundle programs keep the download mark, so that macOS Gatekeeper and Windows SmartScreen check them? Built default: yes. An unsigned `binary` bundle may then be refused by the system.

---

## 9. What this Mac cannot check (all items)

- **The Windows PC:** WebView2, Windows paths, Credential Manager, the Zone.Identifier mark, and `e2e/scripted_agent.py` (no WebDriver for WKWebView on macOS).
- **Real windows:** clicks, drag and drop of a `.mcpb`, VoiceOver and NVDA.
- **Real MCP servers and bundles:** they need the network (`npx`, `uvx`, the MCPB examples), and `server-everything` needs Node 24.
- **The owner's real data:** schema steps are tried on a copy of this Mac's installed-app database, if one exists, with the installed app closed. The original is never opened.

The owner's checks are the numbered lists under each item.

---

## 10. Risks for the reviewers

1. **C3.2a is the biggest single change** (T4 L): a schema step with triggers, a rebuilt unique index, a new store module, and four NULL readings. C3's item time is 23.4 h, 0.6 h under the 24-hour rule. If a reviewer splits C3.2a, or makes any task in C3.2a → C3.3a → C3.9 → C3.10 → C3.5 bigger, the item goes over 24 h and has to be checked against the rule again. Taking C3.10 out of C3.5's `depends_on` (and the library out of the docs) brings it back to 22.2 h.
2. **The NULL readings.** Any reading missed in section 4 opens a project's folder to every chat. The T4 read of C3.2a and C3.2b should grep `chat_id IS NULL`, `chat_id IS ?`, `chat_id.is_none()` and `for_every_chat` again on the merged code.
3. **C23's list may shrink to `chatml` alone** if the check shows the other names do not work under `--jinja`. That is acceptable: `chatml` covers the main case (stray ChatML tags).
4. **The MCPB manifest fields** are from the kit. C5b.3-design must confirm them. If the spec cannot be read on the day, the page says so, and C5b.4a builds the kit's field list, marked unconfirmed.
5. **The download mark** may make macOS `binary` bundles fail to start. That is the safe default, and the owner is asked.
6. **C3.9 and C3.10 wait for C1**, in another area. If C1 is not built in this release, they are dropped with it: a project has no library row, C3.10 leaves C3.5's `depends_on`, and C3's item time is 21.6 h instead of 23.4 h. C3.9 moves the body of C1.6e's `library_delete` into `delete_library`. If C1 builds the delete otherwise, C3.9 must still delete the project's library, its pending documents and its passages before the project.
7. **The "+" word breakpoint and Tools through the header store** differ from the kit on purpose (section 1, points 7 and 8).
8. **C1's notes and this plan differ on one point.** C1 expects the project dialog to call `library_create` and `library_delete`. Here Rust makes and deletes a project's library, so making it is one transaction and the window cannot skip the delete. C1's two commands are then unused by this plan; the release lead can keep or drop them (`delete_library` stays either way).
9. **Who writes `DEFAULT_TOOLS`.** Today only `set_chat_tools` (`mcp_cmd.rs:1836`, the person's own switch) and the two start-up carry routines (`:740`, `:802`) write it. After this plan it stays so: in a project's chat `set_chat_tools` writes the project's choice instead, while a persona (`set_new_chat_tools`) and a new chat in a project (the copy in `create_chat_in_project`) write only their own chat. The T4 reads of C5.2 and C3.3b should check that nothing else calls `set_chat_tools` on the person's behalf.
10. **The shared add path.** C5b.4b moves three checks out of `add_mcp_servers`. The T4 read should check that pastes and bundles both reach `refuse_secret_placeholders` on the final entries, that a paste with a placeholder in any entry is still refused, and that the existing `add_mcp_servers` tests pass unchanged.
11. **Waits across items.** C3.5, and so C5b.6, wait for C1 through C3.10; if C1 is late, C3.10 leaves C3.5's `depends_on` and the docs chain goes on. C5b.4b waits for C3.3b through the `mcp_cmd.rs` chain, and C3.3b waits for C5.2 and C5.4b. These waits do not count in item time, but they set the order of work. Counted end to end across items, which the owner's rule does not do, the longest waits are B13.2 → C3.2a → C3.3b → C5b.4b → C5b.5 → C5b.6 (25 h of work) and B13.2 → C3.2a → C3.3a → C3.9 → C3.10 → C3.5 (22.5 h).
12. **Same files as other areas, with no order** (section 7): mostly `mcp_cmd.rs`, the host files, `permissions.rs`, `schema.rs`, the chat files and the docs. Merge order only; the PR that merges second rebases.
