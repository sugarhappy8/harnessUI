# harnessUI 0.5.0 - design: the chat screen (B1-B5)

The design blocks of the chat items in 0.5.0, one per item, each written before its code. The
release's short version is in docs/dev/0.5.0/design.md ("Part 2 - the chat screen") and the build
order in docs/dev/0.5.0/plan.md. Blocks are added in the plan's order: B1, B3, B2, B4, B5.

Rule kept by every header change in this file (B1, B2): without opening anything, the person
always sees Allow all or Full access (the approval chip in its warning or danger colour), Whole
computer (the folder chip in Full access) and the Cloud mark. None of the three goes into a menu.

Line numbers below were read on `claude/0.5.0` on 2026-12-10 (0.4.1 plus the 0.5.0 tasks folded
in by then). If a line has moved, search for the quoted code.

---

## B1. In a small window, the header takes a quarter of the screen

Sub-tasks in 0.5.0: B1.1 compact chat header, B1.2 the chat list folds below 800 px, B1.3 Studio's
top bar on one row. B1.4 (Studio's and Voice's own recent items in the sidebar) is not in 0.5.0
and is not designed here.

### Problem

At the smallest window (720x480) the chat header is two or three rows: the model, its state, the
usage line, Thinking, Tools, the folder, the approval mode, System prompt and Panel. That is about
a quarter of the height before the first message. The chat list also stays open at 720 px, so the
chat's own column is under 500 px wide. Studio's top bar wraps to two rows at the same size.

### Today

- Window: 1200x800 by default, 720x480 at the smallest (`src-tauri/tauri.conf.json:19-22`).
- The header is one wrapping flex box, `<header className="glass @container z-10 flex flex-wrap
  ...">` (`src/components/ChatView.tsx:626`). In it:
  - Show chats, only while the list is folded (`ChatView.tsx:629-641`, `data-show-chats`).
  - `data-header-model` (`:643`): `data-model-line` (`:647`) with ModelPicker, CloudMark and
    RuntimeIndicator (`:650-652`); then UsageLine and `data-model-status` (`:660-704`) with the
    meter, the speed and the Thinking button. Thinking's click is `ipc.setChatThinking(...)
    .then(() => openChat(...))` (`:686-691`), its words "Thinking on/off/low" (`:698`).
  - `data-header-controls` (`:710`): ToolsPanel keyed by chat id (`:713-719`), FolderChip (`:720`),
    ApprovalModeMenu (`:721`), System prompt (`:722-731`, `aria-label="System prompt"`) and Panel
    (`:732-741`, `aria-label="Panel"`, `aria-pressed={workbench.open}`).
- The header's controls share `HEADER_CONTROL` / `HEADER_CONTROL_BOX`, 32 px high
  (`src/components/ui/styles.ts`). So a one-row header is 8 + 32 + 8 px plus a 1 px border: 49 px.
- The real-app probe `p_header_layout` (`e2e/scripted_agent.py:6825`) allows 112 px for two rows
  (`:6941`); it runs on Linux only. Two RuntimeIndicator comments are written around that limit
  (`src/components/RuntimeIndicator.tsx:186-196`, `:381-390`).
- Tools: ToolsPanel keeps its own `open` state (`ToolsPanel.tsx:150`) and the Popover is already
  controlled by it (`:332-341`); opening it calls `refresh()` and `refreshChatState()` (`:336-339`).
  The panel also closes itself from inside (`setOpen(false)` at `:457`, `:475`, `:662`). Its
  trigger (`:342-365`) has `title="Tools for this chat"` and reads `Tools (n)` (`:362`), or, for a
  model that cannot call tools, "Tools (unavailable)" with a short "No tools" under `@max-md`
  (`:350-359`). The enabled count is computed inside ToolsPanel; ChatView does not know it.
- Two `openToolsPanel` helpers click that trigger by its title: `FolderChip.tsx:155-158` (scoped to
  the chip's header) and `useDroppedPrograms.ts:55-57`. MemoryErrorActions' Choose tools calls the
  first (`MemoryErrorActions.tsx:72`). Tests copy the click: `FolderChip.test.tsx:518-524`,
  `useDroppedPrograms.test.tsx:205-239` (a fake button) and `MemoryErrorActions.test.tsx:86-98`
  (a fake button).
- FolderChip loads and polls the chat's folders itself while mounted (`FolderChip.tsx:183-201`);
  its menu's "Add a folder…" calls `add` (`:212-215`, `ipc.approveFolder` then reload), and "Open in
  Tools panel" opens the panel after its menu has closed, through `onCloseAutoFocus` (`:296-301`),
  so the focus going back to the chip does not close the panel again.
- ApprovalModeMenu (`src/components/AllowAllButton.tsx:87-139`): `aria-label` is the mode's name
  ("Ask first", "Allow all", "Full access"); Ask first is the quiet look and hides its words under
  `@3xl` (`:137`), the other two use the warning or danger look with their words.
- RuntimeIndicator (`RuntimeIndicator.tsx:176-183`) draws `Status` plus two hosts,
  `ModelSettingsHost` and `QuestionHost`, which the whole chat window relies on (the model settings
  panel and the model-change question). `Status` returns nothing for a chat not on a local model
  (`:283`). Its states: waiting for Studio (`:292-304`), loading with a percentage (`:309-351`),
  ready with the Model menu (Reload, Model settings…, Unload) and an optional note or waiting line
  (`:353-498`), failed with Model settings… and Try again or Choose another model (`:500-577`),
  Unloading… (`:579-581`), and not loaded with Load (`:590-651`), plus the waiting line under it
  (`:651-662`). Its lines use the header's container queries (`@max-xl`, `@min-[22.25rem]`, ...).
- The model chip already carries the status dot: green while this chat's model is ready, grey
  while not, the accent for an endpoint (`ModelPicker.tsx:88-105`). The ready line has no dot of
  its own on purpose (`RuntimeIndicator.tsx:412-413`).
- UsageLine (`UsageLine.tsx:137-194`) is itself a menu button whose words follow the header's
  width; the line's text comes from `usageLine(now, form)` (`src/lib/words.ts:1137`).
- Chat list: a fixed `w-64` (`src/components/Sidebar.tsx:210`), shown at start (`useState(true)`,
  `src/App.tsx:66`) in every section (`App.tsx:389`). It folds by itself only for the Panel
  (`App.tsx:95-160`, `listFitsBesidePanel` in `src/lib/layout.ts:23`), and that resize listener
  runs only while the Panel shows beside a shown list (`App.tsx:139-160`). The person moves the
  list with `toggleList` (`:169-182`; Ctrl/⌘ B at `:293-295`, and `app:toggle-sidebar` from
  Studio's and Voice's top bars at `:268-279`) and `showList` (`:186-193`; Show chats and Ctrl/⌘ K
  at `:316`). `RESIZE_SETTLE_MS = 150` (`layout.ts:14`). Notices sit in the list while it shows and
  under the header otherwise (`App.tsx:387`).
- Studio's top bar (`src/components/studio/TopBar.tsx`): `WIDE_REM = 48` (`:28`) and a private
  `useWide(ref)` (`:40-56`) that is false until measured. Starred and Grid are toggle buttons shown
  only outside Get models (`!localView`, `:90-114`), icons only under `@3xl`. `StudioMenu` (`:217`)
  gets `wide` and shows today's spend when the bar is narrow. Studio's and Voice's top bars always
  have their show-or-hide-list button (`studio/TopBar.tsx:76-83`, `voice/TopBar.tsx:18-26`).
  `STUDIO_BAR.starred` and `STUDIO_BAR.grid` already exist (`words.ts:1294-1295`).
- Preview: chat screens at the three sizes follow the Talk pattern, `TALK_SIZES`
  (`e2e/preview/shoot.mjs:651-655`), a push loop (`:700-710`) and `NOT_STUDIO` (`:46`, `:711`).
  The mock has `?approval=fullAccess` (`e2e/preview/mock/ipc.ts:105-107`) and `?load=arch`
  (`e2e/preview/mock/data.ts:1068-1097`), but no chat on an endpoint: every chat is on a local
  model (`data.ts:1137-1140`, `chatDetail`), so nothing shows the Cloud mark today.

### Design

#### B1.1 What the person sees

When the header is narrower than 56rem (896 px; the header, not the window), it is one row:

```
720x480, list folded, Ask first, local model ready:
[≡] [● Qwen3-8B-Q4_K_M ▾] [▬▬ ] [🛡] [… ]

720x480, list folded, Full access, a cloud model:
[≡] [● claude-sonnet ▾] (☁ Cloud) [▬▬] [⚠ Full access] [▣ Whole computer] [… ]

1024x768, list shown, failed load, Allow all:
[● gemma-4-12b ▾] [● Didn't load] [⚠ Allow all] [… ]
```

In order: Show chats (list folded); the model chip; the Cloud mark; the status chip; the approval
chip (an icon in Ask first, its words and colour in Allow all and Full access); the folder chip,
only in Full access, where it says Whole computer; then More ("…").

- **More** (`aria-label` "More for this chat") opens a menu:
  1. Tools: "Tools (3)", "Tools" with none on, or "Tools (unavailable)". Opens the Tools panel
     under More.
  2. The folder: "Folder: harnessUI" opens the Tools panel too (its Folders part is where folders
     are chosen and changed); with no folder, "Choose a folder…" opens the folder picker as the
     chip's "Add a folder…" does. Left out in Full access, where the folder chip itself is in the
     row (nothing is drawn twice).
  3. Thinking, only for a model that can think: a checkbox item reading "Thinking on", "Thinking
     off" or "Thinking low", as the wide button does.
  4. System prompt…: opens the same dialog.
  5. Panel beside the chat: a checkbox item, ticked while the Panel is open.
  6. After a separator, the usage line as text (not an item), in its long form, whole in its
     tooltip.
- **The status chip** shows a dot and at most one short word. It opens a popover with the model's
  whole line, exactly as the wide header draws it, with all its actions (Load, Try again, Choose
  another model, Model settings…, Reload, Unload, Cancel, Stop Studio job), then the meter and the
  speed. The chip also carries the meter's small bar whenever there is a usage number, so how full
  the chat is stays in sight.

  | State (as `Status` decides it today) | Dot | Word | Accessible name |
  |---|---|---|---|
  | ready, nothing under it | none (the model chip's dot is already green) | none | "Model ready" |
  | ready with a note | amber | none | "Model ready, with a note" |
  | loading | a small spinner | "45%", or "Loading" before a percentage | "Loading the model, 45%" |
  | failed | red | "Didn't load" | "Didn't load" |
  | file this version can't open | red | "Can't open" | "Can't open" |
  | not loaded (also another chat's model ready) | none (the chip's dot is grey) | "Not loaded" | "Not loaded" |
  | unloading | a small spinner | "Unloading" | "Unloading" |
  | a change waits, or a load waits for Studio | amber | "Waiting" | "Waiting" |
  | endpoint chat with a usage number | none | none (the bar only) | "How much it can remember" |
  | endpoint chat, nothing yet | no chip | | |

  The dot follows the model chip's rule (one dot per meaning): no green dot of its own beside the
  chip's green one.
- **Approval chip**: Ask first is the icon alone, `aria-label` "Approval mode: Ask first". Allow all
  and Full access keep their words and colour. Its menu and confirmations do not change.
- At 56rem and wider the header is drawn exactly as today (B2 changes the wide layout later).
- The chat list (B1.2) starts folded in a window under 800 px and folds when the window is made
  narrower than 800 px, in Chat, Studio and Voice. A list the app folded for width comes back at
  800 px or more. A list the person showed (Show chats, Ctrl/⌘ B, Ctrl/⌘ K, the list button in
  Studio's and Voice's top bars) stays until the person folds it.
- Studio's top bar (B1.3) is one row at 720 px. Under 48rem, Starred and Grid are checkbox items in
  its "…" menu (outside Get models only, as the buttons are), and the buttons are not drawn.

**One row, and when a second row is allowed.** Ask first and a local model fit one row at every
compact width the app can have. Full access with Whole computer cannot fit one row in the
narrowest headers: with the Panel open at 1200 px the header is about 390 px wide, and the model
chip (156 px at its narrowest, so 12 characters of the name show), Full access (about 112 px),
Whole computer (about 142 px) and More (28 px) are already 438 px. Rule 8 wins over the height: in
that case the approval and folder chips, with More after them, go to a second row (at most 90 px
in all). They never go into a menu and are never cut. Everything else stays on the first row.
See Risks, item 1.

#### B1.1 How it works

- **`src/lib/useWide.ts` (new file)**: `useWide(ref: RefObject<HTMLElement | null>, rem: number,
  unmeasured: boolean): boolean`. Measured in `useLayoutEffect` (so the first paint has the right
  layout) and again on every ResizeObserver callback: `width >= rem * root font size`. A width of 0
  (jsdom, or a section hidden with `display: none`) never changes the answer: before the first
  non-zero width it is `unmeasured`, after it the last answer stays.
  - Studio's bar calls `useWide(barRef, 48, false)`: false until measured, which is today's
    behaviour (today's 0-width result is also false). The private hook and `WIDE_REM` usage move
    out of `studio/TopBar.tsx`; Studio looks the same.
  - The chat header calls `useWide(headerRef, 56, true)`: an unmeasured header is wide, so every
    existing ChatView test (jsdom gives 0) keeps today's header. Only tests that stub a width see
    the compact one. The header's width does not depend on its contents, so there is no loop.
- **`src/store/header.ts` (new file)**, zustand:
  ```ts
  interface HeaderState {
    /** The Tools panel of the shown chat is open. */
    toolsOpen: boolean;
    setToolsOpen(open: boolean): void;
    /** Tools switched on in the shown chat, as ToolsPanel last counted them; null until read. */
    toolCount: number | null;
    setToolCount(n: number | null): void;
  }
  export function toggleThinking(chatId: number, thinking: boolean): void; // the Thinking click
  ```
  `toggleThinking` is the body of the Thinking button's click (`ChatView.tsx:686-691`) moved here,
  so the wide button and More call one function (it uses `useApp.getState()` for `openChat` and
  `showError`). The store is in-memory only and never saved.
- **ToolsPanel** (`ToolsPanel.tsx`):
  - `open`/`setOpen` (`:150`) become `useHeader((s) => s.toolsOpen)` and `setToolsOpen`; the three
    inner `setOpen(false)` calls become `setToolsOpen(false)`.
  - The refresh moves from `onOpenChange` (`:334-340`) to an effect on the rising edge of
    `toolsOpen`: whenever it turns true, by its trigger, by More, or by `openToolsPanel`, the panel
    calls `refresh()` and `refreshChatState()` as it does today.
  - It publishes `enabled.length` (or null before its own list is read) with `setToolCount`.
  - On unmount (it is keyed by chat id, `ChatView.tsx:714`) it sets `toolsOpen` false and
    `toolCount` null, so a new chat's panel never opens by itself.
  - A new prop `compact`. Compact, it draws no trigger, only `<Popover.Anchor className="size-0
    self-end" />`; ChatView places it right after More, so the panel opens under More. Its
    `Popover.Content` gets `onCloseAutoFocus` that gives the focus to More (`[data-header-more]` in
    the same header) instead of the page.
- **Both `openToolsPanel` helpers** call `useHeader.getState().setToolsOpen(true)` instead of
  clicking `button[title="Tools for this chat"]`. FolderChip's keeps its signature (the `from`
  argument is no longer needed, but its callers stay as they are); `useDroppedPrograms.ts:55`
  becomes the same one line. Opening from a menu item (FolderChip's "Open in Tools panel", More's
  Tools and folder items) keeps the `onCloseAutoFocus` pattern of `FolderChip.tsx:296-301`: the
  item sets a ref, and the menu's close handler prevents the focus return and then opens the panel.
- **`chooseFolder(chatId)`**, exported from `FolderChip.tsx`: `add`'s body (`:212-215`) as a plain
  function (`ipc.approveFolder(chatId)`, then `useChatFolders.getState().load(chatId)`, errors to
  `showError`). The chip's "Add a folder…" calls it too.
- **`src/components/HeaderMoreMenu.tsx` (new file)**: a Radix DropdownMenu.
  ```ts
  props: {
    chatId: number;
    toolsUnsupported: boolean;          // as ToolsPanel's `unsupported`
    fullAccess: boolean;                // leaves the folder item out
    thinking: { on: boolean; word: "on" | "off" | "low" } | null;  // null: the model can't think
    onSystemPrompt: () => void;
    panelOpen: boolean;
    onPanel: (open: boolean) => void;
  }
  ```
  - Trigger: `${HEADER_CONTROL} w-7 justify-center`, an Ellipsis icon, `aria-label={HEADER.more}`,
    `data-header-more`.
  - Tools reads `useHeader((s) => s.toolCount)` for its words. The folder item reads the working
    folder's name with `useWorkingFolderName(chatId)` (`FolderChip.tsx:145-152`); opening More
    reloads the chat's folders (`useChatFolders.getState().load(chatId)`), because in Ask first and
    Allow all no FolderChip is mounted to poll them.
  - Thinking is a `DropdownMenu.CheckboxItem` (`checked={thinking.on}`) calling `toggleThinking`.
    Panel beside the chat is a `CheckboxItem` (`checked={panelOpen}`) calling `onPanel`.
  - System prompt… opens the dialog after the menu has closed (the same close-handler pattern), so
    the dialog keeps the focus.
  - The usage line: a `DropdownMenu.Separator`, then a `DropdownMenu.Label` holding `<UsageText />`,
    a new small export of `UsageLine.tsx` that reads `ipc.usageNow` with the same delay while it is
    mounted (only while More is open) and shows `usageLine(now, "wide")`, its title the same words.
    Nothing while the first reading is on its way.
- **ApprovalModeMenu** gets `compact?: boolean`. Compact and in Ask first: the words' span is not
  drawn and the `aria-label` is `HEADER.approvalAskFirst`. Everything else is unchanged.
- **RuntimeIndicator** gets `compact?: boolean` and `extra?: ReactNode` (ChatView passes the meter
  and the speed).
  - `export function compactStatus(input): { kind, dot, word, label } | null` is a pure function of
    what `Status` already reads (runtime, the chat's model ref, the waiting change and switch,
    `cantOpen`, the notes), giving the table above. Tested on its own.
  - Compact, RuntimeIndicator draws `<StatusChip />` plus `ModelSettingsHost` and `QuestionHost`
    once, as today. The hosts never move into the popover: they must stay mounted while it is
    closed.
  - StatusChip: a `HEADER_CONTROL` button with `data-header-status={kind}`, the dot, the word and
    the meter's bar, opening a Radix Popover. The popover's content is a size container
    (`@container w-[36rem] max-w-[calc(100vw-2rem)]`) holding the existing `Status` (not compact,
    not a copy), then `extra`. At 36rem the line's container queries pick its long forms ("Not
    loaded · Load", the whole ready line), as in a wide header. For an endpoint chat there is no
    `Status`; the chip shows only when `extra` has something (meter or speed).
- **ChatView** (`ChatView.tsx:626-744`): `headerRef` on the `<header>`, `const wide =
  useWide(headerRef, 56, true)`. Wide: the JSX is today's, byte for byte. Compact: the header is
  `flex flex-wrap items-center gap-1`, children in the row order above. The model chip takes the
  room left (`grow`, with its 9.75rem as the flex basis, so wrapping is decided on its narrowest
  width, not on a long name). The approval chip, the folder chip and More sit in one group with
  `ml-auto`, the only thing allowed to wrap. ToolsPanel is mounted with `compact` after More; the
  System prompt dialog is the existing one (`:994`). No UsageLine and no `data-model-status` are
  drawn in the compact header (they are in More and in the status popover).

#### B1.2 How it works

- `src/lib/layout.ts`: `export const LIST_FOLD_WIDTH = 800;` and `export function
  listFitsWindow(width: number): boolean` (`width >= LIST_FOLD_WIDTH`).
- `src/App.tsx`:
  - `useState(true)` (`:66`) becomes `useState(() => listFitsWindow(window.innerWidth))`.
  - New state `foldedForWidth` (starts as `!listFitsWindow(window.innerWidth)`) and
    `shownByPerson` (starts false).
  - `toggleList` and `showList` clear `foldedForWidth`; showing sets `shownByPerson`, folding by the
    person clears it.
  - A new resize listener, always on (separate from the Panel's, which runs only while the Panel
    shows, `App.tsx:139-160`), settles for `RESIZE_SETTLE_MS`, then, while the Panel does not
    show (the Panel's own listener covers every width under 800 while it shows, since
    `listFitsBesidePanel` is false there):
    - under 800 px, a shown list that is not `shownByPerson` folds, and `foldedForWidth` is set;
    - at 800 px or more, a list with `foldedForWidth` shows again and the flag clears.
  - With the Panel showing, a list with `foldedForWidth` stays folded on any resize; if the window
    then reaches 800 px but cannot hold the list beside the Panel, `foldedForWidth` turns into
    `foldedForPanel`, so it comes back when the Panel closes.
  - The Panel's fold logic (`foldedForPanel`, `movedBesidePanel`, `:95-160`) is unchanged, with one
    rule added where the Panel closes (`:118-121`): a list `foldedForPanel` comes back only if
    `listFitsWindow(window.innerWidth)` or it is `shownByPerson`; otherwise it stays folded and
    `foldedForWidth` is set. So the Panel never reopens a list in a window under 800 px that the
    person did not put there, and never reopens a width-folded one.
  - The listener is App's, so it works in Chat, Studio and Voice, also while the chat is hidden.
- Studio's and Voice's top bars already show their list button while the list is folded
  (`studio/TopBar.tsx:76-83`, `voice/TopBar.tsx:18-26`): nothing to add there.

#### B1.3 How it works

- `studio/TopBar.tsx` imports `useWide` from `src/lib/useWide.ts`. Two answers are needed:
  `useWide(barRef, 48, false)` for today's spend rule (unchanged), and `useWide(barRef, 48, true)`
  for Starred and Grid, so that an unmeasured bar keeps the two buttons (jsdom: the existing tests
  that click "Starred" and "Grid", see Risks).
- Under 48rem and outside Get models, the Starred and Grid buttons (`:90-114`) are not drawn, and
  `StudioMenu` (`:217`) gets two `DropdownMenu.CheckboxItem`s first, `STUDIO_BAR.starred` and
  `STUDIO_BAR.grid`, `checked` from the store, calling the same `setFilter({ starred: !starred })`
  and `setGrid(!grid)` with `props.onError`. The search box stays on the bar.

#### Offline, no account, no telemetry

Nothing here talks to the network or stores anything new. The header store and the list-fold
flags live in memory and are lost on restart, as the list's shown state is today. The usage line in
More reads the same local `usage_now` command the header already reads. No new Tauri command, no
schema step, no new dependency.

### Words

New block in `src/lib/words.ts` (B2 reuses `HEADER`; B1.3 needs no new words):

```ts
/** [0.5.0 B1] The chat header in a narrow window: one row, the rest in More. */
export const HEADER = {
  more: "More for this chat",
  /** B2.2 gives the wide Tools chip the same words. */
  tools: (n: number | null) => (n !== null && n > 0 ? `Tools (${n})` : "Tools"),
  toolsUnavailable: "Tools (unavailable)",
  folder: (name: string) => `Folder: ${name}`,
  chooseFolder: "Choose a folder…",
  thinking: (word: "on" | "off" | "low") => `Thinking ${word}`,
  systemPrompt: "System prompt…",
  panel: "Panel beside the chat",
  /** The approval chip's name when it shows only its icon. */
  approvalAskFirst: "Approval mode: Ask first",
  status: {
    /** The popover's name. */
    title: "Model status",
    ready: "Model ready",
    readyNote: "Model ready, with a note",
    loading: (pct: number | null) => (pct === null ? "Loading" : `${pct}%`),
    loadingName: (pct: number | null) => (pct === null ? "Loading the model" : `Loading the model, ${pct}%`),
    failed: "Didn't load",
    cantOpen: "Can't open",
    notLoaded: "Not loaded",
    unloading: "Unloading",
    waiting: "Waiting",
    /** An endpoint chat's chip, which holds only the meter. */
    memory: "How much it can remember",
  },
} as const;
```

CHANGELOG.md, 0.5.0, Changed (written by B1.1 and B1.2, not by this design step):
- "**The chat header is one row in a small window.** Below about 900 pixels of header, Tools, the
  folder, Thinking, the System prompt, the Panel and the usage line move into a More menu, and the
  model's state becomes a small chip that opens its whole line. Allow all, Full access, Whole
  computer and the Cloud mark always stay in sight."
- "**The chat list folds by itself in a window under 800 pixels**, in Chat, Studio and Voice, and
  comes back when the window is made wider. A list you showed yourself stays."
- B1.3: "**Studio's top bar is one row in a small window.** Starred and Grid move into its menu."

### Screens

What changes, light and dark:
- **1200x800**: the chat header as today (header about 944 px with the list shown: wide). Studio
  as today.
- **1024x768**: list shown, header about 768 px: the compact row. Studio's bar is exactly 48rem:
  wide, as today.
- **720x480**: the list folded at start; the compact row with Show chats first; Studio's bar on
  one row with Starred and Grid in its menu; Voice with the list folded.
- With the Panel open at 1024 and 1200: compact; Full access may use a second row (see Design).

New preview screens in `e2e/preview/shoot.mjs`, each pushed for every size in `TALK_SIZES`, ids
ending in the size tag:
- `b1-compact`: "Refactor the download queue" opened (B1.1).
- `b1-compact-more`: the same with More open (B1.1).
- `b1-compact-status`: `?load=arch`, the status chip's popover open (B1.1).
- `b1-compact-full`: `?approval=fullAccess&cloud=1`, a chat on a cloud model in Full access
  (B1.1). `cloud=1` is a new mock flag (`e2e/preview/mock/data.ts` `chatDetail`): the shown chats
  are on `provider:2:anthropic/claude-sonnet-4.5` with `cloudHost: "openrouter.ai"`.
- `b1-list-chat`, `b1-list-voice`: the first screen of Chat (`open(page, "")`) and of Voice (opened
  with `page.keyboard.press("Control+J")` under `platform: "Win32"`, since the sidebar's Voice tab is folded away at 720) (B1.2).
- `b1-studio`: Studio's first screen (`?view=studio`) (B1.2, B1.3; one screen, two items).

`b1-compact*`, `b1-list-*` go into `NOT_STUDIO` (as `:711` does for `t-`); `b1-studio-*` is
Studio's own and keeps the body-share rule. The existing chat screens at 720 (`t-*-720`,
`y20-shortcuts-*-720`) will show the compact header and a folded list: expected, and listed in the
PRs' before/after notes. `e2e/preview/README.md` lists the new screens and the `cloud=1` flag.

### Tests

Written first, seen failing, then the code.

- `src/lib/useWide.test.tsx` (new file):
  - `it("is false until measured, then follows the element's width across the threshold")`
  - `it("with unmeasured true, a width of 0 counts as wide")`
  - `it("a width of 0 after a real measure keeps the last answer")`
- `src/lib/testing/measure.ts` (new helper, no test of its own): a ResizeObserver stub that keeps
  its observers and calls them on demand (the model is `ChatView.test.tsx:481-506`), plus a
  `getBoundingClientRect` width for `header` elements. The no-op stubs in
  `AllowAllButton.test.tsx:6-11` and others never call back, so they cannot drive a width.
- `src/components/ChatView.header.test.tsx` (new file; header at 700 px, then at 1000 px):
  - `it("B1: under 56rem the header is one row: model, status chip, approval icon, More; no Tools, folder, System prompt or Panel buttons")`
  - `it("B1: a compact header keeps Allow all and Full access in words, Whole computer, and the Cloud mark")`
  - `it("B1: More lists Tools, the folder, Thinking only for a thinking model, System prompt and Panel, then the usage line")`
  - `it("B1: More leaves the folder out in Full access, where the folder chip is in the row")`
  - `it("B1: Tools in More, and openToolsPanel, open the Tools panel and read its tools again")`
  - `it("B1: the status chip opens the model line with Load, Try again and Model settings…")`
  - `it("B1: Panel beside the chat and Thinking in More act as the wide buttons do")`
  - `it("B1: at 56rem and wider the header is as before")`: the Panel button (`aria-label="Panel"`),
    the System prompt button and the Tools trigger are there, and no More.
- `src/components/RuntimeIndicator.test.tsx`:
  `it("B1: compactStatus gives each state its dot, word and name")` (every row of the table) and
  `it("B1: the compact chip keeps the model settings host mounted while its popover is closed")`.
- `src/components/AllowAllButton.test.tsx`:
  `it("B1: compact, Ask first is its icon named Approval mode: Ask first; Allow all and Full access keep their words")`.
- `src/components/ToolsPanel.test.tsx`:
  `it("B1: opened through the header store, the panel reads the chat's tools and folders again")` and
  `it("B1: a panel that goes with its chat leaves the header store closed")`.
- `src/components/MemoryErrorActions.test.tsx`:
  `it("Choose tools opens the Tools panel through the header store")`, replacing "Choose tools
  clicks the header's Tools button" (`:86-98`), whose fake button no longer stands for the app.
- `src/components/useDroppedPrograms.test.tsx` (`:205-239`) and `src/components/FolderChip.test.tsx`
  (`:518-524`): the same assertions, with the panel opened through the store (the FolderChip case
  already renders the real panel and keeps its check of the panel's heading).
- `src/lib/layout.test.ts`: `it("B1: the list fits a window of 800 px or more")`.
- `src/App.test.tsx`:
  - `it("B1: starts with the chat list folded in a window under 800 px")`
  - `it("B1: folds the list when the window is made narrower than 800 px, and shows it again at 800 px")`
  - `it("B1: a list the person showed in a narrow window stays shown on resize")`
  - `it("B1: the Panel closing in a window under 800 px does not bring back a list the app folded")`
  - `it("B1: a list folded for width in Studio or Voice stays folded back in the chat")`
- `src/components/studio/TopBar.test.tsx` (new file):
  `it("B1: in a narrow bar, Starred and Grid are checkbox items in the Studio menu")` and
  `it("B1: in Get models, the narrow bar's menu has no Starred or Grid")`.
- E2e (Linux only, not run on the Mac or Windows): `p_header_layout`, as in step B1.1-6.
- Preview: the screens above, at the three sizes, light and dark, with `--strict`.

### Steps

Each step is one agent run. B1.1 is one PR (T3 overall, as planned), B1.2 and B1.3 one each.

| # | Step | Tier | Effort | Done when |
|---|---|---|---|---|
| B1.1-1 | `src/lib/useWide.ts` and its three tests; Studio's TopBar imports it (`(ref, 48, false)`) | T2 | S | The three tests pass; Studio's tests unchanged and green; Studio's preview screens match before |
| B1.1-2 | `src/store/header.ts`; ToolsPanel on the store (refresh on every open, count published, closed on unmount, `compact` anchor); both `openToolsPanel` on the store; the ToolsPanel, MemoryErrorActions, useDroppedPrograms and FolderChip tests | T2 | M | The new and changed tests pass; `grep -rn 'Tools for this chat"]' src` finds no click; the whole vitest suite green |
| B1.1-3 | `chooseFolder`, `toggleThinking`, `UsageText`; `HeaderMoreMenu.tsx`; the `HEADER` words | T2 | M | HeaderMoreMenu's items act as the wide controls (covered by the ChatView.header tests in -5); words.test green |
| B1.1-4 | `compact` on ApprovalModeMenu; `compactStatus`, StatusChip and its popover on RuntimeIndicator | T3 | M | The RuntimeIndicator and AllowAllButton tests pass; the hosts mount once |
| B1.1-5 | ChatView's compact branch (`useWide(headerRef, 56, true)`), the second-row rule for the approval group, and `ChatView.header.test.tsx` | T3 | M | All eight header tests pass; every existing ChatView test green with no change; the wide JSX unchanged (diff shows only the branch) |
| B1.1-6 | `p_header_layout`: at `HEADER_FOLDED_WIDTHS` and with the Panel open, height at most 50 px (90 px in Full access when the approval group wraps) and a `[aria-label="More for this chat"]` button; `panel()` uses More's "Panel beside the chat" when there is no Panel button; the not-loaded, loading and failed checks open the status chip first and read the popover; the mode selector accepts "Approval mode: Ask first"; the folder-name check reads More in a compact Ask first header; System prompt's words only in a wide header; 112 px kept for wide headers. The two RuntimeIndicator comments (`:186-196`, `:381-390`) say which limit is which | T2 | S | `python3 -m py_compile e2e/scripted_agent.py` passes; the PR says the probe was not run (Linux only) |
| B1.1-7 | Preview: `cloud=1` in the mock, the four `b1-compact*` screens, README | T2 | S | The 24 shots (4 x 3 sizes x 2 themes) taken with `--strict` and looked at; rule 8 visible in every Full access shot |
| B1.1-8 | CHANGELOG (B1.1 line), ARCHITECTURE.md (one line each for `src/store/header.ts` and `HeaderMoreMenu.tsx`), docs/MILESTONES.md manual check | T1 | S | `python3 -I scripts/docs_test.py` green |
| B1.2-1 | `LIST_FOLD_WIDTH`, `listFitsWindow` and the layout test; the five App tests | T2 | S | The new tests fail for the expected reason |
| B1.2-2 | App.tsx: initial state, `foldedForWidth`, `shownByPerson`, the settle listener, the Panel-close rule; retarget the existing narrow-window App tests (Risks, item 4); CHANGELOG line; `b1-list-*` and `b1-studio` screens | T2 | M | All App tests green; the 720 first screens of Chat, Studio and Voice show no list |
| B1.3-1 | `studio/TopBar.test.tsx`; Starred and Grid as menu items under 48rem; CHANGELOG line | T2 | S | The two tests pass; the existing Studio tests green; `b1-studio-720` one row; `b1-studio-1200` as before |

Tiers: T1 x1, T2 x8, T3 x2, T4 x0. B1.3 needs B1.1-1 (the shared hook) merged first.

### Owner decisions

None. B1 touches no OD. Rule 8 is kept, never bent: Allow all and Full access (chip colour and
words), Whole computer and the Cloud mark are never in a menu, at any width.

### Risks and open questions

Places where the planning notes and today's code differ, with the fix used above:

1. **One row with the Panel open is not possible in Full access.** The B1 notes require one row
   "at any width with the Panel open". With the Panel open at 1200 px the header is about 390 px,
   and Full access plus Whole computer plus the model chip at its narrowest do not fit (sums in the
   Design). Fix: one row everywhere for Ask first, and for Allow all and Full access wherever they
   fit (720 with the list folded, 1024 with the list shown); where they do not, only the approval
   group wraps to a second row (at most 90 px). The B1.1 reviewer checks this against the Panel
   shots. If the owner prefers one row at all costs, the only way is to cut the model chip under
   12 characters, which the real-app probe forbids today.
2. **The status popover cannot hold `<RuntimeIndicator />` whole.** RuntimeIndicator also mounts
   `ModelSettingsHost` and `QuestionHost` (`RuntimeIndicator.tsx:176-183`). In a popover they would
   be unmounted while it is closed, and Model settings… from anywhere else (MemoryErrorActions,
   UsageLine) would open nothing. Fix: the popover holds `Status` only; the hosts stay beside the
   chip.
3. **A green dot on the ready chip would repeat the model chip's.** The model chip already shows
   green while ready (`ModelPicker.tsx:88-105`) and the code removed a second dot on purpose
   (`RuntimeIndicator.tsx:412-413`). Fix: the ready chip has no dot; it shows the meter's bar.
   The table also gains the states the notes did not list: ready with a note, can't open,
   unloading, and an endpoint chat (whose `Status` is empty, `:283`).
4. **Existing App tests start at 720 px with the list shown.** The B1.2 notes say the existing App
   tests keep the list because jsdom is 1024 px wide, but the WW4-WW6 tests set 720 first
   (`src/App.test.tsx:401`, `:420`, `:448`, `:461`, `:506` with 720, `:814`), and two assert what
   B1.2 changes on purpose: "folds nothing without the Panel" resizes to 720 and expects the list
   (`:657-671`), and the Studio/Voice test expects the Panel's close to bring the list back at 720
   (`:755-800`, first `closePanel`). Fix: each test that only needs "a window too narrow for the
   list beside the Panel" starts at 1024 instead (the Panel rules are the same there; 1024 is
   already one of the widths the WW6 loop uses), keeping every assertion; the two assertions that
   contradict B1.2 change to the new rule, each with a comment naming B1.2. No test is deleted or
   skipped. This makes B1.2 an M, not the S planned.
5. **"A list the person showed stays."** The notes' design says a shown list folds unless the
   person showed it "while narrow", but their Done-when and hand check say a list the person
   showed stays until the person folds it, at any width. The Done-when is used (`shownByPerson`,
   set by any show, cleared only by the person's fold), which also keeps the existing WW6 test at
   `:755-800` (second half) green.
6. **Studio's tests click Starred and Grid as buttons.** jsdom measures Studio's bar at 0 px, which
   is narrow for `useWide(ref, 48, false)`; hiding the buttons there would break
   `StudioView.test.tsx:355-356`, `:750-755`, `Grid.test.tsx:197`, `:316`, `:328`, `:558` and
   `GetModels.test.tsx:340`. Fix: Starred and Grid follow `useWide(barRef, 48, true)` (an
   unmeasured bar keeps them), the spend keeps `false`.
7. **ToolsPanel is already controlled.** The notes say its Popover "becomes controlled"; it already
   is, by local state (`ToolsPanel.tsx:150`, `:332-341`), and its refresh runs in `onOpenChange`,
   which an outside `setToolsOpen(true)` would skip. Fix: the refresh moves to an effect on
   `toolsOpen` turning true, and the three inner `setOpen(false)` calls move to the store.
8. **The unsupported Tools chip has two labels.** "Tools (unavailable)" and a short "No tools"
   under `@max-md` (`ToolsPanel.tsx:350-359`); a count-only `tools(n)` does not cover it. Fix:
   More uses `HEADER.toolsUnavailable`; it has the room, so no short form.
9. **`useWide` changes signature.** Today it takes only `ref` and reads `WIDE_REM`
   (`studio/TopBar.tsx:28`, `:40-56`); `(ref, rem, unmeasured)` is a change, not a move, and adds
   the "a width of 0 keeps the last answer" rule (a hidden chat must not switch layout).
10. **More has no tool count to read.** ChatView does not know how many tools are on; ToolsPanel
    does. Fix: `toolCount` in the header store, published by ToolsPanel.
11. **In Ask first and Allow all no FolderChip is mounted to load the folders** (it polls them
    itself, `FolderChip.tsx:183-201`). Fix: More reloads them when it opens.
12. **No chat in the preview is on a cloud model**, so `b1-compact-full` needs the new `cloud=1`
    mock flag; and there are no `studio-main-720` or `voice-main-720` screens to reuse, so
    `b1-studio` and `b1-list-voice` are new.
13. **The real-app probe also sizes the window with the list shown at 720.** After B1.2 a resize
    to 720 folds a list the app placed, so the probe's "list shown at 720" rows measure a folded
    list unless it shows the list after resizing (`at_widths`, `e2e/scripted_agent.py:7009-7036`).
    B1.1-6 / B1.2 adjust it: `fold(False)` after the resize, which is a person's show and stays.
14. **docs/dev/0.5.0/ already exists** (design.md, plan.md and others); only chat-design.md is new.

Open questions: none for the owner. Hand checks that only the owner can do: the real window at
720x480 on Windows and on the Mac (half of a MacBook screen too), keyboard through More and the
status chip, NVDA or VoiceOver names of the icon-only approval chip and the status chip, and the
Linux probe.
