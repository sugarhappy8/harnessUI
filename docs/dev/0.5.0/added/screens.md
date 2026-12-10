# harnessUI 0.5.0 - added: Settings and the other screens

Search and grouped tabs in Settings, plain words and one kind of control, Models screens that
match Studio's, the disk-use page, and small polish (kit items B15, B16, B17, B19 and B20 except
B20.3, which is already on `claude/0.5.0`).

The kit had these in 0.6.0 (B15), 0.8.0 (B16, B17.3, B20.1, B20.2, B20.4, B20.5), 1.0 (B17.1,
B17.2, B17.4, B19) and Later (B17.5). The owner moved the whole kit into this one release: every
task below is part of 0.5.0. The plan rules of docs/dev/0.5.0/plan.md ("Global constraints") hold
for each task; this page does not repeat them. The task list, with the exact fields the lanes
read, is `.cache/added/screens.json`.

Code checked on `claude/0.5.0` at a47c737 (B20.3 merged; E1, C2, B1-B3, B18, A6 not yet); the lines
this page's review round cites were checked again at 3df1512.
Line numbers drift: search for the quoted code if a line has moved.

---

## 0. Summary

| Item | What the person gets | Tasks | Longest chain inside the item | Item time (x1.2) | Built now? |
|---|---|---|---|---|---|
| B15 | Settings pages under four headings, a search box, a drop-down in a small window | 4 | B15.1 1.5 + B15.2 1.5 + B15.3 2.5 + B15.4 1 = 6.5 h | 7.8 h | yes |
| B16 | Each Settings page starts with its title and one sentence; rare settings under Advanced; one set of controls; hints on focus | 10 | B16.1 1 + B16.2 2.5 + B16.3 2.5 + B16.4a 2.5 + B16.4b 2.5 + B16.5 2.5 + B16.6a or B16.6b 2.5 (side by side) + B16.8 1 + B16.7 1 = 18 h | 21.6 h | yes |
| B17 | Chat's Browse looks like Studio's Get models; the same hardware strip in Chat, Studio and Voice; Show chips instead of the GGUF checkbox | 6 | B17.1 1.5 + B17.2 1.5 + B17.3 1.5 + B17.4 2.5 + B17.5 3 = 10 h | 12.0 h | yes, except B17.5 (waits for the owner's yes to the shared card) |
| B19 | Settings > Models and disk: one total, every model with size, last use and Remove | 5 | B19.1 5 + B19.2a 2.5 + B19.2b 2.5 + B19.4 1 = 11 h | 13.2 h | yes |
| B20 | Studio viewer with one bar, fit words, honest price words, Compare's purpose, the Studio tab's number | 5 | B20.1 2.5 + B20.6 1 = 3.5 h | 4.2 h | yes |

No item is over 24 hours, so none is skipped. No task touches the database schema. No owner
decision row (OD) names these items; the only owner gate is the kit's own rule for B17.5 (build
the shared card only after the owner agrees to its design).

Tiers: T1 x 11, T2 x 17, T3 x 2, T4 x 0 (30 tasks). Every estimate is one of the plan's anchors
(T1 S 1 h, T2 S 1.5 h, T2 M 2.5 h, T3 M 3 h, T3 L 5 h).

### Things that hold for every task here
- Works offline, no account, no telemetry, data stays on the computer. Nothing here adds a network
  call: the search box filters a list in memory, `this_computer` reads this computer's hardware
  and free space, `disk_overview` reads the models folder and existing database rows. Nothing new
  is stored (the last-use dates are worked out from rows that already exist, each time the page
  opens). No secret is read or shown.
- Words in src/lib/words.ts in a block commented `[0.5.0 B<n>]`; never a literal "Ctrl+" (use
  `shortcut()` and `isMac` from src/lib/shortcut.ts, B20.3).
- New Tauri commands (`this_computer`, `disk_overview`) go in all eight places of the project
  rules: the handler with `crate::commands::only_main_window(window.label())?` first, commands.list,
  capabilities/main.json (`allow-this-computer`, `allow-disk-overview`), `generate_handler!` in
  src-tauri/src/lib.rs, src/lib/ipc.ts, src/lib/types.ts, a case in src/lib/ipc.test.ts and a case
  in e2e/preview/mock/ipc.ts. Neither is a Voice or Connect command, so no contract.json changes.
- Screens: every visible change is shot before (a worktree of main) and after at 1200x800,
  1024x768 and 720x480, light and dark, with `--strict`. New screen ids start with `y` and the item
  number. Settings and Models screens are added to `NOT_STUDIO` in e2e/preview/shoot.mjs (`y20-`
  is already added by prefix at :741).
- Docs: each item ends with a small docs task (B15.4, B16.7, B17.6, B19.4, B20.6) that writes its
  CHANGELOG entry under "## 0.5.0", its docs/SPEC.md and ARCHITECTURE.md lines and its rows in
  e2e/preview/README.md. The build tasks leave those files alone, so the docs tasks are the only
  ones that touch docs/SPEC.md and e2e/preview/README.md (not shared list files) and they are
  chained one after another (B20.6, B15.4, B16.7, B17.6, B19.4). Only each item's own docs task
  counts in that item's time; the wait for another item's docs task does not.

### What this Mac cannot check
- The e2e scenarios (e2e/*.py) are Linux only (tauri-driver and WebKitGTK, BUILD-ENV.md 2.4) and
  CI does not run them. Tasks change them where the kit says (webdriver.py, scripted_agent.py,
  m8_offline.py) and say so in their report; nobody runs them here.
- The real app window: the dev app shares the installed app's data folder, so real-window checks
  (VoiceOver, a real 720x480 window, the real hardware strip, Finder's Get Info against the total)
  are the owner's hand checks. Helpers check with vitest, cargo tests and preview screenshots.
- Windows: NVDA, File Explorer's folder size, a real graphics card's name in the strip.

---

## B15. Settings: groups, search, and room in a small window

**What the person gets.** Settings' 17 pages sit under four headings (Basics, Models and media,
Agent tools, Advanced). A *Search settings* box above the list finds a page by its name or by what
is on it ("microphone" finds Voice, "hotkey" finds Permissions). Below 800 px wide the list gives
way to a *Settings section* drop-down, and in a small or short window the dialog uses almost all
of the window's height.

**Today.**
- The dialog is one class at src/components/SettingsDialog.tsx:719 (`h-[41rem] max-h-[calc(100vh-9rem)]
  w-[48rem] max-w-[94vw]`). `Tabs.Root` is uncontrolled with `defaultValue` and a `key` (:728).
  `Tabs.List` (`w-48`, `aria-label="Settings sections"`, ref `showChosenSection`) holds 17 triggers
  with no headings (:729-746); the pages are :749-765.
- General (`function General`, :61-114) holds Theme, About, Steps per turn (:106), Same call in a
  row (`SameCallLimit`, :107), Notifications (:108), the default system prompt, Updates and the model
  catalog. Permissions holds approvals, approved folders, the stop hotkey and Terminal environment.
  The kit put "same call" under Permissions: it is under General.
- Escape: `onEscapeKeyDown` on `Dialog.Content` (:716-718) already keeps Settings open for a voice's
  name box. Radix listens for Escape on the document, before an input's own key handler, so the
  search box's Escape must be handled there too.
- e2e scripts find tabs through `[role=tablist][aria-label="Settings sections"] [role=tab]`:
  e2e/webdriver.py:175-210 (`open_settings`, `close_settings`), e2e/scripted_agent.py:440-500
  (asserts 17 labels, the last "Diagnostics", at :484) and :520-600 (`settings_over_header`),
  e2e/m8_offline.py:61-79 (`SETTINGS_PAGES`), e2e/m12_studio.py:233.
- src/components/SettingsDialog.test.tsx:98 and :113 check that Studio comes after Endpoints and
  Voice after Studio; :67-78 checks the height class. More of that file leans on today's markup:
  `SECTIONS` (:35, today's order) is compared with the tabs at :81 and used by `shown()` at :179;
  :94-95 expects `list.parentElement` (the row) to carry `flex`, `min-h-0` and `flex-1`; `layout()`
  (:144-153) takes a tab's place from its index among its parent's children.
- Height at 1200x800: the 17 rows just fit (600 px in 607 px: 17 rows of 32 px, 2 px gaps, 24 px of
  padding; the sum is in the comment at SettingsDialog.test.tsx:85-88), and e2e/scripted_agent.py
  :487 asserts that no tab is drawn outside the dialog at that size.

**Design.**
- New src/components/settings/sections.ts, the one list of pages:
  `SettingsSection` (the value union), `SettingsGroup = "basics" | "models" | "agent" | "advanced"`,
  `SectionInfo { value; label; group; keywords: string[] }`, `SETTINGS_SECTIONS` in display order,
  `SETTINGS_GROUPS` (order and heading words), and `matchSections(query)`: trim, lower case,
  `includes` on the label and on each keyword; an empty query returns every value.
- Order: Basics: General. Models and media: Local models, Endpoints, Hugging Face, Studio, Voice.
  Agent tools: Permissions, Browser, Computer use, Git, Search, MCP servers, Skills. Advanced:
  Reverse engineering, Other apps, Audit log, Diagnostics. Labels are today's tab names; Studio and
  Voice take `STUDIO_NAV.name` and `VOICE_NAV.name`. Values do not change.
- Keywords (the builder reads each page and adds what a person would type, keeping the test cases
  true):
  - general: theme, dark, light, text size, bigger text, font, zoom, version, about, steps, turn,
    same call, repeats, loop, notifications, sounds, system prompt, updates, catalog, export;
  - runtime: engine, graphics card, gpu, cuda, vulkan, rocm, metal, default model, context, tokens,
    remember;
  - endpoints: server, api key, url, ollama, lm studio, openai, context size, tokens;
  - huggingface: token, download, mirror, gated;
  - studio: pictures, images, video, lora, cloud, price, spending, gallery;
  - voice: microphone, mic, talk, dictate, speech, read aloud, voices, pause;
  - permissions: hotkey, stop, ask first, allow all, full access, approvals, folders, terminal,
    environment;
  - browser: web pages, chrome, sign-ins; computer: screen, mouse, keyboard, click;
  - git: commit, push, repository; search: web, search engine; mcp: plugins, servers, tools;
  - skills: instructions; reverse: binary, disassemble, programs; otherApps: coding apps;
  - audit: log, history, record; diagnostics: logs, report, debug, backend check, benchmark.
- Pages that other areas add before B15.1 is built (C2.2 adds Export all chats to General; C5.3a,
  CN1.10, E6.4 and C1.7 add pages) are moved into `SETTINGS_SECTIONS` too, in the group their own
  plan names; the counts in the tests are then the number of pages at build time, not 17.
- SettingsDialog.tsx:
  - controlled tabs: `const [section, setSection] = useState<SettingsSection>(initial)`, keeping the
    `key`, so a new `initialTab` starts afresh; an unknown `initialTab` falls back to `general`;
  - the triggers are drawn from `SETTINGS_SECTIONS`, with a heading before each group's first
    trigger: `<p aria-hidden className="px-2.5 pt-3 pb-1 text-meta font-medium first:pt-0">`, the
    pattern of the chat list's day headings (Sidebar.tsx);
  - the list column becomes a `div` (`flex min-h-0 w-48 flex-col`: search box, then `Tabs.List`),
    keeping the list's ref, class and label, so `showChosenSection` and the e2e selectors still work;
  - **the list scrolls at 1200x800.** Four headings (20 px for the first, 32 px for the others, with
    their gaps) add about 124 px, so rows and headings need about 724 px, and the search box takes
    about 44 px more, against about 607 px today. Tightening rows enough to fit would make every row
    harder to hit, and other areas add pages anyway (Models and disk, My computers, Saved prompts,
    ...). So the list keeps `min-h-0 overflow-y-auto`, the chosen tab is scrolled into view (as
    today), and the search box sits above the list's scroll, always in view. The e2e check changes
    with it (below);
  - the search box: `<input type="search" aria-label="Search settings" aria-controls={tablistId}
    data-settings-search>`. While it holds text, only matching triggers (and the headings of groups
    with a match) are drawn; Enter chooses the first match; with no match, the no-match line
    (`role="status"`) shows under the search box, outside the tablist. `onEscapeKeyDown` gains: when the event's target is the search
    box and it holds text, `preventDefault()` and clear it; an empty box lets Escape close Settings;
  - the drop-down: `SelectField` with a new optional `groups?: { label: string; values: T[] }[]`
    prop drawn with Radix `Select.Group` and `Select.Label`. Its wrapper has `min-[800px]:hidden`;
    only `Tabs.List` gets `max-[800px]:hidden`, never the column, so **the search box is visible at
    every width**: below 800 px the column turns into one row (`max-[800px]:w-auto
    max-[800px]:flex-row gap-2`) with the search box and the drop-down side by side. While the box
    holds text the drop-down offers only the matches (under their headings) and Enter opens the
    first match, as on a wide window. The tablist stays in the DOM (CSS only) for the e2e scripts and
    for `close_settings`. 800 px is the same width at which B1.2 folds the chat list
    (`LIST_FOLD_WIDTH`);
  - the dialog's class adds `max-[800px]:h-[calc(100vh-1.5rem)] max-[800px]:max-h-[calc(100vh-1.5rem)]
    [@media(max-height:559px)]:h-[calc(100vh-1.5rem)] [@media(max-height:559px)]:max-h-[calc(100vh-1.5rem)]`
    (Tailwind 4.3: check the generated CSS has both rules).
- At 720x480: the header row (Settings, Close), then one row with the search box and the drop-down,
  then the page: about 340 px high and the dialog's whole width, where today it gets about 270 px
  high beside the 192 px list.
- At 1024x768 the list is shown (wider than 800 px) and scrolls; at 1200x800 too.

**Words.**
```ts
/** [0.5.0 B15] Settings' list of pages: headings, the search box and the small-window drop-down. */
export const SETTINGS_NAV_WORDS = {
  groups: { basics: "Basics", models: "Models and media", agent: "Agent tools", advanced: "Advanced" },
  search: "Search settings",
  noMatch: (q: string) => `Nothing in Settings matches "${q}".`,
  sectionPicker: "Settings section",
} as const;
```

**Tests (first).**
- src/components/settings/sections.test.ts (new): "lists every page once, in its group, in
  order" (B15.1); "finds the pages the plan names" (microphone gives `["voice"]`, hotkey
  `["permissions"]`, dark and notifications `["general"]`, token contains runtime, endpoints and
  huggingface) and "returns every page for an empty query and none for nonsense" (B15.2).
- src/components/SettingsDialog.test.tsx: "shows the four headings, hidden from screen readers",
  "keeps every tab name" (the tab names equal `SETTINGS_SECTIONS` labels), and the two order tests at
  :98 and :113 rewritten to the new order (Studio after Hugging Face, Voice after Studio); `SECTIONS`
  (:35) built from `SETTINGS_SECTIONS`; the row check (:94-95) asserts the column div has `flex`,
  `min-h-0`, `flex-col` and its parent row keeps `flex`, `min-h-0`, `flex-1`; `layout()` counts only
  `[role=tab]` siblings; the comment at :85-88 says the list scrolls at 1200x800 (B15.1);
  "filters the tabs as you type", "hides a heading with no match left", "opens the first match on
  Enter", "says when nothing matches", "clears the search with Escape and stays open" (then a second
  Escape closes the dialog) (B15.2); "offers a section drop-down for a small window" (the drop-down's
  wrapper `min-[800px]:hidden`, `Tabs.List` `max-[800px]:hidden`, the column and the search box with
  no hiding class; choosing Voice shows the Voice page), "searches in a small window too" (the
  drop-down offers only matches; Enter opens the first) and "lets the dialog use nearly the whole
  height in a small window"; the existing height test at :67-78 stays (B15.3).
- src/components/ui/ui.test.tsx: "draws SelectField options under group labels" (B15.3).
- e2e (Linux only, changed, not run here): scripted_agent.py's settings check (:475-489): the count
  is the number of pages at build time (the last is still Diagnostics), and `assert not outside`
  (:487) becomes a loop calling `geometry(label)` for every tab (it scrolls that tab into view) and
  asserting `inside(geo, tab)`: every tab is reachable and the chosen one is shown; the dialog-bounds,
  covered and wrapped checks stay (B15.1). m8_offline.py `SETTINGS_PAGES` in the new order (B15.1).
  webdriver.py `open_settings` opens the "Settings section" combobox and clicks the option when the
  tablist's box has no width; `settings_over_header`'s `look()` reads the drop-down at 720x800 and
  notes a problem when the page area is under 60% of the window's height (B15.3).

**Screens.** `y15-groups` (opened on General, three sizes) and `y15-groups-last` (opened on
Diagnostics at 1200x800: the list scrolled so its row shows) (B15.1); `y15-search` ("micro" typed,
1200x800 and 1024x768) (B15.2); `y15-narrow` (720x480 and 1024x768) and `y15-search-narrow`
(720x480: "micro" typed, then Enter, Voice's page with the word still in the box) (B15.3); light and
dark; the existing `i` and `i2`.

**Owner decision.** None. The kit chose the drop-down over a list-then-Back layout.

**Hand checks (owner).** Windows: Ctrl+, opens Settings with four headings; type "microphone",
Enter, Voice opens; Escape clears, Escape again closes; a 720x480 window shows the drop-down and a
tall page; NVDA reads tab names, not the headings. Mac: the same with ⌘, and VoiceOver.

**Tasks.**

| Id | Tier | Effort | Hours | Depends on | What |
|---|---|---|---|---|---|
| B15.1 | T2 builder | S | 1.5 | E1.1, E1.2, C2.2, E10.2 (0.5.0) | sections.ts, headings, controlled tabs |
| B15.2 | T2 builder | S | 1.5 | B15.1 | Search settings |
| B15.3 | T2 builder | M | 2.5 | B15.2 | Drop-down, search at every width, height, SelectField groups, e2e scripts |
| B15.4 | T1 small-task | S | 1 | B15.3, B20.6 | CHANGELOG, ARCHITECTURE §14, SPEC Settings list, preview README |

B15.3 is M: a new SelectField prop, the small-window row, the dialog's height classes and two e2e
scripts. Chain: 1.5 + 1.5 + 2.5 + 1 = 6.5 h, x1.2 = 7.8 h. Built now.

---

## B16. Settings in plain words, the control first, one kind of control

**What the person gets.** Every Settings page starts the same way: its name and one sentence, then
its first control. Hard words are rewritten ("Same call in a row" becomes "Stop a model that
repeats itself"; token counts read "8,192 tokens, about 6,000 words"). Three rarely needed settings
sit under a closed *Advanced* fold. The whole app uses one set of controls (switches, chips,
drop-downs, radios with a sentence each, ticks only in lists), and hover hints show on keyboard
focus too.

**Today.**
- Words: "Same call in a row" and its two-line help (src/components/settings/SameCallLimit.tsx:79,
  :97-99, written in the component). "Context size when a server does not report one" with a
  five-line help and a system `<select>` of "8,192 tokens" (settings/Endpoints.tsx:400-428).
  `VOICE_SETTINGS.keepLoaded` and `runOn` (src/lib/words.ts:3842, :3846). Endpoints' four bare token
  counts (Endpoints.tsx:202, :327, :334, :425); `tokensWithWords` exists (words.ts:171) and Local
  models uses it (settings/LocalModels.tsx:101). words.test.ts:2072 and :2074 assert today's
  `keepLoaded` and `runOn`. Other apps' button "Use 32,768 tokens and restart"
  (settings/OtherApps.tsx:815) is an action, not a setting, and stays (scripted_agent.py:5008 uses it).
- Paragraph-first pages: Approvals (PermissionsSettings.tsx:158-164), Terminal environment
  (:216-221), Diagnostics (SettingsDialog.tsx:642-646), Endpoints, Skills.
- Controls: General's theme is hand-made radio buttons (SettingsDialog.tsx:69-91); Permissions uses
  Radix RadioGroup with a black dot (PermissionsSettings.tsx:166-189); Studio and Voice use system
  radios. The app's own controls are in src/components/ui/ (SwitchField, ChipGroup, SelectField,
  CheckboxField, MenuButton, SliderField, Tip); there is no radio control and no README.
- **ChipGroup is a Radix ToggleGroup drawn as `role="group"` with buttons that carry `aria-pressed`**
  (src/components/ui/ChipGroup.tsx:15-41; ui.test.tsx:104). The kit's tests that expect a
  `radiogroup` of `radio`s for chips are wrong: they look for `group` and pressed buttons. e2e
  scripts find radios in several places (scripted_agent.py:252, :1368 "Steps per turn", :2412,
  :5570-5580, :5668, :7666) and native checkboxes and radios (:350, :717-723, :1160, :4617, :5453).
- Counted now (outside tests): 13 system `<select>` (PermissionsSettings.tsx:316,
  SearchSettings.tsx:213, ComputerSettings.tsx:137, ModelSettings.tsx:78, FineControl.tsx:71,
  settings/Endpoints.tsx:239, :317, :416, evals/Benchmarks.tsx:255, :272, evals/shared.tsx:108,
  models/Browse.tsx:228, models/Compare.tsx:772; ModelSettings.tsx:96 is a comment that names
  `<select>`); 25 system checkboxes (BrowserSettings 2, McpSettings
  7, SearchSettings 1, SettingsDialog 1, SkillsSettings 2, ToolsPanel 5, models/Browse 1,
  models/RepoDetail 1, settings/Endpoints 1, settings/Notifications 1, settings/OtherApps 1,
  settings/StudioSettings 1, studio/ConfirmRun 1); 8 system radios (ComputerSettings 2, FirstRun 1,
  ToolsPanel 1, context/PinnedList 2, settings/StudioSettings 1, settings/VoiceSettings 1). 125 plain
  ` title=` in 45 files outside studio/ and voice/, as the kit says (most: TaskTab 9, ArtifactsTab 9,
  Sidebar 9, Installed 8, ToolsPanel 8, ChatView 7, RuntimeIndicator 6: 56 in these seven; 69 in the
  other 38).
- Selectors by title. `grep -n '\.title\b\|\[title\|getAttribute(.title' e2e/*.py` finds 31
  reads: 29 in scripted_agent.py, m12_studio.py:669 (the audit log's cut-off preview,
  PermissionsSettings.tsx:354, which stays) and m0_close.py:120 (`document.title`). The kit lists
  only the context meter (title built at ChatView.tsx:148-153; :4419, :6732, :6749, :7089, :7147,
  :7180), the Tools button (ToolsPanel.tsx:347; :6118, :6737, :7681) and "Not loaded"
  (RuntimeIndicator.tsx:595; :6746, :7051). It misses :2481 and :2484 (citation chips), :3825 (Add
  to comparison), :4294 (the model picker button), :5413 and :5502 (`[data-folder-chip]`), :5453 and
  :5462 (Tools panel folder labels), :5830-:5832 (model menu items), :6756-:6787 (picker, ready
  line, usage, loading and meter) and :7167 (the Model menu's "Remembers about"). In the app,
  **src/components/FolderChip.tsx:157** (the kit missed it) and useDroppedPrograms.ts:56 find the
  Tools button by its title. Vitest: ChatView.test.tsx, ChatView.unloaded.test.tsx,
  FolderChip.test.tsx, PermissionsSettings.test.tsx, Sidebar.test.tsx, ToolsPanel.test.tsx,
  models/Browse.search.test.tsx and RuntimeIndicator.test.tsx (:901, :1097) find by title, and
  useDroppedPrograms.test.tsx:210-211 and MemoryErrorActions.test.tsx:90 build a fake Tools button
  with that title. 17 more test files read a title of a part B16.6b converts (listed under Tests).
  ui.test.tsx:89-101 already checks that `Tip` shows on keyboard focus.

**Design.**
- src/components/ui/RadioField.tsx (new): `RadioField<T extends string>({ label, value, options:
  { value; label; description }[], onChange, disabled })`, Radix RadioGroup in the look of
  PermissionsSettings.tsx:166-189 with an accent dot (`bg-accent`) and `FOCUS_RING`.
- src/components/settings/SettingsPage.tsx (new): `SettingsPage({ section, children, advanced? })`
  draws `<header><h2 class="text-base font-semibold">{label}</h2><p class="text-sm text-fg-muted">
  {lead}</p></header>`, then the children, then `<AdvancedFold>` when `advanced` is given. Label from
  `SETTINGS_SECTIONS`, lead from `SETTINGS_PLAIN_WORDS.leads`. `AdvancedFold` is
  `<details data-advanced className="border-t border-border pt-3"><summary>Advanced</summary>…`,
  closed at first. The `Page` boundary (SettingsDialog.tsx:691) stays and wraps it.
- Each page's opening paragraph becomes its lead (one sentence, at most 90 characters); help a person
  still needs goes under its control as one sentence. Advanced: Endpoints' fallback context size,
  Permissions' Terminal environment, Voice's "Keep voice ready".
- src/components/ui/README.md (new), the control rule: a switch for on or off; chips (ChipGroup) for
  2 to 5 short choices; a drop-down (SelectField) for more choices or long names; radios
  (RadioField) only when each choice needs a sentence; ticks (CheckboxField) only in a list of items.
- The swaps: `<select>` to SelectField; a checkbox that turns one thing on or off to SwitchField; a
  checkbox in a list (MCP tools, skills, the Tools panel's list, Studio's confirm) to CheckboxField; a
  system radio to ChipGroup or RadioField. General's theme, E1.2's Text size and Steps per turn
  become ChipGroup. Permissions' starting mode, Studio's radio and Voice's "Where voice runs" become
  RadioField.
- Tooltips: an icon-only button gets `<Tip>` with the same words as its `aria-label`; a control
  that already shows its words loses its `title`; a cut-off name on a part that does nothing when
  clicked keeps `title`, marked with `// title: shows the whole cut-off name` at the end of its line.
- Test and e2e hooks become data attributes (B16.5): the context meter `data-context-meter`, the
  Tools button `data-tools-button`, the not-loaded chip `data-model-state="unloaded"`. B16.5 also
  changes **every** e2e title read the grep above finds (apart from the ones that stay) to a data
  attribute, an aria-label or role and name, adding that hook to the component now and leaving the
  title for B16.6a/B16.6b to remove; and it changes any vitest read that crosses the B16.6a/B16.6b
  split. So B16.6a and B16.6b each edit only their own components and the tests named for them, no
  e2e script, and can run side by side.
- Order with other areas: B16.5, B16.6a, B16.6b and B16.8 are **built last among the UI tasks**.
  They rewrite about 125 `title=` in 45 files that many other 0.5.0 tasks edit (ChatView.tsx,
  Sidebar.tsx, RuntimeIndicator.tsx, MessageItem.tsx, Composer.tsx, ModelPicker.tsx,
  McpSettings.tsx...). Their `depends_on` names the 0.5.0 ids of tasks-all.json that edit those
  files; the other areas' tasks are listed under "Order, and what other areas share" for the
  integrator, who starts these four only after those have merged.
- The guard test src/components/ui/controls.guard.test.ts (new, B16.8, its own last task) reads
  every non-test `.tsx` under src/ (Node `fs`, as src/styles.test.ts does), skips comment lines, and
  fails on `<select`, `type="checkbox"`, `type="radio"`, and on ` title=` outside
  src/components/studio/ and src/components/voice/ unless the line carries the marker comment. A
  short `WAITING` list at the top of the file holds code other lanes merged after B16.6a/B16.6b
  started that still breaks the rule; the release integrator converts those and empties the list,
  and the whole-release review runs the guard with it empty. A second check fails if the list grows
  past 10 entries. Lanes built before B16.2 never saw ui/README.md, which is why the list exists.
- 720x480: the title row wraps to two lines at most; Advanced folds keep long help out of the first
  screen; SelectField's popup is portalled, so it is never cut off by the page's scroll box.

**Words.**
```ts
/** [0.5.0 B16] Settings in plain words: one sentence under each page's title, and reworded controls. */
export const SETTINGS_PLAIN_WORDS = {
  advanced: "Advanced",
  leads: {
    general: "How the app looks, its limits for each reply, updates and the list of models.",
    runtime: "How models run on this computer: the engine, the graphics card and the first model.",
    endpoints: "Model servers, on this computer or online, that chats can use.",
    huggingface: "Your Hugging Face access, for gated models and quicker downloads.",
    studio: "Where pictures and videos are made, what they may cost, and where they are kept.",
    voice: "Voices, reading aloud, dictation and Talk.",
    permissions: "What the model may do without asking, which folders it may use, and the stop key.",
    browser: "The browser the model uses to read web pages.",
    computer: "Whether the model may look at the screen and use the mouse and keyboard.",
    git: "What the model's git commands may use.",
    search: "The web search the model can use.",
    mcp: "Extra tools from MCP servers you add.",
    skills: "Instructions the model can load when a task calls for them.",
    reverse: "Tools the model can use to look inside programs.",
    otherApps: "Coding apps on this computer that can use a model from this app.",
    audit: "A record of every tool the model used.",
    diagnostics: "Checks and logs to look at, or send, when something goes wrong.",
  },
  sameCall: {
    legend: "Stop a model that repeats itself",
    label: "Stop after the same tool call this many times in a row",
    help: "The model gets a warning first; any number from 2 to 100, normally 5.",
  },
  remoteCtx: {
    label: "How much a server's model remembers, when the server doesn't say",
    help: "Only for servers that don't say and weren't given a size with Edit; too high, and older messages can be lost.",
    option: (tokens: string, isDefault: boolean) => (isDefault ? `${tokens} (default)` : tokens),
  },
  terminalEnv: {
    title: "Terminal environment",
    help: "Commands run without variables whose names look secret (*_TOKEN, *_KEY, *_SECRET, *PASSWORD*); list any they still need, knowing the model can see them.",
    field: "Variables passed through",
  },
} as const;
// VOICE_SETTINGS (words.ts:3842-3846), changed:
//   keepLoaded: "Keep voice ready",
//   keepLoadedHelp: "For a while after you last used Voice: it speaks sooner, but holds memory.",
//   runOn: "Where voice runs",
```
The leads are checked against each page by B16.2's builder and corrected where a page holds
something else (pages other areas add bring their own lead). Pages added by other areas (Export in
General, My computers, What this app contacted, Saved prompts, Ask my folder, Models and disk) add
their lead to `leads` in the same block.

**Tests (first).**
- B16.1: SameCallLimit.test.tsx "says Stop a model that repeats itself" and "keeps the 2 to 100
  limit"; Endpoints.test.tsx "shows tokens with words" ("8,192 tokens, about 6,000 words (default)");
  VoiceSettings.test.tsx "says Where voice runs"; PermissionsSettings.test.tsx "says what Terminal
  environment passes through" (the new help); words.test.ts :2072 and :2074 take the new
  `keepLoaded` and `runOn`. Each imports the words.
- B16.2: ui.test.tsx "RadioField shows each choice with its sentence and changes on click",
  "RadioField moves with the arrow keys"; SettingsPage.test.tsx (new) "puts the title and one sentence
  above the controls", "keeps Advanced closed at first"; SettingsDialog.test.tsx "starts every page
  with its title and one sentence" (each value in `SETTINGS_SECTIONS`); SettingsPage.test.tsx "keeps every
  lead to one sentence of at most 90 characters"; Endpoints.test.tsx "puts the fallback size under
  Advanced"; PermissionsSettings.test.tsx "puts Terminal environment under Advanced";
  VoiceSettings.test.tsx "puts Keep voice ready under Advanced".
- B16.3: SettingsDialog.test.tsx "draws the theme as chips" (`getByRole("group", { name: "Theme" })`
  holds three buttons, one `aria-pressed="true"`), "draws text size as chips", "draws steps per turn
  as chips"; PermissionsSettings.test.tsx "chooses the starting mode with RadioField"; per page, a
  test that uses the new control by role and name (`switch`, `combobox`, `radio`); for a checkbox
  that becomes CheckboxField the role stays `checkbox`, so the test asserts the element is not an
  `<input>`.
- B16.4a / B16.4b: the same method for each swapped control outside Settings (Compare's size,
  Browse's sort, RepoDetail, ModelSettings, FineControl, Benchmarks, evals/shared; ToolsPanel,
  studio/ConfirmRun, FirstRun, context/PinnedList).
- B16.5: the vitest files listed under Today (with RuntimeIndicator.test.tsx and the two fixtures)
  find by `data-context-meter`, `data-tools-button`, `data-model-state="unloaded"` or by role and
  name; ToolsPanel.test.tsx / ChatView.test.tsx "the Tools button shows its hint when focused" and
  "the context meter shows its hint when focused" (they fail today: those parts have a title and no
  Tip).
- B16.6a: before each component changes, the tests named for it that read a title find by role or
  name (ToolsPanel.test about 29 reads, RuntimeIndicator.test 13, Sidebar.test 12, ChatView.test 12,
  and the TaskTab, ArtifactsTab and Installed tests).
- B16.6b: the same, first, for MessageItem.test (5 reads), ChatView.cloud.test (4), ModelPicker.test
  (4), ModelPicker.list.test (3), MicButton.test (3), ToolCallCard.test (3), models/Browse.hint.test
  (3), sources/MarkdownCitations.test (3), Composer.queue.test (2), PlaceMark.test (2),
  UsageLine.test (2), models/Downloads.test (2), models/ImageFile.test (2), Composer.test,
  McpSettings.test, Welcome.test and models/BrowseCompare.test.
- B16.8: controls.guard.test.ts "no system drop-down, checkbox or radio outside tests", "no plain
  title outside Studio and Voice except a marked cut-off name" and "keeps the waiting list short".

**Screens.** `y16-general`, `y16-endpoints` (Advanced open and closed), `y16-permissions`,
`y16-voice` (Advanced open), at 1200x800 and 720x480; every Settings page at 1200x800 light and
General, Permissions and Voice at 720x480 dark (B16.3); the Models dialog tabs and the Tools panel
at 1200x800 and 720x480 (B16.4); light and dark throughout.

**Owner decision.** None.

**Hand checks (owner).** Windows: every page starts with its control under the title; open Advanced
on Endpoints, Permissions and Voice; change the theme, the approval mode and a drop-down with the
keyboard only; hover and Tab to a chat-header icon button: the hint shows both ways. Mac: the same,
and VoiceOver reads each switch as a switch with its state.

**Tasks.**

| Id | Tier | Effort | Hours | Depends on | What |
|---|---|---|---|---|---|
| B16.1 | T1 small-task | S | 1 | A8.2 | Words (SameCallLimit, Endpoints, Terminal environment, Voice), tokens with words |
| B16.2 | T2 builder | M | 2.5 | B16.1, B15.3, A8.2 | RadioField, SettingsPage, Advanced fold, ui/README.md, every page wrapped |
| B16.3 | T2 builder | M | 2.5 | B16.2, E1.2, E8.3 | Controls on the Settings pages, e2e selectors |
| B16.4a | T2 builder | M | 2.5 | B16.3, B17.4, B20.4, D1.1 | Controls in the Models dialog and the model checks |
| B16.4b | T2 builder | M | 2.5 | B16.4a, B1.1, B2.2, E1.2, B18.3 | Controls in the Tools panel, Studio's confirm, first run, pinned list |
| B16.5 | T2 builder | M | 2.5 | B16.4b, B20.5, B1.1, B2.1, B2.3, B3.1, B3.2, B21.1, A3.2, A5, A7.2, B3.3, B3.4, B12 | Data attributes instead of title selectors; every e2e title read; Tip on those parts |
| B16.6a | T2 builder | M | 2.5 | B16.5, B19.3, B20.5, B21.2, B18.1, A6, B13.1, A3.2, A5, A7.2, B3.3, B3.4, B12, B1.3 | Tooltips in the seven busiest files (56 titles) |
| B16.6b | T2 builder | M | 2.5 | B16.5, B19.2b, A3.2, A5, B3.3, B4.1, B4.2, B4.3, B12 | Tooltips in every other file (69 titles in 38 files) |
| B16.8 | T1 small-task | S | 1 | B16.6a, B16.6b, A4, A8.1, A8.3, A10, B5.1, B5.2, B5.3, B1.3, D5.1, E10.1 | The controls guard test, with its waiting list (A2.3 and F3.6 are not built under the safe defaults of OD-3 and OD-7, so it does not wait for them; if they merge first the guard covers their files, otherwise the release review runs it once they land) |
| B16.7 | T1 small-task | S | 1 | B16.8, B15.4 | CHANGELOG, ARCHITECTURE §14, preview README |

B16.3, B16.4a, B16.4b and B16.5 are chained because each may change e2e/scripted_agent.py and
B16.4b and B16.5 both edit ToolsPanel.tsx. B16.6a and B16.6b run side by side: B16.5 takes all e2e
edits and the cross-split test reads, so their files do not overlap. B16.6a and B16.6b are T2 M, not
the small-task tier: each rewrites 56 to 69 titles with a three-way rule and about 50 to 100 test
reads, and a T1 failing twice would cost more. Chain: 1 + 2.5 + 2.5 + 2.5 + 2.5 + 2.5 + 2.5 + 1 + 1
= 18 h, x1.2 = 21.6 h. Under 24 h: built now.

---

## B17. Chat's Models screens look like Studio's and Voice's

**What the person gets.** Models > Browse, Studio's Get models and Voice's Get models all show the
same strip about this computer (graphics card or chip and its memory, the computer's memory, the
models folder's free space). Browse's cards look like Studio's. The GGUF checkbox gives way to a
*Show* row of chips (Chat, Voice, Pictures); Voice and Pictures point to their own Get models.

**Today.**
- Studio's strip: `hardwareChips(h)` (src/components/studio/GetModels.tsx:69) and `HardwareChips`
  (:310, used at :301); tests at studio/GetModels.test.tsx:231-246 (imported at :45). The data is
  `HardwareLine` (studio/types.ts:495). Rust: `local_models` (src-tauri/src/studio/local_cmd.rs:119)
  works out the device (:121-126) and calls `hardware_line` (:228-249) with
  `device_total_bytes()` (:209); the line reaches the webview only inside `studio_local_models`
  (:1090). `app_deps` (:1038) also reads the installed models' files, which the strip does not need;
  the free space and memory come from `deps_of` (:1067-1086).
- Chat has `hardware_info` (src-tauri/src/hub.rs:237, no free space) and `disk_usage` (:1892), and
  no strip. Voice's Get models has no strip; its header is voice/GetModels.tsx:107-113 and it already
  imports from studio/GetModels and studio/styles.
- Browse (src/components/models/Browse.tsx): the sort `<select>` (:228-238), the checkbox "Show all
  GGUF repositories (...)" (:240-243, words in the component), the recommended section (:245-276,
  `RecommendedCard`), result rows (`ResultRow`, :283-287). Studio's card classes: `MODEL_CARD`,
  `RESULT_CARD` (studio/styles.ts:37, :42), `MODEL_GRID` (:63), `NOTICE_CARD` (:29),
  `PRIMARY_BUTTON` (:19). Opening the others: `app:open-voice` with `"models"`, `app:open-studio`
  with `"local"` (src/App.tsx:270-272).

**Design.**
- Rust (B17.1), src-tauri/src/studio/local_cmd.rs:
  - factor the device and the line out of `local_models` into
    `pub(crate) async fn this_computer_line(hardware: &dyn LocalHardware, ram_total_bytes: Option<u64>,
    free_disk_bytes: Option<u64>) -> HardwareLineDto` (target, the chat model's share counted as
    free, the card's total, `hardware_line`); `local_models` keeps computing its `device` for the fit
    and builds its line through the same function, so Studio's line does not change;
  - new command, no store read and nothing sent:
    `#[tauri::command] pub async fn this_computer(window: tauri::WebviewWindow, app: AppHandle) ->
    AppResult<HardwareLineDto>`: `only_main_window`, then `AppHardware(app.clone())`,
    `models::hardware::system_memory()`, `reverse::diskspace::free_bytes(&hub::models_dir(&app).await)`.
  - TS: `thisComputer(): Promise<HardwareLine>` in ipc.ts; `HardwareLine` re-exported from
    src/lib/types.ts. Mock: the same hardware the Studio mock returns.
- B17.2: src/components/models/HardwareStrip.tsx (new) takes `hardwareChips` and the component (as
  `HardwareStrip`, `aria-label` "This computer") and adds `useThisComputer()` (one call per mount,
  `null` until it answers or if it fails: the strip is then not drawn). studio/GetModels.tsx imports
  and re-exports `hardwareChips`, so its test import still works, and keeps using `local.hardware`.
  Browse draws the strip above the search row; Voice under its header.
- B17.3: `show: "chat" | "voice" | "pictures"` state and a `ChipGroup` labelled *Show* left of the
  search box. Voice and Pictures replace the search row, recommendations and results with one
  `NOTICE_CARD` and its `PRIMARY_BUTTON` (dispatching `app:open-voice` `"models"` or
  `app:open-studio` `"local"`). Under Chat's results a quiet link-button toggles `allGguf`
  ("Show every GGUF repository" / "Show chat models only"); `ipc.hubSearch(q, sort, all)` is
  unchanged. e2e/preview/mock/chatModels.ts:136's comment follows the new words; the comment at
  words.ts:370 too.
- B17.4: `RecommendedCard` and the result rows use `MODEL_CARD` / `RESULT_CARD` in a `MODEL_GRID`
  (one column at 720 px), each with the name, the fit badge, one plain line and one main button;
  every word and button they have today stays (top pick, fit, licence line, Download, Add to
  comparison where it is today).
- B17.5 (gated): one shared frame for every model card. `ModelCardFrame` in
  src/components/models/ModelCardFrame.tsx: props `name: ReactNode`, `nameId`, `badges?` (fit,
  licence, verdict, installed mark), `line?` (one plain line), `meta?` (size, time), `warning?`,
  `action?` (one main button), `secondary?`, and `onOpen?` (draws `RESULT_CARD` with a heading button
  that covers the card, as studio's `ResultCard` does). It owns layout and classes only. Each
  section keeps its own data and pieces: Studio's `VerdictBadge`/`FitLine`/`GateLine`/Repair/Delete,
  Voice's `VoiceVerdict` badge and `CantRunLine`, Chat's top pick and licence words. Studio's
  `CatalogCard`, `ResultCard`, `InstalledCard`, `LoraCard`, Voice's cards and Chat's
  `RecommendedCard` and result card are rebuilt on it; their existing tests must pass unchanged. If
  built, B17.5 adds its own ARCHITECTURE.md line (§14: one card layout for Chat, Studio and Voice),
  which B17.6 does not cover. The kit says to build it only after the owner agrees to this design,
  so B17.5 waits.

**Words.**
```ts
/** [0.5.0 B17] Chat's Browse: what to show, and the way to the other sections' Get models. */
export const BROWSE_SHOW_WORDS = {
  label: "Show",
  chat: "Chat",
  voice: "Voice",
  pictures: "Pictures",
  voiceCard: "Models that speak or listen are found and kept in Voice.",
  voiceOpen: "Open Voice's Get models",
  picturesCard: "Picture and video models are found and kept in Studio.",
  picturesOpen: "Open Studio's Get models",
  everyGguf: "Show every GGUF repository",
  chatOnly: "Show chat models only",
} as const;
/** [0.5.0 B17] The strip's name for screen readers. */
export const HARDWARE_STRIP_WORDS = { label: "This computer" } as const;
```
The strip's chips keep Studio's words. The checkbox's old sentence (literal in Browse.tsx) goes.

**Tests (first).**
- Rust (local_cmd.rs `tests`, :1237): `this_computer_line_matches_the_studio_line` (same fake deps:
  equals `local_models(&deps).hardware`); `this_computer_line_counts_the_chat_models_share_as_free`
  (a card with 4 GB free and the chat model's 2 GB gives the card's total when known, else 6 GB);
  commands.rs `commands_list_matches_capabilities` with `this_computer`; ipc.test.ts case.
- Vitest: models/HardwareStrip.test.tsx (new) "shows the same chips as Studio" (a card, a Mac, the
  processor only); Browse.recommended.test.tsx "shows this computer above the recommendations";
  voice/GetModels.test.tsx "shows this computer under the header"; Browse.show.test.tsx (new, set up
  like Browse.search.test.tsx) "offers Chat, Voice and Pictures instead of the GGUF checkbox" (no
  checkbox; `getByRole("group", { name: "Show" })` with three buttons), "sends you to Voice's Get
  models from the Voice chip", "sends you to Studio from the Pictures chip", "shows every GGUF
  repository from the link"; Browse.recommended.test.tsx "uses Studio's card look and keeps its
  words".
- B17.5: ModelCardFrame.test.tsx (new) "draws the name, badges, one line and one main button",
  "covers the card with the open button when it opens"; studio/ModelCard and voice card tests and
  Browse tests unchanged and green.

**Screens.** `y17-browse`, `y17-browse-voice`, `y17-browse-pictures`, `y17-voice-models`, three
sizes, light and dark; the existing Studio Get models screen to show it is unchanged.

**Owner decision.** None as an OD. B17.5: the kit's own rule, "build after the owner agrees";
safe default: not built until the owner agrees (no OD row exists; add one from OD-46 when asked).

**Hand checks (owner).** Windows with a graphics card: the strip in Browse, Studio's and Voice's
Get models shows the same card, memory and free space; Voice chip, then its button, opens Voice's
Get models; "Show every GGUF repository" with "whisper". Mac: the strip names the chip and "shared
memory".

**Tasks.**

| Id | Tier | Effort | Hours | Depends on | What |
|---|---|---|---|---|---|
| B17.1 | T2 builder | S | 1.5 | none | `this_computer` command and `this_computer_line` |
| B17.2 | T2 builder | S | 1.5 | B17.1 | HardwareStrip in Browse and Voice's Get models |
| B17.3 | T2 builder | S | 1.5 | B17.2 | Show chips, the two cards, the GGUF link |
| B17.4 | T2 builder | M | 2.5 | B17.3 | Studio's card look in Browse |
| B17.5 | T3 heavy-builder | M | 3 | B17.4, B16.4a, B19.2b, B16.6b | One shared card frame (waits for the owner's yes) |
| B17.6 | T1 small-task | S | 1 | B17.4, B16.7 | CHANGELOG, ARCHITECTURE (commands, one hardware line), SPEC Browse, preview README |

Chain: 1.5 + 1.5 + 1.5 + 2.5 + 3 = 10 h, x1.2 = 12.0 h. Built now except B17.5.

---

## B19. "What is using my disk?" in one place

**What the person gets.** Settings > *Models and disk* (under Models and media) shows one total for
the models folder with its free space, then Chat, Pictures and video (with LoRAs), Voice and Speech
to text. Each model shows its name, size, when it was last used and *Remove*, which asks the same
question its own section asks. A file two models share is counted once. Unfinished downloads and
leftovers show as "Other files". Installed, Settings > Studio and Settings > Voice link to it.

**Today.**
- Installed's line "<size> in <folder>" (src/components/models/Installed.tsx:208-216, from
  `disk_usage`, src-tauri/src/hub.rs:1892, which walks the folder with `dir_size`, depth 6, :1875).
  Pictures and video are counted in Installed (:245-252, `INSTALLED_STUDIO_LINE`) and in Settings >
  Studio (`OnThisComputer`, settings/StudioSettings.tsx:101). Voice models have no total; Settings >
  Voice shows the **Voice folder** (clips and voices, VoiceSettings.tsx:219-258), which is not where
  the models are.
- Lists: chat `store.list_models()` (through `list_installed_models`, hub.rs:1163, which also knows
  the loaded model); pictures `store.list_gen_models()` and `studio::loras::list_loras` (used in
  local_cmd.rs:224); voice `store.voice_models()` and `voice_model_files()` (crates/store/src/voice.rs
  :758, :793); speech `dictate::models::dictate_model_paths(store)` (src-tauri/src/dictate/models.rs
  :291, setting `dictate.model` at :32).
- Remove: `delete_model(id: i64, delete_files)` (hub.rs:1401) behind Installed's `remove()`
  (Installed.tsx:169-188: `confirmBox`, unload first when loaded); `studio_local_delete(gen_model_id)`
  (local_cmd.rs:1187) and `studio_lora_delete(id)` (studio/loras.rs:673) behind studio/ModelCard.tsx
  `DeleteButton` (:591, `ConfirmDialog`); `voice_model_delete(id)` (voice/models.rs:154) through the
  voice store (src/store/voice.ts:827); `dictate_remove()` (dictate/commands.rs:66) from
  voice/DictateCard.tsx:76. None of the asking is exported for reuse.
- Last use: `messages(role, model_ref, created_at ms)` (schema.rs:34-50; a local model's ref is
  `local:<path>`, as computer_cmd.rs:111 strips it); `creation_runs(gen_model_id, created_at ms)`
  (:412-449); `voice_clips(model_id, created_at TEXT)` (:615-639). Reading aloud, Talk and Dictate
  leave no row.

**Design.**
- Store (crates/store, read-only queries, no migration), each with a test:
  `last_chat_use_by_model() -> Vec<(String, i64)>` in chats.rs
  (`SELECT model_ref, MAX(created_at) FROM messages WHERE role = 'assistant' AND model_ref IS NOT
  NULL GROUP BY model_ref`); `last_run_use_by_gen_model()` in creations.rs (same shape on
  `creation_runs`); `last_clip_use_by_voice_model() -> Vec<(String, String)>` in voice.rs (the TEXT
  max; src-tauri parses it, and a row it cannot parse is skipped). One scan each, only when the page
  opens (the messages scan has no index on role; measured cost goes in the B19.1 report).
- src-tauri/src/disk.rs (new), command `disk_overview(window, app) -> AppResult<DiskOverviewDto>`
  with `only_main_window`:
  ```rust
  #[derive(Serialize)] #[serde(rename_all = "camelCase")]
  pub struct DiskOverviewDto {
      pub models_dir: String,
      pub free_bytes: Option<u64>,
      pub total_bytes: u64,   // every file under models_dir, once
      pub other_bytes: u64,   // total_bytes less the files under models_dir that any item uses
      pub groups: Vec<DiskGroupDto>, // always four, in order: chat, pictures, voice, speech
  }
  pub struct DiskGroupDto { pub kind: DiskKind, pub bytes: u64, pub items: Vec<DiskItemDto> }
  pub struct DiskItemDto {
      pub id: String,                // what the section's remove takes (chat: the i64 as text)
      pub name: String,              // the name its section shows
      pub size_bytes: u64,           // its own files; a shared file counts in each item
      pub shared: bool,              // a file of it is used by another item too
      pub outside: bool,             // its files are outside models_dir (imported in place)
      pub last_used_at: Option<i64>, // Unix ms; None = never
      pub last_use_recorded: bool,   // false for speech to text, and LoRAs if runs don't name them
      pub in_use: bool,              // loaded now (chat runtime, voice engine, dictate engine)
      pub lora: bool,
  }
  ```
  The walk: one pass over models_dir (the same rules as `dir_size`, done in `spawn_blocking`)
  collecting canonical path and size; each item's files are canonicalised; `total_bytes` is the sum
  of the walk; `other_bytes` = total less the union of item files found in the walk; a group's
  `bytes` counts each file once; an item whose files lie outside models_dir is listed with
  `outside: true` and kept out of both. Chat's multi-part files and its picture-reading file belong
  to the chat model. Last use: chat by matching `local:<path>` to the model's path (and
  `loadedAs`); pictures by `gen_model_id`; LoRAs from `creation_runs.params_json` if it names LoRAs
  (B19.1 checks; otherwise "Not recorded"); voice by `model_id`; speech never recorded. Free space:
  `reverse::diskspace::free_bytes`.
- Webview (B19.2a/b): `diskOverview()` in ipc.ts, types in types.ts, mock with every group filled,
  one shared encoder, one item outside the folder and `other_bytes` above 0. Section value `disk` in
  sections.ts (group models, after Voice, keywords: disk, space, storage, size, remove, delete,
  folder, free). src/components/settings/DiskSettings.tsx (new) in `SettingsPage`: the total line,
  four groups (heading with its size; rows: name, size, last use, "shared" / "in another folder" /
  "in use" marks with a Tip, Remove), "Other files" when above 0, the empty line. Remove goes
  through each section's own asking, extracted for reuse: Chat (B19.2a) moves Installed's
  `remove()` body into an exported `askAndRemoveChatModel(model, …)` used by both Installed and the
  page. That function needs the installed-model row (`source`, `fileName`, `path`, `loadedAs` and
  the fields `deleteQuestion` reads, Installed.tsx:169-188), which `DiskItemDto` does not carry, so
  the page also calls `ipc.listInstalledModels()` (ipc.ts:291) and passes the row whose `id` equals
  `Number(item.id)`; with no match (a stale list) it reads both again; Pictures, LoRAs, Voice and Speech (B19.2b) reuse `DeleteButton`/`ConfirmDialog` with the same
  title and body words, the voice store's delete action, and DictateCard's remove (moved into a
  small exported function). After any remove the page reads the overview again.
- Last-use words: `lastUsedWords(at, recorded, now)` lives in words.ts beside `DISK_WORDS` (the
  project keeps words there; format.ts is also being changed by B13.1 and B13.4). Same day: Today; 1
  day: Yesterday; 2-13 days: N days ago; 14-59: N weeks ago; 60-364: N months ago; later: Over a year
  ago; no date: Never; not recorded: Not recorded.
- B19.3: a link-style button "See everything on this computer" in Installed's totals line, Settings >
  Studio's `OnThisComputer`, and Settings > Voice next to the folder (worded so it does not suggest
  the Voice folder holds the models). Each dispatches `app:open-settings` with `"disk"`. The
  existing totals stay.
- 720x480: rows wrap to two lines (name and marks, then size, last use and Remove); group headings
  keep their size on the right; the page scrolls inside Settings.

**Words.**
```ts
/** [0.5.0 B19] Settings > Models and disk. */
export const DISK_WORDS = {
  title: "Models and disk",
  lead: "What each model takes up on this computer, and when you last used it.",
  total: (size: string, folder: string, free: string | null) =>
    free === null ? `${size} in ${folder}` : `${size} in ${folder} · ${free} free`,
  groups: { chat: "Chat", pictures: "Pictures and video", voice: "Voice", speech: "Speech to text" },
  lora: (name: string) => `LoRA: ${name}`,
  shared: "shared",
  sharedTip: "Another model uses a file of this one too; the total counts that file once.",
  elsewhere: "in another folder",
  elsewhereTip: "Its files are outside the models folder, so they are not in the total.",
  inUse: "in use",
  other: "Other files: unfinished downloads and leftovers",
  lastUsedLabel: "Last used",
  lastUsed: {
    today: "Today", yesterday: "Yesterday",
    days: (n: number) => `${n} days ago`, weeks: (n: number) => `${n} weeks ago`,
    months: (n: number) => `${n} months ago`, overAYear: "Over a year ago",
    never: "Never", notRecorded: "Not recorded",
  },
  remove: "Remove",
  groupEmpty: "None",
  empty: "No models on this computer yet.",
  loading: "Adding up the models folder…",
  seeAll: "See everything on this computer",
} as const;
```

**Tests (first).**
- Store: `last_chat_use_by_model_takes_the_newest_assistant_message` (user rows ignored),
  `last_run_use_by_gen_model`, `last_clip_use_by_voice_model_keeps_the_text_time`.
- disk.rs `tests` (new): `a_shared_file_is_counted_once_in_the_total` (two picture models with one
  encoder: total is the sum less one encoder; both `shared`), `other_bytes_is_the_folder_less_the_models`
  (a stray `.partial`), `a_model_outside_the_folder_is_not_in_the_total`,
  `speech_last_use_is_not_recorded`, `voice_clip_times_are_read_as_unix_ms`,
  `an_empty_folder_gives_four_empty_groups`; commands.rs `commands_list_matches_capabilities` with
  `disk_overview`; ipc.test.ts case.
- Vitest: settings/DiskSettings.test.tsx (new) "shows one total and the free space", "lists the four
  groups with name, size and last use", "says shared on a model that shares a file", "says when a
  model is in another folder", "says Not recorded for speech to text", "asks before removing a chat
  model, as Installed does" (B19.2a; `ipc.diskOverview` and `ipc.listInstalledModels` mocked), "asks before removing a picture model, a LoRA, a voice model and
  the speech model, as their sections do", "reads the page again after a remove" (B19.2b);
  Installed.test.tsx keeps its remove tests green through `askAndRemoveChatModel`; words.test.ts "says
  when a model was last used" (today, yesterday, 3 days ago, 3 weeks ago, Never, Not recorded);
  sections.test.ts count up by one; Installed.test.tsx, settings/StudioSettings.test.tsx and
  settings/VoiceSettings.test.tsx "links to Models and disk" (B19.3).

**Screens.** `y19-disk` (three sizes), `y19-disk-remove` (the question open), light and dark.

**Owner decision.** None: the page reads, and removes with the sections' own commands and
questions.

**Hand checks (owner).** Windows: open Settings > Models and disk; the total matches the folder's
size in File Explorer within a few MB; remove a small model (same question, the total drops); follow
each link. Mac: compare with Finder's Get Info.

**Tasks.**

| Id | Tier | Effort | Hours | Depends on | What |
|---|---|---|---|---|---|
| B19.1 | T3 heavy-builder | L | 5 | A6 | Three last-use queries, disk.rs and `disk_overview` |
| B19.2a | T2 builder | M | 2.5 | B19.1, B16.3, B18.1, B18.2 | The page, last-use words, Remove for chat models |
| B19.2b | T2 builder | M | 2.5 | B19.2a | Remove for pictures, LoRAs, voice and speech; re-read |
| B19.3 | T1 small-task | S | 1 | B19.2a | The three links |
| B19.4 | T1 small-task | S | 1 | B19.2b, B19.3, B17.6 | CHANGELOG (Added, Known limits), ARCHITECTURE §12, SPEC, preview README |

B19.1 is L: three store queries with tests, a walk with canonical-path de-duplication, an
eight-place command, a mock and a timing run. Chain: 5 + 2.5 + 2.5 + 1 = 11 h, x1.2 = 13.2 h.
Built now.

---

## B20. Small polish on other screens (B20.1, B20.2, B20.4, B20.5)

B20.3 (the shortcut helper and the grouped sheet) is already on `claude/0.5.0` (design.md, B20.3).

**What the person gets.**
- B20.1, Studio's viewer: one action bar (Star, Again, Edit or Animate, Send to chat, Save as) and a
  *More actions* menu (Use as reference, Copy, Show in folder, the two *Same settings* items,
  Delete); the engine build, the file and "See the exact request" under *Details*. "Reuse all" is
  now *Same settings and seed*, "Reuse without seed" *Same settings, new result*, and each says it
  only fills the prompt box.
- B20.2, Studio's model list: a word beside each fit dot (Fits, Slow, Tight, May not fit); Recent
  tiles show the "on this computer" mark instead of a green dot; a cloud model whose price is asked
  for once it is picked reads *Price shown before you run* instead of "price unknown". A price that
  nobody knows still says "price unknown".
- B20.4: Compare starts with what it is for.
- B20.5: the Studio tab's number sits inside the tab, and its tip and name say what is being made.

**Today.**
- Viewer (src/components/studio/Viewer.tsx): `again()` :350, `reuse(withSeed)` :359; the bar
  :579-611 (Star, Again, Edit, Animate, Use as reference, Show in folder, Delete); the side panel's
  Reuse buttons (:692-697), Send to chat / Save as / Copy (:700-715), "See the exact request"
  (:750-757); the file row (:663-668) and engine build (:514). Words `STUDIO_VIEWER` (words.ts:2336;
  `reuseAll`, `reuseWithoutSeed` :2368-2369, `reused` "…Nothing was started." :2371) and
  `STUDIO_VIEWER_KEYS` (:2387, R row :2392). e2e/m12_studio.py's save-delete check finds a button
  named Delete inside `[role=dialog]` (the viewer's bar, Viewer.tsx:609-611) at :643-647 and then the
  question's Delete at :649; it clicks no other moved name.
- Model sheet (studio/ModelSheet.tsx): Recent tiles' dot `here ? "bg-success" : "bg-accent"` (:462);
  rows' fit span `w-12` (:659) with `FitDot` (:680); `LOCAL_FIT_WORDS` (words.ts:1436);
  `LocalMark` exists (studio/LocalMark.tsx).
- Price words: `MODEL_SHEET.priceUnknown` (words.ts:1503) has one use, `priceLine`
  (studio/sheetModels.ts:332), for a cloud model whose price is not asked yet (asked once it is
  picked). `STUDIO_PRICE.unknown` (:1467) is shared: `priceHint` uses it when there is no price at
  all (sheetModels.ts:164, :173), and so do the confirm dialog (ConfirmRun.tsx:117), run cards
  (RunCard.tsx:197), the viewer's Cost row (Viewer.tsx:505) and Create's label (cost.ts:60), when the
  run's own estimate has no price. Tests assert it at cost.test.ts:65, ConfirmRun.test.tsx:153 and
  SettingsPanel.test.tsx:500.
- Compare: `EMPTY_TEXT` (models/Compare.tsx:76, used at :792), the size sentence (:786),
  `COMPARE_LIMIT = 4` (src/store/compare.ts:15).
- Studio tab (src/components/Sidebar.tsx:255-273): `aria-label={studioButtonLabel(working)}`
  ("Studio (2 working)", words.ts:1220), `title={STUDIO_NAV.titleFor(isMac)}` (:262), the number in an
  absolute badge with `text-[10px]` (:266-273). E1.2 (0.5.0) forbids px font sizes and anything
  under 0.75rem, so the kit's new badge class with `text-[10px]` would fail E1.2's test: it uses
  `text-xs`.

**Design.**
- B20.1: rename the two words and add `reuseHint`, `more`, `details`; change the R row. The bar
  keeps Star, Again, Edit or Animate (pictures), Send to chat (pictures), Save as (with "Also save
  the settings as a .json file" beside it), then `MenuButton` (`aria-label` More actions, a "…"
  icon) with `MenuItem`s: Use as reference, Copy, Show in folder, Same settings and seed, Same
  settings, new result, Delete (opens the existing question). The side panel loses its reuse and
  send/save/copy groups. `<details data-viewer-details>` with summary *Details* holds the file row,
  the engine build and "See the exact request". Each Same settings item carries `reuseHint` as its
  Tip (in the menu, as its second line). R and Shift R keep their actions. The comment at :53-58
  follows. Opening a dialog from a menu item: close the menu first (Radix focus return), as the
  existing menus that open a question do.
- B20.2: `LOCAL_FIT_SHORT` beside the dot (`w-24` span, word `text-xs text-fg-muted`), the Tip keeps
  the full sentence; `<LocalMark />` on Recent tiles when local, nothing otherwise.
  `MODEL_SHEET.priceUnknown` is replaced by `MODEL_SHEET.priceBeforeRun`, used only by `priceLine`
  (the not-asked case, whose price is fetched once picked and shown before the run).
  `STUDIO_PRICE.unknown` does not change: the confirm dialog, a run card or the viewer saying "Price
  shown before you run" at or after the run would be wrong, and so would the list for a model that
  has no price at all.
- B20.4: `COMPARE_WORDS.purpose(COMPARE_LIMIT)` as the tab's first line, above the size row and above
  `EMPTY_TEXT`; the size sentence at :786 stays (it says something else).
- B20.5: the number becomes an inline span after the word (`ml-1.5 inline-flex min-w-4
  items-center justify-center rounded-full bg-accent/15 px-1 text-xs font-medium text-accent`,
  `aria-hidden`); the tab's `title` becomes a `Tip` with `studioTabTip(working, isMac)`;
  `studioButtonLabel(working)` says "Studio, 1 picture or video being made".

**Words.**
```ts
// STUDIO_VIEWER (words.ts:2368-2369), changed, and new keys [0.5.0 B20.1]:
reuseAll: "Same settings and seed",
reuseWithoutSeed: "Same settings, new result",
reuseHint: "Fills in the prompt box only; nothing starts until you press Create.",
more: "More actions",
details: "Details",
// STUDIO_VIEWER_KEYS R row (:2392):
["R", "Same settings and seed (Shift R: same settings, new result)"],

/** [0.5.0 B20.2] A local model's fit in one word, beside its dot; the tip keeps the sentence. */
export const LOCAL_FIT_SHORT: Record<LocalFit["word"], string> = {
  fits: "Fits", slow: "Slow", afterUnload: "Tight", notHere: "May not fit",
};
// MODEL_SHEET (:1503): priceUnknown is replaced by
//   priceBeforeRun: "Price shown before you run",   // [0.5.0 B20.2] only priceLine uses it
// STUDIO_PRICE.unknown (:1467) stays "price unknown"

/** [0.5.0 B20.4] Models > Compare: what it is for. */
export const COMPARE_WORDS = {
  purpose: (limit: number) =>
    `Put up to ${NUMBER_WORDS[limit] ?? limit} models side by side to see which fits this computer best.`,
} as const; // NUMBER_WORDS: 2 "two" … 9 "nine", local to the block

/** [0.5.0 B20.5] The Studio tab while pictures or videos are being made. */
export function studioWorkingTip(working: number): string {
  return working === 1 ? "1 picture or video being made" : `${working} pictures or videos being made`;
}
export function studioTabTip(working: number, mac: boolean): string {
  return working > 0 ? `${STUDIO_NAV.titleFor(mac)} · ${studioWorkingTip(working)}` : STUDIO_NAV.titleFor(mac);
}
// studioButtonLabel(working): working > 0 ? `${STUDIO_NAV.name}, ${studioWorkingTip(working)}` : STUDIO_NAV.name
```

**Tests (first).**
- B20.1, studio/Viewer.test.tsx: "fills the prompt box with Same settings, new result and starts
  nothing" (`reuse` with `withSeed = false`, `again` not called, the `reused` status shown); "keeps
  the less used actions in the More actions menu"; "keeps the engine build, file and exact request
  under Details"; "opens the delete question from the menu"; "R and Shift R still reuse" (existing
  key tests, new names). e2e (Linux only, not run here): m12_studio.py's save-delete check opens
  More actions and clicks its Delete menu item (`[role=menuitem]`; Radix portals the menu outside
  the dialog) before the question's Delete.
- B20.2, studio/ModelSheet.test.tsx: "says the fit in a word beside the dot" (four cases); "marks a
  Recent model on this computer with the local mark, not a green dot"; "says Price shown before you
  run for a price asked when picked"; "keeps price unknown where no price exists"; the existing
  not-asked rows (:663, and :670 if it is that case) take the new words. cost.test.ts,
  ConfirmRun.test.tsx and SettingsPanel.test.tsx stay unchanged and green.
- B20.4, models/Compare.test.tsx: "says what Compare is for" (empty and with models).
- B20.5, Sidebar.test.tsx: "puts Studio's number inside the tab and says what is being made" (name
  "Studio, 1 picture or video being made"; the number's span not `absolute`); the B20.3 Mac tooltip
  test reads the Studio tab's hint from the Tip; the same file "counts pictures or videos being made" (words.test.ts is left to B19.2a).

**Screens.** `y20-viewer` (menu open), `y20-viewer-details` (Details open), `y20-studio-tab` (one and
two working), plus the existing `h-viewer`, `b-model-picker-open`, `b2-after-switching-model` and
`x3-models-dialog-for-comparison`; three sizes, light and dark.

**Owner decision.** None.

**Hand checks (owner).** Windows: open a Studio result: one bar, the menu, Details; Same settings, new
result fills the box and starts nothing; read the fit words; start two runs and hover the Studio
tab. Mac: hover the Studio tab: ⌘G in the hint.

**Tasks.**

| Id | Tier | Effort | Hours | Depends on | What |
|---|---|---|---|---|---|
| B20.1 | T2 builder | M | 2.5 | none | The viewer's bar, menu and Details |
| B20.2 | T1 small-task | S | 1 | none | Fit words, local mark, the not-asked price words |
| B20.4 | T1 small-task | S | 1 | E1.2 | Compare's purpose line |
| B20.5 | T1 small-task | S | 1 | A6, E1.2, E2.1 | The Studio tab's number and words |
| B20.6 | T1 small-task | S | 1 | B20.1, B20.2, B20.4, B20.5 | CHANGELOG, SPEC (viewer actions, if listed), preview README |

B20.1 is M, not the kit's S: it moves three groups out of the side panel, adds a menu that opens a
dialog and a Details fold, in a 779-line file. Chain: 2.5 + 1 = 3.5 h, x1.2 = 4.2 h. Built now.

---

## Order, and what other areas share

Build order (the `order` field, 1500 onward): B20.2, B20.4, B20.5, B20.1, B20.6; B15.1-B15.4;
B16.1; B17.1; B19.1; B17.2-B17.4; B16.2-B16.5; B19.2a, B19.2b, B19.3; B16.6a and B16.6b (side by
side); B16.8; B16.7, B17.6, B19.4; B17.5 (waits).

0.5.0 tasks these depend on (tasks-all.json): A3.2, A4, A5, A6, A7.2, A8.1, A8.2, A8.3, A10,
B1.1, B1.3, B2.1, B2.2, B2.3, B3.1, B3.2, B3.3, B3.4, B4.1, B4.2, B4.3, B5.1, B5.2, B5.3, B12, B13.1,
B18.1, B18.2, B18.3, B21.1, B21.2, C2.2, D1.1, D5.1, E1.1, E1.2, E2.1, E8.3, E10.1, E10.2
(each edits a file the task edits, adds controls the guard checks, or gives the preview data its
screenshots need). A2.3 and F3.6 are not on this list: they are unbuilt under the safe defaults of OD-3 and OD-7, and B16.8 covers them only if they merge first.

Other areas (the kit names only B15 for them):
- Pages added to Settings by other areas should come after B15.3 (the last B15 task that edits
  SettingsDialog.tsx; B15.1 creates sections.ts), and, to be wrapped in `SettingsPage`, after B16.2.
  Checked in their files: CN1.10 and E6.4 already depend on B15.3; C5.3a depends on B15.1 (ask its
  planner for B15.3); C1.7 names no B15 task (ask for B15.3). Also editing SettingsDialog.tsx:
  C14.5, C15.4, C22.2b1, C22.4b, D8.1b, C2.6; PermissionsSettings.tsx: C14.3b, C22.2b1, C22.3, E3.5.
  B16.2 wraps every page and B16.3 swaps controls in these files, so those areas should depend on
  B15.3 (a new page) or B16.2 (a page's content). Whichever lands first, the later one moves the page
  and raises the count tests from the number at its build time.
- B16.5, B16.6a, B16.6b and B16.8 are built last among the UI tasks (see B16). Other areas' tasks
  that edit their files, for the integrator to merge first: ChatView.tsx (B4.4.1, B6.1, B7.1, B9.1,
  B10.1, B14.2), Sidebar.tsx (B1.4.1, B1.4.2), RuntimeIndicator.tsx (C22.2b3, CN1.12, D3.2b),
  MessageItem.tsx (C18.3, C18.4), Composer.tsx (B10.1, B14.2, B14.3, C5.3b, C5.3c), ModelPicker.tsx
  (B11.1, B11.2, B11.3, D5.2b), McpSettings.tsx (C19.4, C5b.1, C5b.5). (The tasks-all.json ids that
  edit them are in these tasks' `depends_on`.)
- Same files, not named by the kit, to be ordered by the lanes' integrator: SettingsDialog.tsx
  (D8.1b, C2.6, C1.7, C14.5, C15.4, C22.2b1, C22.4b, C5.3a, CN1.10, E6.4), PermissionsSettings.tsx
  (E3.5, E3.6, E2.5, E2.6, C3.4a, C14.3b, C22.2b1, C22.3), VoiceSettings.tsx (CN3.x,
  D8.3b), StudioSettings.tsx (D4.5, C9.2), Endpoints.tsx (CN1.8b), McpSettings.tsx (C5b.1, C5b.5),
  BrowserSettings.tsx (E4.2), ComputerSettings.tsx (E9.5), OtherApps.tsx (CN1.10), LocalModels.tsx
  (D3.2b, D5.3b, D3.5), ModelSettings.tsx (D1.5, D3.2b, C23.2), ToolsPanel.tsx (C3.4b, C3.4d, E4.2),
  PinnedList.tsx (C3.2b, C3.4b, C3.4d), ArtifactsTab.tsx (E5.5), Sidebar.tsx (B13.4, C3.4a, E2.5),
  Installed.tsx and chatModels.ts (D5.2b, D1.5), local_cmd.rs (C7.1, E6.2b), Viewer.tsx (C9.5,
  C13.3, C13.4, CN3.4: they add buttons next to Save as, which B20.1 moves into the one bar),
  ModelSheet.tsx (CN3.4).
- B16.8's guard test fails on any new system control or plain `title=` from any area after it
  lands, unless the code is on its `WAITING` list. Other areas' builders follow
  src/components/ui/README.md from B16.2 on; the release integrator empties the list before the
  whole-release review.

---

## Where the kit is wrong about today's code (and the fix used here)

1. B15's keywords put "same call, repeats" under Permissions; Same call in a row and Steps per turn
   are in General (SettingsDialog.tsx:106-107). Fix: those keywords go to general.
2. ChipGroup is `role="group"` with `aria-pressed` buttons (ChipGroup.tsx:15-41), not a radiogroup.
   B16's "draws the theme as chips" and B17.3's "a radiogroup Show with three radios" check `group`
   and pressed buttons; e2e selectors that find chips by `[role=radio]` (scripted_agent.py:1368 and
   others) change with the controls.
3. e2e line numbers moved: scripted_agent.py's tab checks are at :440-500 (17 labels at :484), not
   :368-385; `settings_over_header` starts at :520, not :530. Studio's strip tests are at
   GetModels.test.tsx:231-246; Voice's header at voice/GetModels.tsx:107-113; ComputerSettings'
   select at :137; `VOICE_SETTINGS.keepLoaded`/`runOn` at words.ts:3842/:3846.
4. B16.5 misses src/components/FolderChip.tsx:157, which also clicks the Tools button by its title,
   and its list of e2e title reads is short: scripted_agent.py also reads titles at :2481, :2484,
   :3825, :4294, :5413, :5453, :5462, :5502, :5830-:5832, :6756-:6787 and :7167, and two test
   fixtures (useDroppedPrograms.test.tsx:210-211, MemoryErrorActions.test.tsx:90) and
   RuntimeIndicator.test.tsx (:901, :1097) read them too. Fix: B16.5 works from the grep, not a
   line list, and changes every read.
5. B20.5's badge class uses `text-[10px]`, which E1.2's new test forbids: `text-xs`.
6. B19's "Settings > Voice's folder section" is the Voice folder for clips and voices
   (VoiceSettings.tsx:219-258), not the models folder: the link is placed there but worded so it does
   not suggest the models are in it.
7. B19 assumes Remove can call "the code that already asks the question": none of the four asking
   flows is exported (Installed.tsx:169-188, studio/ModelCard.tsx:591, store/voice.ts:827,
   voice/DictateCard.tsx:76). Fix: extract them (B19.2a for chat, B19.2b for the rest), so B19.2 is
   two tasks.
8. B19 ignores models imported in place (outside the models folder, Installed.tsx:172 and Studio's
   `in_place`): their files are not under the folder. Fix: `outside: true`, shown with "in another
   folder", kept out of the total and of Other files.
9. B19 puts `lastUsedWords` in src/lib/format.ts; words belong in words.ts and format.ts is being
   changed by B13.1/B13.4. Fix: in words.ts with DISK_WORDS.
10. B17.1's `this_computer_line(deps: &LocalCmdDeps)` would make the command build full deps,
   including a read of every installed file (`app_deps`, local_cmd.rs:1038). Fix: the function takes
   the hardware, memory and free space only.
11. The kit's "four places" for a command: the project rules list eight; and its design pages go to
   docs/dev/0.7.0/design.md: here they are this page.
12. B15 assumes the list still fits at 1200x800 with headings. Today 17 rows fill 600 of 607 px
   (SettingsDialog.test.tsx:85-88); headings add about 124 px. Fix: the list scrolls at the default
   size, and scripted_agent.py:487 ("nothing outside the dialog") becomes "every tab is reachable"
   (B15.1).
13. B20.2 changes `STUDIO_PRICE.unknown`, which the confirm dialog, run cards, the viewer and
   Create's label also show when the run has no price (ConfirmRun.tsx:117, RunCard.tsx:197,
   Viewer.tsx:505, cost.ts:60). Fix: only the model list's not-asked case changes, through
   `MODEL_SHEET.priceBeforeRun` (sheetModels.ts:332).
14. ModelSettings.tsx:96 is a comment, not a control: 13 system drop-downs, not 14. Fix: B16.4a
   rewords the comment and the guard skips comment lines.
15. B16.6 is one small-task in the kit; it rewrites 125 titles in 45 files and about 150 test reads.
   Fix: B16.5 takes the e2e and cross-split reads, B16.6a and B16.6b (T2 M) run side by side, and
   the guard is its own last task (B16.8).

---

## Risks and open questions

- B16's chain is 21.6 hours with the 1.2 factor, the longest here and close to the 24-hour limit.
  It is serial up to B16.5 because four tasks may all edit e2e/scripted_agent.py and two edit
  ToolsPanel.tsx; B16.6a and B16.6b then run side by side. If B16.6a or B16.6b needs two fix rounds,
  the item can pass 24 hours of wall-clock; it is not skipped, because the estimate is the
  honest one.
- B16.5 to B16.8 wait for every other lane that edits their files. If those lanes run late, B16
  finishes late; the integrator may start B16.6b's files that no open lane touches first.
- Pages added by other areas before B15.1 or B16.2 change the counts and the lead list; each task
  reads the number at build time (never hard-codes 17).
- E1.2's Text size and C2.2's Export land in General before B15/B16; B16.3 turns Text size into
  chips (five short choices) and keeps its test.
- B19's messages scan has no index on `role`; on a database with many messages the page may take a
  moment to open. The B19.1 report gives the time on a 100,000-message test database; if it is over
  half a second, the page shows its loading line and the scan stays as it is (an index would be a
  schema step, T4, and is out of scope).
- `voice_clips.created_at` is TEXT; MAX on it is right only if every row uses the same format.
  B19.1 checks how Voice writes it and parses in Rust.
- A menu item that opens a dialog (B20.1's Delete) can leave focus wrong in Radix; the test covers
  it.
- The guard test (B16.8) will fail on code other areas add later with `title=` or system controls;
  that is its purpose, but it can surprise a later lane. src/components/ui/README.md says so, and the
  `WAITING` list (emptied by the integrator before the release review) keeps a late lane from being
  blocked by it.
- B20.2: a model with no price at all still says "price unknown" in the list; only the not-asked
  case says "Price shown before you run". If the builder finds the confirm dialog can price a model
  the list cannot, it reports it rather than widening the change.
- B17.5 needs the owner's agreement (kit rule). Question for the owner: build the shared card frame
  described under B17 (one layout for every model card; each section keeps its own badges and
  buttons)?
