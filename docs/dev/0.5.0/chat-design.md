# harnessUI 0.5.0 - design: the chat screen (B1-B5)

The design blocks of the chat items in 0.5.0, one per item, each written before its code. The
release's short version is in docs/dev/0.5.0/design.md ("Part 2 - the chat screen") and the build
order in docs/dev/0.5.0/plan.md. Blocks are added in the plan's order: B1, B3, B2, B4, B5.

Rule kept by every header change in this file (B1, B2, B3): without opening anything, the person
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
  (`e2e/preview/shoot.mjs:651-655`), a push loop (`:712-722`) and `NOT_STUDIO` (`:46`, `:723`).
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
     tooltip. The usage menu's own rows (why a figure is missing, where the loaded model went,
     `UsageMenu`, `UsageLine.tsx:46-127`, mounted at `:189`) have no compact home in a chat: only that information is lost, since
     its one action, Model settings…, is also in the status chip's popover and the model menu. The
     welcome screen and the wide header keep the whole menu.
  7. B2 adds its items here: More takes them as `children`, drawn before the usage line.
- **The status chip** shows a dot and at most one short word. It opens a popover with the model's
  whole line, exactly as the wide header draws it, with all its actions (Load, Try again, Choose
  another model, Model settings…, Reload, Unload, Cancel, Stop Studio job), then the meter and the
  speed. The chip also carries the meter's small bar (the bar alone, never its numbers) when both
  `used` and `nCtx` are known, so how full the chat is stays in sight. A bar needs both: today
  `nCtx` is `live?.nCtx ?? (loadedHere ? runtime?.nCtx : null)` (`ChatView.tsx:520`), and
  `loadedHere` is false for any chat not on the loaded local model (`:438`). So a chat opened from
  the list before a reply this session (every endpoint chat, and a local chat whose model is not
  the loaded one) has `used` from its last reply's stored token counts (`:512-518`) and `nCtx`
  null, where `ContextMeter` draws only "N tokens" (`:158-166`). After a reply this session the
  final usage event fills `nCtx` (`src-tauri/src/turns.rs:2147-2157`; the mid-turn one sends none,
  `:1484-1490`), so that is the state at rest, not a passing one.

  The chip's meter part, decided by `used` and `nCtx` alone:
  - `used` and `nCtx` known: the bar (the same `h-1.5 w-12` track and fill as `ContextMeter`,
    `ChatView.tsx:175-176`), with the tooltip `contextMeterTitle(used, nCtx)` (`:144`).
  - `used` null, `nCtx` known (no reply yet, or replies with no token counts): the bar's empty
    track, no fill.
  - `nCtx` null, whatever `used` is: the `Gauge` icon (14 px, muted), with the tooltip
    `contextMeterTitle(used, null)` when `used` is known. Never "N tokens" on the chip.

  A ready chip, and an endpoint chip, is never an empty button: one of the three is always drawn.
  The chip is at least 28 px wide and keeps its name ("Model ready" for a local chat, "How much it
  can remember" for an endpoint chat), so Reload, Model settings… and Unload to free memory are
  always one click away. Chips with a word (loading, not loaded, ...) draw the bar after the word
  when both numbers are known, and nothing more when they are not.

  | State (as `Status` decides it today) | Dot | Word | Accessible name |
  |---|---|---|---|
  | ready, nothing under it | none (the model chip's dot is already green) | none (the bar, its empty track, or the Gauge icon) | "Model ready" |
  | ready with a note | amber | none | "Model ready, with a note" |
  | loading | a small spinner | "45%", or "Loading" before a percentage | "Loading the model, 45%" |
  | failed | red | "Didn't load" | "Didn't load" |
  | file this version can't open | red | "Can't open" | "Can't open" |
  | not loaded (also another chat's model ready) | none (the chip's dot is grey) | "Not loaded" | "Not loaded" |
  | unloading | a small spinner | "Unloading" | "Unloading" |
  | a change waits, or a load waits for Studio | amber | "Waiting" | "Waiting" |
  | endpoint chat with a usage number or a speed | none | none (the bar, or the Gauge icon with no context size) | "How much it can remember" |
  | endpoint chat, nothing yet | no chip | | |

  Waiting wins over ready, ready with a note and not loaded when both apply: `Status` draws the
  ready or not-loaded line with the waiting line under it (`RuntimeIndicator.tsx:478-481`, where
  the waiting line also takes the note's place, and `:651-660`), and the chip shows the part that
  asks for a look. So `kind` is `waiting` there.

  The dot follows the model chip's rule (one dot per meaning): no green dot of its own beside the
  chip's green one.
- **Approval chip**: Ask first is the icon alone, `aria-label` "Approval mode: Ask first". Allow all
  and Full access keep their words and colour. Its menu and confirmations do not change.
- **No chat open (the welcome screen, `detail` null).** Today this header holds the model chip and
  the usage line on its own row, 64 px high at 720x480 with the list folded (measured in the
  preview during review). Compact, it is one row: Show chats (list folded), the model chip, then
  the UsageLine itself (`UsageLine.tsx:137`) filling the rest of the row (`min-w-0 flex-1`), in
  whatever form the header's width picks (its icons form, `UsageLine.tsx:168`, in the narrowest),
  with its menu as today. There is no status chip (`Status` draws nothing without a chat,
  `RuntimeIndicator.tsx:283`), no approval chip, no folder chip and no More: every one of them
  needs a chat. At most 50 px. The row still renders `<RuntimeIndicator compact />`: with no chat
  it draws no chip, only `ModelSettingsHost` and `QuestionHost` (`RuntimeIndicator.tsx:176-183`),
  its only mount in the app, as it is today (`ChatView.tsx:652`, drawn with or without a chat).
  Without it, the model menu's "Settings for this model" (`ModelPicker.tsx:206-213`, on every
  model, chat or not) and a model-change question would open nothing.
- At 56rem and wider the header is drawn exactly as today (B2 changes the wide layout after B1.1,
  in this release).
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
This replaces the plan's B1.1 Done-when line "one row at most 50 px high (... any width with the
Panel open)" for that one case: with the Panel open the header is at most 50 px, except 90 px
when Allow all or Full access wraps. See Risks, item 1.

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
    /** A ToolsPanel is mounted (a chat is shown). */
    panelMounted: boolean;
    setPanelMounted(mounted: boolean): void;
  }
  /** Opens the shown chat's Tools panel; does nothing while no panel is mounted. */
  export function openToolsPanel(): void;
  ```
  `openToolsPanel` sets `toolsOpen` only while `panelMounted` is true, as today's click finds no
  button on the welcome screen and does nothing (`FolderChip.tsx:155-158`). So a stale `true` can
  never open the next chat's panel by itself. The store imports no other store; it is in-memory
  only and never saved.
- **`src/components/chatThinking.ts` (new file)**: `setThinking(chatId: number, next: boolean):
  void`, where `next` is the new value. It is the body of the Thinking button's click
  (`ChatView.tsx:686-691`: `ipc.setChatThinking(chatId, next)` then `openChat`, errors to
  `showError`, through `useApp.getState()`), so the wide button and More call one function. It
  sits beside ChatView, not in the header store, so the two stores stay apart.
- **ToolsPanel** (`ToolsPanel.tsx`):
  - `open`/`setOpen` (`:150`) become `useHeader((s) => s.toolsOpen)` and `setToolsOpen`; the three
    inner `setOpen(false)` calls become `setToolsOpen(false)`.
  - The refresh moves from `onOpenChange` (`:334-340`) to an effect on the rising edge of
    `toolsOpen`: whenever it turns true, by its trigger, by More, or by `openToolsPanel`, the panel
    calls `refresh()` and `refreshChatState()` as it does today.
  - It publishes `enabled.length` (or null before its own list is read) with `setToolCount`.
  - On mount it sets `panelMounted` true and `toolsOpen` false. On unmount (it is keyed by chat
    id, `ChatView.tsx:714`) it sets `panelMounted` false, `toolsOpen` false and `toolCount` null,
    so a new chat's panel never opens by itself.
  - A new prop `compact`. Compact, it draws no trigger, only `<Popover.Anchor
    className="pointer-events-none absolute inset-0" />`. ChatView wraps More and the compact
    ToolsPanel in one `<span className="relative inline-flex">`, so the anchor covers More's own
    box: it takes no room and no flex gap in the row (a zero-size flex child would add a `gap-1`
    and could tip the row into a wrap), and the panel opens under More. Its `Popover.Content` gets
    `onCloseAutoFocus` that gives the focus to More (`[data-header-more]` in the same header)
    instead of the page.
- **Both `openToolsPanel` helpers** call the store's `openToolsPanel()` instead of clicking
  `button[title="Tools for this chat"]`. FolderChip's keeps its signature (the `from` argument is
  no longer needed, but its callers stay as they are); `useDroppedPrograms.ts:55` becomes the same
  one line. Opening from a menu item (FolderChip's "Open in Tools panel", More's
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
    /** Items another item adds (B2), drawn after Panel beside the chat, before the usage line. */
    children?: ReactNode;
  }
  ```
  More is drawn only with a chat open (`detail` not null); the welcome screen has no More.
  - Trigger: `${HEADER_CONTROL} w-7 justify-center`, an Ellipsis icon, `aria-label={HEADER.more}`,
    `data-header-more`.
  - Tools reads `useHeader((s) => s.toolCount)` for its words. The folder item reads the working
    folder's name with `useWorkingFolderName(chatId)` (`FolderChip.tsx:145-152`). HeaderMoreMenu
    loads the chat's folders (`useChatFolders.getState().load(chatId)`) when it mounts and when
    `chatId` changes, so the first label is already right, and again each time More opens,
    because in Ask first and Allow all no FolderChip is mounted to poll them.
  - Thinking is a `DropdownMenu.CheckboxItem` (`checked={thinking.on}`) calling
    `setThinking(chatId, !thinking.on)`.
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
    `cantOpen`, the notes), giving the table above. Its `kind` is one of `ready`, `readyNote`,
    `loading`, `failed`, `cantOpen`, `notLoaded`, `unloading`, `waiting` and `endpoint`, with
    `waiting` winning over `ready`, `readyNote` and `notLoaded` (What the person sees). The meter
    part (bar, empty track or Gauge) is a second pure function, `chipMeter(used, nCtx)`, of the
    two numbers alone. Both are tested on their own.
  - Compact, RuntimeIndicator draws `<StatusChip />` plus `ModelSettingsHost` and `QuestionHost`
    once, as today. The hosts never move into the popover: they must stay mounted while it is
    closed.
  - **The restart note's clearing moves up.** Today `Status` reads `useRestartNote` (`:255`) and
    its `wasGenerating` effect (`:272-277`) clears the note once a reply ends. In a compact header
    `Status` is mounted only while the popover is open, yet the chip's amber "ready with a note"
    comes from the same notes (`runtimeNotes(..., { restarted, hasMessages })`, `:73`, `:354`).
    So the effect moves into a small hook, `useClearRestartNoteAfterReply()`, called by
    `RuntimeIndicator` itself, which is mounted in both layouts; `Status` keeps only the read.
    It is the only state-clearing effect in `Status` (its other hooks are two `usePoll` reads,
    `:280-281`, which only feed the popover's lines and need not run while it is closed).
  - StatusChip: a `HEADER_CONTROL` button with `data-header-status={kind}`, the dot, the word and
    the meter part from `chipMeter` (the bar only with both `used` and `nCtx`; otherwise the empty
    track or the Gauge icon, as above), opening a Radix Popover. The popover's content is an unpadded size container
    (`<div className="@container w-[36rem] max-w-[calc(100vw-2rem)]">`) inside the padded box
    (`p-2` on an outer element), because a container query measures the content box: padding on
    the container itself would put it under 36rem. It holds the existing `Status` (not compact,
    not a copy), then `extra`. At 36rem the line's container queries pick its long forms ("Not
    loaded · Load", the whole ready line), as in a wide header. For an endpoint chat there is no
    `Status`; the chip shows only when `extra` has something (meter or speed).
- **ChatView** (`ChatView.tsx:626-744`): `headerRef` on the `<header>`, `const wide =
  useWide(headerRef, 56, true)`. Wide: the JSX is today's, byte for byte, but for `data-chat-header`. Compact: the header is
  `flex flex-wrap items-center gap-1`, children in the row order above. The model chip takes the
  room left (`grow`, with its 9.75rem as the flex basis, so wrapping is decided on its narrowest
  width, not on a long name). The approval chip, the folder chip and More sit in one group with
  `ml-auto`, the only thing allowed to wrap. ToolsPanel is mounted with `compact` beside More in
  the `relative` wrapper described above; the System prompt dialog is the existing one (`:994`).
  With a chat open, no UsageLine and no `data-model-status` are drawn in the compact header (they
  are in More and in the status popover). With no chat open (`detail` null) the row is Show
  chats, the model chip, `<RuntimeIndicator compact />` (no chip without a chat, only the two
  hosts, so it takes no room) and the UsageLine (`min-w-0 flex-1`), as in What the person sees.
  RuntimeIndicator is rendered exactly once in every layout, with or without a chat. The
  `<header>` gets `data-chat-header` in both layouts, for the preview's height check.
  - ToolsPanel sits in a different place in the two layouts (inside `data-header-controls` when
    wide, beside More when compact), so a window resized across 56rem remounts it: an open Tools
    popover closes and its tools are read again. Accepted: a resize across the line is rare and
    nothing is lost (the switches are saved on each click).

#### B1.2 How it works

- `src/lib/layout.ts`: `export const LIST_FOLD_WIDTH = 800;` and `export function
  listFitsWindow(width: number): boolean` (`width === 0 || width >= LIST_FOLD_WIDTH`). A width of
  0 counts as fitting, the rule `useWide` has: the main window is created hidden and shown after
  setup (`src-tauri/src/lib.rs:902-918`), and whether WebView2 and WKWebView report
  `innerWidth` before it shows is not verified. If it were 0, the list would otherwise start
  folded at 1200x800 and no resize event would bring it back.
- `src/App.tsx`:
  - `useState(true)` (`:66`) becomes `useState(() => listFitsWindow(window.innerWidth))`.
  - New state `foldedForWidth` (starts as `!listFitsWindow(window.innerWidth)`), `shownByPerson`
    (starts false) and `shownWhenFolded` (starts false; see the Panel rule below).
  - `toggleList` and `showList` clear `foldedForWidth`; showing sets `shownByPerson`, folding by the
    person clears it.
  - A new resize listener, always on (separate from the Panel's, which runs only while the Panel
    shows, `App.tsx:139-160`), settles for `RESIZE_SETTLE_MS`, then, while the Panel does not
    show (the Panel's own listener covers every width under 800 while it shows, since
    `listFitsBesidePanel` is false there):
    - under 800 px, a shown list that is not `shownByPerson` folds, and `foldedForWidth` is set;
    - at 800 px or more, a list with `foldedForWidth` shows again and the flag clears.
  - With the Panel showing, a list with `foldedForWidth` stays folded on any resize (a resize
    never shows the list while the Panel shows, WW5). On any settled resize to 800 px or more
    while the Panel shows, whether or not the list could sit beside the Panel, `foldedForWidth`
    turns into `foldedForPanel` (and `shownWhenFolded` is false), so the Panel-close rule below
    brings it back. The Panel's own listener cannot do this: it runs only while the list is shown
    (`App.tsx:140`). Example: at 700 px the list folds for width, the Panel opens, the window
    goes to 1400 px, the Panel closes: the list comes back. Narrowed under 800 px again before the
    Panel closes, the Panel-close rule finds the window too narrow and sets `foldedForWidth` again.
  - The Panel's fold logic (`foldedForPanel`, `movedBesidePanel`, `:95-160`) is unchanged, with one
    rule added where the Panel closes (`:118-121`). When the Panel folds the list it keeps
    whether the list was `shownByPerson` at that moment (`shownWhenFolded`) and clears
    `shownByPerson`. When the Panel closes, a list `foldedForPanel` comes back only if
    `listFitsWindow(window.innerWidth)` or `shownWhenFolded`; otherwise it stays folded and
    `foldedForWidth` is set. A list the Panel brings back counts as placed by the app again (the
    Panel took its turn, WW6), so a later narrow window folds it. So the Panel never reopens a
    list in a window under 800 px that the person did not put there, and never reopens a
    width-folded one. This keeps the WW6 loop at 720 (`App.test.tsx:496-521`: the person shows the
    list, the Panel folds it, closing the Panel brings it back) and the second pass of
    `:755-800` (the list the Panel brought back in the first pass is the app's and folds at 720)
    green as they are.
  - The listener is App's, so it works in Chat, Studio and Voice, also while the chat is hidden.
- Studio's and Voice's top bars already show their list button while the list is folded
  (`studio/TopBar.tsx:76-83`, `voice/TopBar.tsx:18-26`): nothing to add there.

#### B1.3 How it works

- What B1.2 already gives, and what B1.3 adds (sizes measured in the preview during review):
  with the list folded at 720 (B1.2), Studio's bar is 720 px wide and already one row, 49 px high,
  with Starred and Grid shown. With the list shown at 720 it is 464 px wide and 85 px high (two
  rows). B1.3 lowers the narrowest one-row bar from about 644 px to about 574 px (the review
  measured 631 and 561 px). The list takes 256 px (`w-64`, `Sidebar.tsx:210`), so with the list
  shown the newly one-row windows are about 830-899 px wide; under that, two rows as today. One rule at 48rem means Starred and
  Grid go into the menu at 720 with the list folded, where they would still fit: accepted, it
  keeps one threshold, and B1.3 stays because the plan and the notes ask for it.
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
- **720x480**: the list folded at start; the compact row with Show chats first; the welcome
  screen's one row (Show chats, model chip, usage line); Studio's bar on one row with Starred and
  Grid in its menu; Voice with the list folded.
- With the Panel open at 720, 1024 and 1200: compact; Full access may use a second row (see
  Design).

New preview screens in `e2e/preview/shoot.mjs`, each pushed for every size in `TALK_SIZES`, ids
ending in the size tag. The chat ones open their chat with a new helper, `openChatAt(page,
title)`: if no chat row is visible it shows the list (`window.dispatchEvent(new
Event("app:toggle-sidebar"))`, the event App listens to, `App.tsx:273`), clicks the row
(`openChat`, `:61`), then, in a viewport under 800 px, folds the list again with the same event.
So the screens look the same before and after B1.2.
- `b1-compact`: "Refactor the download queue" opened (B1.1).
- `b1-compact-more`: the same with More open (B1.1).
- `b1-compact-status`: `?load=arch`, the status chip's popover open (B1.1).
- `b1-compact-new`: `?fresh=1`, a chat whose first message has no reply yet, so the ready chip has
  no usage number and shows the bar's empty track (B1.1). The mock's runtime must be ready on
  this chat's model so `nCtx` is known; the builder checks it in the mock and says so in the PR. `fresh=1` is a new mock flag
  (`e2e/preview/mock/data.ts` `chatDetail`, `:1137`): the shown chat keeps only its first user
  message (today every mock chat has a reply with token counts, `:1189-1190`).
- `b1-compact-full`: `?approval=fullAccess&cloud=1`, a chat on a cloud model in Full access
  (B1.1). `cloud=1` is a new mock flag (`chatDetail`): the shown chats are on
  `provider:2:anthropic/claude-sonnet-4.5` with `cloudHost: "openrouter.ai"`. Opened from the
  list, its replies carry token counts (`:1189-1190`) and no context size (an endpoint chat is
  never `loadedHere`), so its chip shows the Gauge icon named "How much it can remember": the
  `used` known, `nCtx` null case at rest.
- `b1-compact-panel`: `b1-compact` with the Panel opened through More's "Panel beside the chat"
  (B1.1).
- `b1-compact-panel-full`: `b1-compact-full` with the Panel opened the same way (B1.1).
- `b1-compact-welcome`: `open(page, "")`, no chat open: the welcome screen's header (B1.1).
- `b1-list-chat`, `b1-list-voice`: the first screen of Chat (`open(page, "")`) and of Voice (opened
  with `page.keyboard.press("Control+J")` under `platform: "Win32"`, since the sidebar's Voice tab
  is folded away at 720) (B1.2).
- `studio-main`: Studio's first screen (`?view=studio`) (B1.2, B1.3; one screen, two items). Named
  so that its 720 shot is the `studio-main-720` the plan's B1.3 Done-when names.

**The header check (new in shoot.mjs, B1.1-7).** A screen may carry `header: { max, see }`:
`max` maps a size tag to the most pixels the chat header may be high, and `see` lists marks that
must be visible. After `run`, the page measures `header[data-chat-header]`
(`getBoundingClientRect().height <= max[tag] + 0.5`) and, for each mark, finds its element and
checks that it has a non-zero box, is not `display: none` or `visibility: hidden`, and lies wholly
inside the viewport. The marks: `approval` (`header[data-chat-header] button[aria-label="Allow
all"]` or `[aria-label="Full access"]`), `whole` (`[data-folder-chip]` whose text is "Whole
computer"), `cloud` (`[data-cloud-mark]`), `more` (`[data-header-more]`) and `usage`
(`[aria-label="Computer usage"]`). A failure is pushed to `problems`, so `--strict` exits 1 (the
existing rule at `shoot.mjs:921-928` fails on any problem). The table gets a `header` column with
the height. The limits:
- 50 px at 720 and 1024 for `b1-compact`, `-more`, `-status`, `-new`, `-full` and `-welcome`;
  112 px (today's wide limit, `e2e/scripted_agent.py:6941`) at 1200, where these headers are wide.
- 50 px at every size for `b1-compact-panel`; 90 px at every size for `b1-compact-panel-full`.
- `see`: `more` on every `b1-compact*` with a chat; `approval`, `whole` and `cloud` on
  `b1-compact-full` and `b1-compact-panel-full`; `usage` on `b1-compact-welcome`.

`b1-compact*`, `b1-list-*` go into `NOT_STUDIO` (as `:723` does for `t-`); `studio-main-*` is
Studio's own and keeps the body-share rule. The existing chat screens at 720 (`t-*-720`,
`y20-shortcuts-*-720`) will show the compact header and a folded list: expected, and listed in the
PRs' before/after notes. `e2e/preview/README.md` lists the new screens, the header check and the
`cloud=1` and `fresh=1` flags. (Added by B2's block, Risk 4: the `b21-artifacts-<size>` screens
click the header's Panel button, `shoot.mjs:1019`, which the compact header at 1024 and 720 does
not have. B1.1-8 adds `openPanel(page)`, which clicks the Panel button when there is one and
otherwise More's "Panel beside the chat", uses it there and in `b1-compact-panel*`, and runs the
three `b21-artifacts-*` screens with `--strict`. B2's Screens give the helper in full.)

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
  - `it("B1: with no chat open the compact header is Show chats, the model chip and the usage line, with no More and no status chip")`
  - `it("B1: More's folder item names the chat's folder as soon as the compact header shows, before More is opened")`
  - `it("B1: openToolsPanel with no chat open does nothing, and the next chat's panel opens closed")`
  - `it("B1: with no chat open the compact header still mounts the model settings host: Settings for this model in the model menu opens its dialog")`
- `src/components/RuntimeIndicator.test.tsx`:
  - `it("B1: compactStatus gives each state its dot, word and name")` (every row of the table,
    with "ready, no usage number" as its own case: kind ready, no dot, no word, name "Model
    ready"; and a ready model with a change waiting, and a not-loaded one with a change waiting,
    both kind `waiting`)
  - `it("B1: the chip draws the bar only with both a usage number and a context size; otherwise the empty track or the Gauge icon, never an empty button")`:
    `chipMeter` and the drawn chip for `used` and `nCtx` known (bar), `used` null and `nCtx` known
    (empty track), `used` known and `nCtx` null (Gauge, tooltip `contextMeterTitle(used, null)`,
    no "tokens" text), both null (Gauge); and an endpoint chat with `used` known and `nCtx` null
    (Gauge, named "How much it can remember")
  - `it("B1: the compact chip keeps the model settings host mounted while its popover is closed")`
  - `it("B1: after a restart the chip shows its note, and once a reply ends the note and the amber dot go with the popover closed")`:
    `useRestartNote` shown, the chat with messages, `generation` set then cleared, the popover
    never opened; then `useRestartNote.getState().shown` is false and `data-header-status` is
    `ready`, not `readyNote`.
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
- `src/lib/layout.test.ts`: `it("B1: the list fits a window of 800 px or more, and a window not laid out yet (0 px)")`.
- `src/App.test.tsx`:
  - `it("B1: starts with the chat list folded in a window under 800 px")`
  - `it("B1: folds the list when the window is made narrower than 800 px, and shows it again at 800 px")`
  - `it("B1: a list the person showed in a narrow window stays shown on resize")`
  - `it("B1: the Panel closing in a window under 800 px does not bring back a list the app folded")`
  - `it("B1: a list folded for width in Studio or Voice stays folded back in the chat")`
  - `it("B1: a list folded for width while the Panel shows comes back when the Panel closes in a wide window")`:
    700 px (the list folds for width), the Panel opens, resize to 1400 px and wait the settle
    time, the Panel closes: the list is shown.
- `src/components/studio/TopBar.test.tsx` (new file):
  `it("B1: in a narrow bar, Starred and Grid are checkbox items in the Studio menu")` and
  `it("B1: in Get models, the narrow bar's menu has no Starred or Grid")`.
- E2e (Linux only, not run on the Mac or Windows): `p_header_layout`, as in step B1.1-6.
- Preview: the screens above, at the three sizes, light and dark, with `--strict`. The header
  check (see Screens) is the only check of the 50 px and 90 px numbers and of rule 8's marks that
  runs on the Mac and Windows: jsdom lays nothing out and `p_header_layout` runs on Linux only.

### Steps

Each step is one agent run. B1.1 is one PR (T3 overall, as planned), B1.2 and B1.3 one each.

B1.1's acceptance with the Panel open is the Design's "One row, and when a second row is
allowed" paragraph, which replaces the plan's Done-when for that case: with the Panel open the
header is at most 50 px, except 90 px when Allow all or Full access wraps to a second row. Rule 8
outranks the height. The B1.1 PR repeats this sentence so that its reviewer checks the right
number.

| # | Step | Tier | Effort | Done when |
|---|---|---|---|---|
| B1.1-1 | `src/lib/useWide.ts` and its three tests; Studio's TopBar imports it (`(ref, 48, false)`) | T2 | S | The three tests pass; Studio's tests unchanged and green; Studio's preview screens match before |
| B1.1-2 | `src/store/header.ts` (with `panelMounted` and `openToolsPanel()`); ToolsPanel on the store (refresh on every open, count published, mounted flag, closed on mount and unmount, `compact` anchor); both `openToolsPanel` helpers on the store; the ToolsPanel, MemoryErrorActions, useDroppedPrograms and FolderChip tests | T2 | M | The new and changed tests pass; `grep -rn 'Tools for this chat"]' src` finds no click; the whole vitest suite green |
| B1.1-3 | `chooseFolder`, `setThinking` (`src/components/chatThinking.ts`), `UsageText`; `HeaderMoreMenu.tsx` (folders loaded on mount, `children` slot); the `HEADER` words | T2 | M | HeaderMoreMenu's items act as the wide controls (covered by the ChatView.header tests in -5); words.test green |
| B1.1-4 | `compact` on ApprovalModeMenu; `compactStatus` (waiting wins), StatusChip and `chipMeter` (the bar only with `used` and `nCtx`; else the empty track or Gauge) and its popover (unpadded `@container`); the restart note's clearing moved to `RuntimeIndicator` | T3 | M | The four RuntimeIndicator tests and the AllowAllButton test pass; the hosts mount once; every existing RuntimeIndicator test green unchanged |
| B1.1-5 | ChatView's compact branch (`useWide(headerRef, 56, true)`), the welcome-screen row (with `<RuntimeIndicator compact />` for its hosts), `data-chat-header`, the second-row rule for the approval group, and `ChatView.header.test.tsx` | T3 | M | All twelve header tests pass; every existing ChatView test green with no change; the wide JSX unchanged (diff shows only the branch and `data-chat-header`) |
| B1.1-6 | `p_header_layout`: at `HEADER_FOLDED_WIDTHS` and with the Panel open, height at most 50 px (90 px in Full access when the approval group wraps) and a `[aria-label="More for this chat"]` button; `panel()` uses More's "Panel beside the chat" when there is no Panel button; the not-loaded, loading and failed checks open the status chip first and read the popover; the mode selector accepts "Approval mode: Ask first"; the folder-name check reads More in a compact Ask first header; System prompt's words only in a wide header; 112 px kept for wide headers; in `at_widths` (`e2e/scripted_agent.py:7009-7036`) `fold(False)` after each resize, so the "list shown at 720" rows still have the list shown after B1.2 (Risks, item 14). The two RuntimeIndicator comments (`:186-196`, `:381-390`) say which limit is which. `p_reverse_tools` (`e2e/scripted_agent.py:6118`) and `p_reverse_engineering` (`:7681`) also click `button[title="Tools for this chat"]`: they run at the default 1200x800 with the list shown, where the header is about 944 px (59rem, above 56rem) and wide, so the button is there and they stay as they are; the step says so in a comment beside each click | T2 | S | `python3 -m py_compile e2e/scripted_agent.py` passes; the PR says the probe was not run (Linux only) |
| B1.1-7 | Preview harness: the header check in `shoot.mjs` (`header: { max, see }`, the `header` column, failures to `problems`), `openChatAt`, the `cloud=1` and `fresh=1` mock flags, README | T2 | S | A deliberately wrong limit (for example 10 px on one screen, tried locally and not committed) makes `--strict` exit 1 with the screen named; the existing screens unchanged |
| B1.1-8 | Preview: the eight `b1-compact*` screens with their header limits | T2 | S | The 48 shots (8 x 3 sizes x 2 themes) taken with `--strict`, exit 0, and looked at; rule 8 visible in every Full access shot; the ready chip in `b1-compact-new` shows its empty track; the chip in `b1-compact-full` shows the Gauge icon, with no "tokens" text |
| B1.1-9 | CHANGELOG (the B1.1 Changed line, and a Known limits line: the Linux probe `p_header_layout` not run; whether WebView2 and WKWebView report `innerWidth` before the first show not verified; the owner's hand checks at the end of Risks still to do), ARCHITECTURE.md (one line each for `src/store/header.ts` and `HeaderMoreMenu.tsx`), docs/MILESTONES.md manual check | T1 | S | `python3 -I scripts/docs_test.py` green |
| B1.2-1 | `LIST_FOLD_WIDTH`, `listFitsWindow` and the layout test; the six App tests | T2 | S | The new tests fail for the expected reason |
| B1.2-2 | App.tsx: initial state, `foldedForWidth`, `shownByPerson`, the settle listener (with the 800 px turn of `foldedForWidth` into `foldedForPanel` while the Panel shows), the Panel-close rule; retarget the existing narrow-window App tests exactly as listed in Risks, item 4; CHANGELOG line; `b1-list-*` and `studio-main` screens | T2 | M | All App tests green; every change to an existing App test is one of item 4's, with its comment; the 720 first screens of Chat, Studio and Voice show no list |
| B1.3-1 | `studio/TopBar.test.tsx`; Starred and Grid as menu items under 48rem; CHANGELOG line | T2 | S | The two tests pass; the existing Studio tests green; `studio-main-720` one row with the list folded (B1.2's first screen; the shot is taken after B1.2 is merged, or with the list folded by hand); with the list shown at 720 the bar is 464 px and two rows, expected and accepted; `studio-main-1200` as before |

Tiers: T1 x1, T2 x9, T3 x2, T4 x0. B1.3 needs B1.1-1 (the shared hook) merged first, and B1.2
for its `studio-main-720` shot (the list folded at start).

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
   group wraps to a second row (at most 90 px). Rule 8 outranks the height, so this is a
   correction of the plan's line, not a choice left open: the Steps section and the B1.1 PR say
   that it replaces the plan's Done-when for the Panel-open case, and the preview's header check
   (`b1-compact-panel-full`, 90 px) and `p_header_layout` hold it. The only way to one row would
   be to cut the model chip under 12 characters, which the real-app probe forbids today.
2. **The status popover cannot hold `<RuntimeIndicator />` whole.** RuntimeIndicator also mounts
   `ModelSettingsHost` and `QuestionHost` (`RuntimeIndicator.tsx:176-183`). In a popover they would
   be unmounted while it is closed, and Model settings… from anywhere else (MemoryErrorActions,
   UsageLine) would open nothing. Fix: the popover holds `Status` only; the hosts stay beside the
   chip. The same holds for `Status`'s one state-clearing effect, the restart note's
   (`RuntimeIndicator.tsx:272-277`): it moves to `RuntimeIndicator`, or the note and the chip's
   amber dot would stay until the person opens the popover.
3. **A green dot on the ready chip would repeat the model chip's.** The model chip already shows
   green while ready (`ModelPicker.tsx:88-105`) and the code removed a second dot on purpose
   (`RuntimeIndicator.tsx:412-413`). Fix: the ready chip has no dot; it shows the meter's bar,
   or its empty track (or the Gauge icon) before there is a usage number, so it is never empty.
   The table also gains the states the notes did not list: ready with a note, can't open,
   unloading, and an endpoint chat (whose `Status` is empty, `:283`).
4. **Existing App tests start at 720 px with the list shown.** The B1.2 notes say the existing App
   tests keep the list because jsdom is 1024 px wide, but the WW4-WW6 block (`src/App.test.tsx:387-
   825`) sets 720 eight times and resizes to 720 in more. After B1.2 the list starts folded at
   720, so each is handled below. The fix keeps every assertion where the test only needs "a
   window too narrow for the list beside the Panel": it starts at 1024 instead, which is such a
   window (`listFitsBesidePanel(1024)` is false, `layout.ts:23-25`, and 1024 is already a width of
   the WW6 loop) but holds the list alone. Two assertions contradict B1.2 on purpose and change,
   each with a comment naming B1.2. No test is deleted, skipped or loosened. Every `at(720)`:
   - `:401` "folds away ... and comes back when it closes" (`at(720)` at `:402`): to 1024.
   - `:420` "stays folded when the Panel closes if the person folded it ..." (`:421`): to 1024.
   - `:448` "comes back when the chat gives way to Studio ..." (`:449`): to 1024 (at 720 the
     list is folded for width and stays folded in Studio, which is B1.2's own new test).
   - `:461` "is offered back by the chat's Show chats ..." (`:462`): to 1024 (its first check is
     that Show chats is absent, which needs the list shown at start).
   - `:506` the WW6 loop, `for (const width of [720, 1024])` (`at(width)` at `:507`): unchanged.
     At 720 the list starts folded, the Panel opens with nothing to fold, the person shows the
     list (the Panel closes), the Panel folds it again and closing the Panel brings it back
     (`shownWhenFolded`). Every assertion holds.
   - `:525` "Ctrl+B that closes the Panel sends the keyboard ..." (`:526`): unchanged. The list
     starts folded for width instead of for the Panel; Ctrl+B shows it and closes the Panel in
     both cases.
   - `:571` "folding the list never closes the Panel ..." (`:572`): to 1024 (Ctrl+B twice must
     end with the list shown, which needs it shown at start).
   - `:589` "Studio's and Voice's top bars show the list there ..." (`:590`): to 1024 (Studio
     must show the list the Panel folded; at 720 it was folded for width).
   - `:814` "never shows a list the person folded" (`:815`): to 1024. At 720 the first Ctrl+B
     would show the list instead of folding it.
   And the resizes to 720 in the WW5 block (`:623-825`):
   - `:657` "leaves the list where there is still room, and folds nothing without the Panel":
     the last check (`:664-667`, `closePanel`, `resize(720)`, then the list) changes to "the list
     is folded" with the comment "B1.2: under 800 px the app folds a list it placed, Panel or
     not", and the title becomes "leaves the list where there is still room beside the Panel".
   - `:755` "back in the chat after a window was made too narrow in Studio or Voice": the check
     after the first `closePanel` (`:775-776`) changes from "the list is shown" to "the list
     stays folded", with the comment "B1.2: folded for width at 720, the Panel's close does not
     bring it back", and one check is added after
     the next `resize(1280)` and wait (`:779-780`): the list is shown again. The rest holds.
   - `:634`, `:673`, `:715` and `:802` resize to 720 while the Panel shows, where the new
     listener does nothing; they hold unchanged.
   This makes B1.2 an M, not the S planned.
5. **"A list the person showed stays."** The notes' design says a shown list folds unless the
   person showed it "while narrow", but their Done-when and hand check say a list the person
   showed stays until the person folds it, at any width. The Done-when is used (`shownByPerson`,
   set by any show, cleared by the person's fold), which also keeps the existing WW6 test at
   `:755-800` (second half) green. One exception, kept from WW6: when the Panel takes its turn
   and folds a list the person showed, closing the Panel brings it back, and from then on it
   counts as the app's (`shownWhenFolded`, in B1.2 How it works).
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
    itself, `FolderChip.tsx:183-201`). Fix: More loads them when the compact header mounts, when
    the chat changes and each time More opens.
12. **No chat in the preview is on a cloud model, and every chat has a reply with token
    counts**, so `b1-compact-full` needs the new `cloud=1` mock flag and `b1-compact-new` the new
    `fresh=1`; and there are no `studio-main-720` or `voice-main-720` screens to reuse, so
    `studio-main` (named for the plan's B1.3 Done-when) and `b1-list-voice` are new. The existing
    chat screens open their chat from the list (`openChat`, `shoot.mjs:61-63`), which is folded at
    720 after B1.2, hence `openChatAt`.
13. **Nothing on the Mac or Windows measured the header's height.** jsdom lays nothing out,
    `p_header_layout` is Linux only, and `--strict` checked only sideways scroll, unanswered
    commands and the body share (`shoot.mjs:845-863`, `:921-928`). Fix: the header check in
    `shoot.mjs` (Screens, B1.1-7).
14. **The real-app probe also sizes the window with the list shown at 720.** After B1.2 a resize
    to 720 folds a list the app placed, so the probe's "list shown at 720" rows measure a folded
    list unless it shows the list after resizing (`at_widths`, `e2e/scripted_agent.py:7009-7036`).
    B1.1-6 adjusts it (it owns `p_header_layout`): `fold(False)` after the resize, which is a
    person's show and stays.
15. **docs/dev/0.5.0/ already exists** (design.md, plan.md and others); only chat-design.md is new.

Open questions: none for the owner. Hand checks that only the owner can do: the real window at
720x480 on Windows and on the Mac (half of a MacBook screen too), keyboard through More and the
status chip, NVDA or VoiceOver names of the icon-only approval chip and the status chip, a fresh
start at 1200x800 that shows the chat list (the window is created hidden, `src-tauri/src/lib.rs:905`;
`listFitsWindow` treats a width of 0 as wide in case the page reads it before the window shows),
and the Linux probe.

---

## B3. One clear next step when something is wrong

Sub-tasks in 0.5.0: B3.1 the not-loaded card, B3.2 middle-cut model names, B3.3 the too-long chat
as a notice, B3.4 one main button in the chat column. B6 (what the model is doing while you wait)
and B11 (the model menu) reuse ModelGate and the middle cut later in this release (designed in
`docs/dev/0.5.0/added/chat-ui.md`); neither is designed here. D3.2b (the idle unload,
`docs/dev/0.5.0/added/engine.md` 4.4) builds after B3 and changes one branch of it (Risks 16).

### Problem

A chat whose model is not loaded says so four times. The header chip names the model (grey dot),
the header line beside it says "Not loaded · Load", a row above the box says "gemma-4-12b… is not
loaded." with two bordered buttons of the same weight ("Load gemma-4-12b…" and "Continue with
Qwen3-8B…"), and the box's placeholder says "gemma-4-12b… is not loaded. Use a button above." After
Unload to free memory the placeholder points elsewhere again ("Choose Load at the top"). Nothing
tells the person which of the three Loads to press.

A long file name ends in an ellipsis in the header chip, which hides the part that tells two files
of one model apart (`…-Q4_K_M.gguf` against `…-Q5_K_M.gguf`).

A chat that no longer fits the model's memory shows a red alert, although nothing broke: the app
stopped on purpose. Under the reply, after its tool cards and its Regenerate row, come three
bordered buttons of equal weight (Model settings, Summarise and continue in a new chat, Start a
new chat), so the step that keeps the work going looks no different from the others.

### Today

- **ModelGate** (`src/components/ModelGate.tsx:23-66`): rendered by ChatView under the column, just
  above the box and outside the scroller (`src/components/ChatView.tsx:980`; the scroller is
  `:747-753`, `data-chat-scroller` at `:750`). It shows when the chat is on a local model, a
  runtime exists, the file can be opened and no switch is on its way (`:28`), and either nothing is
  loaded (`state === "stopped"`, `:30`) or another model is ready, starting or failed (`:31-34`).
  It is a plain row (`:42-48`, `role="group"`, `aria-label` "Model for this chat",
  `data-model-gate`): the sentence `g.notLoaded(name)` (`:49`), a `PANEL_BUTTON` `g.load(name)`
  with the tooltip `g.loadHint(name)` calling `pickModel(modelRef)` (`:50-52`), and, when another
  model is ready or starting, a second `PANEL_BUTTON` `g.continueWith(keep)` calling
  `pickModel(\`local:${keep}\`)` (`:53-62`). The tooltip `loadHint` says the loaded model is
  unloaded, also when nothing is loaded.
- **Words** (`src/lib/words.ts`): `CHAT_WORDS.modelGate` at `:2003-2011` (`group`, `notLoaded`,
  `load`, `loadHint`, `continueWith`, `continueHint`); `notLoadedBox` at `:2013`; `tooLong` at
  `:2017-2025`; `loadFailed`, `loadAgain`, `loadAnother` at `:1972-1977`.
- **The box's placeholder** (`ChatView.tsx:452-503`, shown at `src/components/Composer.tsx:689`):
  - another model ready, starting or failed (`otherModel`, `:445-451`): `CHAT_WORDS.notLoadedBox
    (name)` (`:478-482`);
  - stopped after Unload to free memory: a literal "The model was unloaded to free memory. Choose
    Load at the top to load it again." (`:484-487`);
  - the chat's own model failed: `CHAT_WORDS.loadFailed(...)` with the failure's next step, else
    "Choose Try again at the top." or "Choose another model at the top." (`:490-493`). ModelGate
    does not show then (the runtime holds this chat's model), and the header keeps Try again or
    Choose another model;
  - the fallback for a local model that is not ready (`:494-497`): "The model is not loaded. Pick
    it again from the list above." It is reached when nothing was ever loaded (`stopped` with no
    `unloadedPath`, where ModelGate does show), while a model unloads (`stopping`, where it does
    not) and before the first runtime status (`runtime` null, where it does not).
  - `talkChatFix` is set beside each (`:482`, `:486`, `:493`, `:496`); Talk's own Load button
    calls `pickModel` itself (`src/components/talk/TalkPanel.tsx:282-303`), not the header's.
- **RuntimeIndicator's not-loaded branch** (`src/components/RuntimeIndicator.tsx:583-663`): the
  state words ("Not loaded", "Unloaded to free memory", or a can't-open reason, `:590-595`), hidden
  under `@max-xl` (`:596`); with another model ready they are the words of the Model menu's
  `MORE_BUTTON` (`:602-626`; the one item unloads that model); then "·" and Load, or Choose another
  model for a file this version can't open (`:630-648`). The line's wrapper carries `title=
  {stateWords}` (`:602`), which the Linux probe finds as `[title="Not loaded"]`. With a change
  waiting, the waiting line and its Cancel go under it (`:651-662`). The branch is also reached
  with no ModelGate: for a can't-open file, and while a switch to this chat's model waits for a
  reply to end (`switching`, so the gate is hidden, but the loading line needs `!waitingLine`,
  `:308`).
- **The model chip's dot** (`src/components/ModelPicker.tsx:88-105`, `data-model-dot` at `:139`) is
  already grey while the chat's model is not the one loaded and ready. The ready line removed a
  second dot on purpose (`RuntimeIndicator.tsx:412-413`).
- **The chip's name** (`ModelPicker.tsx:140-142`): `<span data-model-name className="line-clamp-1
  break-all">`, cut at its end; the button's `aria-label` is "Model for this chat" (`:136`) and its
  `title` the whole name (`:137`). `ModelPicker.test.tsx:94-128` pins the classes and the whole
  text for a 44-character name. The probe `p_header_layout` reads `[data-model-name]`: its text by
  `innerText` (`e2e/scripted_agent.py:6778`), which must equal the button's `title` (`:6952`), and
  at least 12 characters shown (`:6732-6733`, `:6779-6781`, `:6953-6954`).
- **The middle cut exists in Studio**: `useCutNames(container, mark, names, unmeasured)` and
  `CutName` (`src/components/studio/CutName.tsx:17-22`, `:32-76`): the line holds the drawn name
  (`aria-hidden` when cut) plus an `sr-only` copy of the whole name, a hidden sizer, and
  `title={full}`. `useRoom` (`src/components/studio/useRoom.ts:45-80`) uses `unmeasured`
  characters where nothing is laid out (jsdom). `title={full}` is fixed on CutName's root
  (`CutName.tsx:47`); it takes no title of its own. The chip's own tooltip is not its name: for a
  catalog model `shownName` is the catalog's name and `shownTitle` the file's
  (`ModelPicker.tsx:86-87`, from `localModelName`'s `{ text, title }`).
- **The too-long error**: MessageItem draws `<ErrorBanner error={m.error} />` with no tone and no
  action (`src/components/MessageItem.tsx:450-454`). MemoryErrorActions is **not** drawn by
  MessageItem: ChatView draws it after the message's tool cards and its "Undo file changes" row
  (`ChatView.tsx:815-822`), with `newest={m.id === lastAssistantId}` (`:820`, `lastAssistantId`
  at `:303`), the same test MessageItem gets as `isLastAssistant` (`:789`). MessageItem is
  `memo`ised (`MessageItem.tsx:148`).
- **MemoryErrorActions** (`src/components/MemoryErrorActions.tsx:29-83`): every button is a
  `PANEL_BUTTON`, in this order: Model settings (its own `ModelSettingsAction`, `:13-20`, drawn
  for a local model, `:48`), Summarise (too long and newest only; `disabled` while any chat is
  being carried, `aria-busy` while this one is, "Summarising…" then, `:49-60`), Start a new chat
  (`:61-70`), Choose tools (`:71-75`), Edit pinned instructions (`:76-80`). `MEMORY_ERRORS` is
  `:10`. Its tests pin the order (`MemoryErrorActions.test.tsx:29-53`) and the busy state
  (`:67-84`).
- **ErrorBanner** (`src/components/ErrorBanner.tsx:14-87`): `tone="notice"` gives the amber
  tile, the Info icon and `role="status"` (`:25`, `:38-49`); `action` is one `PRIMARY_BUTTON`
  (`:57-66`) with a label, a click and an optional input delay, and no `disabled`, `aria-busy` or
  `title`; `also` is a `CARD_BUTTON` (`:67-71`). The row shows only with an action, `also` or
  details (`:55`).
- **Main buttons in the chat's `<main>`** (`ChatView.tsx:593`) today: the stopped turn's Continue
  (an ErrorBanner `action`, `:929-947`), the edit form's Send (`MessageItem.tsx:318-324`) and the
  box's Send (`Composer.tsx:779`, `aria-label="Send"`). Dialogs that portal out (ReplyChanges'
  confirm, `ReplyChanges.tsx:77`; Markdown's Open in browser, `Markdown.tsx:57`) are not in it.
- **Style constants** (`src/components/studio/styles.ts`): `PRIMARY_BUTTON` `:19`,
  `SECONDARY_BUTTON` `:22`, `NOTICE_CARD` `:29` (`p-4`, `rounded-2xl`), `GHOST_BUTTON` `:94-97`,
  `PANEL_BUTTON` `:101-104`. `.btn-primary` already styles `:disabled` and `aria-busy`
  (`src/styles.css:439-476`). Welcome's model card is the icon-tile pattern
  (`src/components/Welcome.tsx:49-56`, `:98-131`).
- **Preview mock**: chat 6 "Lisbon in March: 4-day plan" is on gemma-4-12b while Qwen3-8B is
  loaded (`e2e/preview/mock/data.ts:1061`, `CHAT_MODEL`), so it already shows ModelGate with
  Continue. Chat 5 "Vulkan or ROCm on a 7600?" is on the long-named model
  (`Qwen3-Coder-Next-32B-Instruct-abliterated-uncensored-Q5_K_M.gguf`, `data.ts:1059`) and its
  newest reply is a `context_full` error (`TOO_LONG`, `e2e/preview/mock/chats.ts:187-192`, `:258`), so it
  shows ModelGate and the too-long error together. `runtime_status` answers the fixed `RUNTIME`
  (`e2e/preview/mock/ipc.ts:1229-1230`); no flag makes it "nothing loaded" or another model.
- **Tests that pin today's words**: `ModelGate.test.tsx:40-130`; `ChatView.unloaded.test.tsx:153-161`,
  `:186-189`, `:231-250`, `:359-362`, `:388-400`; `ChatView.queue.test.tsx:184-191`;
  `ChatView.send.test.tsx:485`; `src/lib/words.test.ts:2103-2120`.
- **The Linux probes that read "Not loaded · Load"**: `p_model_settings` (`e2e/scripted_agent.py:
  4530-4543`: the placeholder after Unload, then `click_in_header("Load")`), `p_fine_control`
  (`:6372-6385`, `:6456-6463`: only when a header "Load" exists) and `p_header_layout`
  (`:6754`, `:6978-6983`, `:7059`).
- **No idle unload yet**: `grep -rn "unload_reason\|unloadReason" src src-tauri crates` finds
  nothing; a `stopped` status after Unload carries only `unloadedPath`. D3.2a adds
  `unload_reason` (`User` or `Idle { minutes }`) and D3.2b, which depends on B3.1, B3.3 and B3.4,
  draws the idle case.

### Design

#### What the person sees

```
1200x800, chat on gemma-4-12b, Qwen3-8B loaded:
header:  [● gemma-4-12b-it-Q4_K_M.gguf ▾] […]                ...
         ┌────────────────────────────────────────────────────────────────────────────┐
         │ [▣] This chat uses gemma-4-12b-it-Q4_K_M.gguf.  [ Load it ]  Use Qwen3-8B-Q4_K_M.gguf instead │
         └────────────────────────────────────────────────────────────────────────────┘
         [ Load a model to continue.                                              ]

720x480, chat on the long-named model, too long, Qwen3-8B loaded:
header:  [≡] [● Qwen3-Code…Q5_K_M.gguf ▾] […] [🛡] […]
         ... (i) This chat no longer fits in what the model can remember.
                 Start a new chat, or let the model remember more in Model settings.
                 [ Summarise and continue in a new chat ]  Start a new chat  Model settings
         ┌──────────────────────────────────────────────────────────────┐
         │ [▣] This chat uses Qwen3-Co…Q5_K_M.gguf.  [ Load it ]  Use Qwen3-8B… instead │
         └──────────────────────────────────────────────────────────────┘
```
(In the second sketch the card wins: Summarise is drawn as a secondary button, see B3.4. The
bracketed Summarise above shows its shape, not its weight there.)

- **One card** above the box when the chat's model is not loaded: an icon tile, "This chat uses
  <name>.", the main button **Load it**, and, when another model is ready or loading, the link
  "Use <other> instead". Load it does what Load does today; the link does what Continue does today.
- **The header goes quiet while the card shows.** The model chip keeps its grey dot (the status
  dot); the "Not loaded · Load" words and the header's Load are gone. When another model is ready,
  the Model menu (three dots, no words) stays, so its memory can still be freed from here. A
  waiting change keeps its line and Cancel.
- **The box says "Load a model to continue."** whenever the card shows: another model loaded,
  loading or failed, unloaded to free memory by the person, or nothing loaded since the app
  started. An unload because the model was not used (D3.2b, later in this release) is not one of
  these: there the header keeps its Load and the box stays usable (Risks 16).
- **Long names are cut in the middle** in the card (both names) and in the header chip, keeping the
  start and the quantisation and extension at the end. The whole name is the tooltip and is what a
  screen reader reads (the chip: as its description, see Risks 6).
- **A too-long chat** shows an amber notice inside the reply, not a red alert, with its buttons in
  the notice: **Summarise and continue in a new chat** as the main button (newest reply only, as
  today), then "Start a new chat" and "Model settings" as underlined links. Tools that do not fit
  and pinned instructions that do not fit get the same notice, with "Choose tools" or "Edit
  pinned instructions" and "Model settings" as links (no main button: either choice can fix them).
  Regenerate stays where it is, quiet.
- **One main button in the column.** Not counting a Send (the box's, or an open edit's), the
  chat's `<main>` never shows more than one `.btn-primary`. Order of precedence: the card's Load
  it, then Summarise, then a stopped turn's Continue. A button that loses is drawn as
  `SECONDARY_BUTTON` and keeps working.

#### B3.1 How it works: the card, the quiet header, the placeholder

- **`gateShows`**, exported from `ModelGate.tsx`:
  ```ts
  /** Whether ModelGate shows for this chat: a local model, a runtime, a file this version can
   *  open, no switch on its way, and nothing loaded or another model ready, starting or failed. */
  export function gateShows(
    modelRef: string | null,
    runtime: RuntimeStatus | null,
    cantOpen: boolean,
    switching: boolean,
  ): boolean;
  ```
  Exactly today's test (`ModelGate.tsx:28-35`), moved. ModelGate returns null when it is false.
  ChatView computes `const gate = detail !== null && gateShows(modelRef, runtime, cantOpen,
  switching)` once and uses it for the header's `quiet`, the placeholder and (B3.4) the main
  button. All hooks of ModelGate (the store reads, and B3.2's ref and `useCutNames`) are called
  above its early return; B6.2 later adds its `pressed` state there too.
- **The rule for an unload.** The card, the quiet header and `loadToContinue` are for a manual
  unload (Unload to free memory) and for a chat whose model was never loaded. An idle unload keeps
  the header's Load and a usable box, and belongs to D3.2b. B3 cannot tell the two apart (no
  `unload_reason` exists yet) and builds every `stopped` state as the manual one. When D3.2b
  lands it adds one condition inside `gateShows`, which already gets `runtime`: false when
  `runtime.unloadReason` is the idle one. ChatView's `gate` then turns the header back to its
  not-quiet line (where D3.2b names the minutes), skips the placeholder's `gate` branch, and gives
  the main button back to Summarise or Continue, with no other B3 code changed. Skipping the `gate`
  branch alone does not make the box usable: the chain then reaches the "local model not ready"
  branch (`ChatView.tsx:494-497`), which still disables it with "The model is not loaded. Pick it
  again from the list above." D3.2b's usable box (`docs/dev/0.5.0/added/engine.md` 4.4) therefore
  adds its own branch for the idle unload ahead of that one; that is D3.2b's code, not B3's. D3.2b
  adds the test `gateShows is false after an idle unload` beside B3.1's `gateShows` test.
- **The card** (same component, same `role="group"`, `aria-label={g.group}`, `data-model-gate`):
  ```tsx
  <div className="mx-auto w-full max-w-4xl px-4 pb-2">
    <div role="group" aria-label={g.group} data-model-gate
         className={`${NOTICE_CARD} flex flex-wrap items-center gap-x-3 gap-y-2`}>
      <span aria-hidden className="grid size-8 shrink-0 place-items-center rounded-lg bg-accent/10 text-accent">
        <HardDrive size={16} />
      </span>
      <p data-gate-text className="min-w-0 grow basis-48 text-sm">{g.uses(name)}</p>
      <div className="flex min-w-0 items-center gap-2">
        <button type="button" className={`${PRIMARY_BUTTON} shrink-0`}
                title={keep ? g.loadHint(name) : g.loadHintFree(name)}
                onClick={() => void pickModel(modelRef)}>{g.loadIt}</button>
        {keep && (
          <button type="button" className={LINK_BUTTON} title={g.continueHint(keepName)}
                  onClick={() => void pickModel(`local:${keep}`)}>{g.useInstead(keepName)}</button>
        )}
      </div>
    </div>
  </div>
  ```
  - `keep` is today's rule (`:38-39`): the other model when it is ready or starting, none when it
    failed or nothing is loaded. `name` and `keepName` come from `modelLabel` as today.
  - The accent tile with the local-model icon follows Welcome's model card (`Welcome.tsx:49-56`,
    `:103`), at the 32 px size of ErrorBanner's tile: this is a step to take, not a failure, so it
    is not amber.
  - `basis-48` with `grow` on the sentence: the row wraps only when the sentence would have less
    than 12rem, and before that the sentence takes the room left (B3.2 cuts the name into it).
    Until B3.2 the sentence wraps anywhere (`wrap-anywhere`), so a long name never pushes the
    buttons out.
  - The tooltip of Load it no longer claims that a loaded model is unloaded when none is
    (`loadHintFree`; Risks 13).
  - The `pb-1` of today's wrapper becomes `pb-2`, the gap the stopped-turn notice uses above the box
    (`ChatView.tsx:928`).
- **`LINK_BUTTON`**, new in `src/components/studio/styles.ts`, beside `GHOST_BUTTON`:
  ```ts
  /** [0.5.0 B3] A choice beside a main button, drawn as an underlined link: *Use … instead*,
   *  *Start a new chat*. A button (it acts), never a link to a place. */
  export const LINK_BUTTON = `${GHOST_BUTTON} underline underline-offset-2`;
  ```
- **RuntimeIndicator** gets `quiet?: boolean` (default false), passed on to `Status`. Only the
  not-loaded branch (`:583-663`) reads it. Quiet:
  - the wrapper span stays, with its `title={stateWords}` and `data-header-quiet`, holding an
    `sr-only` span with the state words ("Not loaded", or "Unloaded to free memory"), so a screen
    reader and the probe's `[title="Not loaded"]` (`e2e/scripted_agent.py:7059`) still find the
    state;
  - no visible words, no "·", no Load;
  - with another model ready, the Model menu's button with the three dots only, always the 24 x 24
    box (the `@max-xl` form of `MORE_BUTTON`, `:159-162`, at every width), `aria-label="Model
    menu"`, and the same one item (Unload <model> to free memory);
  - with a change waiting, the waiting line and its Cancel under it, as today (`:651-662`).
  No second dot is drawn: the model chip's grey dot is the status dot (Risks 8).
  Not quiet, the branch is exactly today's. A can't-open file never has the gate, so its
  "Choose another model" (and Open Voice) stay; so does the line with Load while a switch to this
  chat's model waits for a reply to end.
- **In B1.1's compact header**, `RuntimeIndicator` gets `quiet` beside `compact`. When `quiet` and
  `compactStatus(...).kind` is `notLoaded`, it draws `<Status quiet />` inline in place of the
  status chip (the Model menu's 24 px dots, or nothing visible), plus the two hosts as always. When
  `kind` is `waiting` (a change waits), the chip stays as B1 designs it ("Waiting", amber), and
  its popover's `Status` gets `quiet` too, so the popover shows the quiet line and the waiting line
  with Cancel. The header stays one row: the quiet line is at most 24 px high.
- **ChatView**: `<RuntimeIndicator quiet={gate} />` in the wide header (`:652`) and in B1.1's
  compact branch (with `compact` and `extra`). The welcome screen's `<RuntimeIndicator compact />`
  (no chat) never needs it.
- **The placeholder** (`ChatView.tsx:478-497`). The `otherModel` branch becomes a `gate` branch
  and the "unloaded" branch goes into it:
  ```ts
  else if (gate) {
    disabledReason = CHAT_WORDS.loadToContinue;
    talkChatFix = otherModel || runtime?.unloadedPath ? "load" : "chooseOrLoad";
  }
  ```
  It sits where the `otherModel` branch is (after the can't-open branch, before "still loading").
  By then `switching` and `cantOpen` are already handled, so `gate` is true exactly for another
  model ready, starting or failed, and for `stopped` (unloaded or never loaded). `talkChatFix`
  keeps today's value in each case, so Talk does not change.
  - `:490-493` (the chat's own model failed) **stays**: no card shows there, and the header still
    has Try again or Choose another model, so "at the top" is true (in B1.1's compact header those
    are in the status chip's popover, which is at the top).
  - `:494-497` **stays**, and is now reached only while a model unloads or before the first runtime
    status, where no card shows and the list above is the way to pick the model again.
  - `notLoadedBox`, `modelGate.notLoaded`, `modelGate.load` and `modelGate.continueWith` are
    removed once `grep -rn` finds no use in `src` (their only users are the lines above and their
    tests).
- **The Linux probes** (cannot run here; edited, `py_compile`d and said so in the PR):
  - `p_header_layout`: the `elsewhere` check (`:6978-6983`) wants the quiet line: no button whose
    text is "Load" in the header, a `[title="Not loaded"]` element, a "Model menu" button with no
    visible words, and `[data-model-gate]` with a "Load it" button in the column. The JS that reads
    `notLoaded` (`:6754`) keeps working through the kept `title`. `emitting` (`:7059`) is unchanged.
  - `p_model_settings` (`:4530-4543`): after Unload, the placeholder is "Load a model to continue."
    and the load is the card's: `s.click_button("Load it")` in place of `click_in_header("Load")`.
    The waits on "Unloaded to free memory" / "Not loaded" in `header()` still pass through the
    `sr-only` words (`innerText` includes them), and keep a comment saying so.
  - `p_fine_control` (`:6372-6385`, `:6456-6463`) already skips when the header has no "Load";
    its comment gains one line saying the card holds Load it while the header is quiet. Since the
    header is quiet in exactly the state that check needs, the check no longer runs at all: the
    real-app coverage of that indicator is gone until the probe measures the card's Load it
    instead. (The check only measures the "Not loaded · Load" line, `shown`, `cut` and
    `loadWhole`; it never presses Load.) B3.1-4 says so in the CHANGELOG's 0.5.0 Known limits (Words).
- **B2.3 agreement.** B3.1 owns the quiet form. B2.3's bordered Load applies to the line that is
  not quiet: Load while a switch waits, Choose another model and Open Voice for a can't-open file,
  and every RuntimeIndicator test that renders without `quiet`. B2.3 does not draw anything in the
  quiet form. B2.0-design records the same sentence. (Amended by B2's block, Risk 9: the border
  goes to the one Load / Choose another model button; Open Voice stays an underlined link.)

#### B3.2 How it works: middle-cut names

- **The card**: a ref on the card's group element, then
  `const [cut] = useCutNames(cardRef, "gate", [name], 40)` and
  `const [keepCut] = useCutNames(cardRef, "gate-other", keep ? [keepName] : [], 40)`: two marks,
  because `useRoom` gives a list the narrowest line's room (`useRoom.ts:33-37`), and the link has
  less room than the sentence.
  - The sentence splits around the name: `const [before, after] = g.uses("\u0000").split("\u0000")`,
    so the words stay one sentence in `words.ts`. It is drawn as
    `<p className="flex min-w-0 grow basis-48 items-baseline text-sm">` with `before` in a
    `whitespace-pre` span (keeps its trailing space in the flex row), `<CutName mark="gate"
    full={name} shown={cut} className="font-medium" />`, and `after`.
  - The link: the same split of `g.useInstead`, with `<CutName mark="gate-other" full={keepName}
    shown={keepCut} title={null} />` inside the button, and `min-w-0 max-w-64` on the button, so a
    long other name is cut at 16rem rather than wrapping the card. `LINK_BUTTON` is
    `GHOST_BUTTON`, an `inline-flex` with `gap-1.5` (`styles.ts:94-95`), whose anonymous flex items
    would drop the spaces at their edges and use the 6 px gap instead. So the button holds one
    child, `<span className="flex min-w-0 items-baseline">`, and inside it `before` ("Use ") and
    `after` (" instead") are `whitespace-pre` spans: the words' own spaces separate them, as in the
    sentence, and the gap never applies (the button's icon-free row has one item). `title={null}`
    leaves the button's own tooltip (`continueHint`) as the one shown over the name.
  - The accessible name of the link is "Use <whole name> instead" (CutName's `sr-only` copy); the
    sentence reads with the whole name. The sentence's CutName keeps its default title, the whole
    name: nothing around it has a tooltip.
- **CutName gets an optional `title` prop**, because the nearest `title` wins on hover and the
  chip and the link carry their own:
  ```ts
  /** [0.5.0 B3] The line's tooltip: the whole name when left out (as before), this text when
   *  given, none when null (an element around it has its own tooltip). */
  title?: string | null;
  ```
  drawn as `title={title === undefined ? full : (title ?? undefined)}`. Every use in Studio and
  Models leaves it out and is unchanged.
- **The header chip** (`ModelPicker.tsx:140-142`): a ref on the button, `const [chipCut] =
  useCutNames(buttonRef, "chip", [shownName], 40)`, and the name span becomes `<CutName
  mark="chip" full={shownName} shown={chipCut} title={shownTitle} data-model-name />`. Its line
  keeps `min-w-0`, so the chip's `max-w-xs` and its `min-w-[9.75rem]` (12 characters and the
  ellipsis, as B1 relies on) stay what decide the room. `aria-label="Model for this chat"` and the
  button's `title={shownTitle}` stay. Passing `shownTitle` keeps the tooltip over the name what it
  is today, the file's name, also for a catalog model whose shown name is the catalog's.
- **Room in jsdom**: 40 characters, as the kit asked. A 44-character name is then cut in tests:
  `ModelPicker.test.tsx:94-128` is retargeted (below).
- **The probe** `p_header_layout` (`e2e/scripted_agent.py`), all four places that read the name:
  - In the JS, `const drawn = name &&
    name.querySelector('[aria-hidden="true"]:not([data-cut-sizer])')`. CutName always draws a
    hidden sizer, `<span aria-hidden data-cut-sizer>` (`CutName.tsx:68-73`), which React writes as
    `aria-hidden="true"`; the `:not([data-cut-sizer])` leaves it out, so `drawn` is null for a whole
    name and the drawn span (`CutName.tsx:59-61`) for a cut one. `picker` gains `cut: !!drawn` and
    `full: drawn ? text(name.querySelector('.sr-only')) : ''` (the `sr-only` copy exists exactly
    when `drawn` does, `:62`).
  - `text` (`:6778`): `drawn ? text(drawn) : text(name)`. Today's `text(name)` would be the drawn
    part plus CutName's `sr-only` whole name, since `innerText` includes it.
  - `whole` (`:6779`): `!!name && !drawn && !ellipsis(name.firstElementChild)`. With CutName the
    `[data-model-name]` line never overflows itself (its inner span clips), so `ellipsis(name)`
    would always be false.
  - `twelve` (`:6781`): `widthOf` on the first 12 characters of the new `text`, as now;
    `width` (`:6780`) is `Math.round((drawn || name).getBoundingClientRect().width)`: the drawn
    part is an inline span, whose `clientWidth` is 0.
  - The tooltip check (`:6952`): for a whole name, `title == text` as now; for a cut name,
    `title == full` (the whole name) and `"…" in text`. The 12-character check (`:6953-6954`) is
    unchanged and reads the new values.
  - A fifth reader, `p_model_settings`' `header_geometry` (`:4300`), measures the
    `[data-model-name]` element's width (at least 40 px from 1366 px). It was looked at and stays
    as it is: with CutName that element is still the chip's `min-w-0` flex item, and the chip keeps
    `min-w-[9.75rem]`, so its width does not shrink.
  - The probes are not run in CI (no e2e step), and `py_compile` cannot see a wrong selector, so
    B3.2-1's `CutName.test.tsx` pins the markup this JS reads (Tests).

#### B3.3 How it works: the too-long chat

- **ErrorBanner** gets `children?: ReactNode`, drawn first in its buttons row (before `action`,
  `also` and Copy details); the row shows when any of the four is there (`:55`). Nothing else in
  it changes.
- **MessageItem** gets `errorActions?: ReactNode` and draws
  ```tsx
  <ErrorBanner error={m.error} tone={MEMORY_ERRORS.has(m.error.code) ? "notice" : "error"}>
    {props.errorActions}
  </ErrorBanner>
  ```
  So the actions are inside the amber card, under its two lines, before the reply's meta row
  (Regenerate). `errorActions` is undefined for every message without a memory error, so `memo`
  still skips those; a message with one re-renders with ChatView, which is cheap.
- **ChatView** passes, for `detail && m.error && MEMORY_ERRORS.has(m.error.code)`,
  `errorActions={<MemoryErrorActions code={...} chatId={...} localPath={localPath}
  newest={m.id === lastAssistantId} />}` to that message's MessageItem, and drops its own block at
  `:815-822`. The wiring stays in ChatView, which is the only place that knows the chat, the
  model, the newest reply and (B3.4) whether the card shows. A memory error always has a
  MessageItem (`m.error` is in its condition, `:780-786`), so no action is lost.
- **MemoryErrorActions** gets `main?: boolean` (default true) and a new order, the main step first:
  1. Summarise and continue in a new chat (too long, newest only): `PRIMARY_BUTTON` when `main`,
     else `SECONDARY_BUTTON`. `disabled`, `aria-busy`, the title and "Summarising…" as today.
  2. Start a new chat (too long), Choose tools (tools do not fit), Edit pinned instructions (pins do
     not fit): `LINK_BUTTON`.
  3. Model settings, last (local model): `ModelSettingsAction` drawn as `LINK_BUTTON`, its icon
     kept.
  Its root stays `flex flex-wrap items-center gap-2` with `data-memory-actions`; inside the
  ErrorBanner row it sits beside Copy details.
- **The kit's `action` prop is not used for Summarise** (Risks 5): it has no `disabled`,
  `aria-busy` or `title`, and MessageItem does not know the carrying state.
- **The mock already has the message** the kit asks for (Risks 9); no chats.ts change.

#### B3.4 How it works: one main button

- ChatView passes `main={!gate}` to MemoryErrorActions.
- ErrorBanner's `action` gains `secondary?: boolean`: when true the action (also the delayed one)
  is drawn with `SECONDARY_BUTTON` instead of `PRIMARY_BUTTON`, same click and delay.
- ChatView passes `secondary: gate || summariseMain` for the stopped turn's Continue
  (`:939-947`), where `summariseMain` is true when the newest assistant message has a
  `context_full` or `context_overflow` error and the gate does not show. (A stopped turn and a
  too-long newest reply are not expected together; the rule keeps the count at one if they are.)
- Sends are not counted: the box's (`aria-label="Send"`) and an open edit's (`type="submit"` in
  the edit form). The rule is checked in jsdom (below) and in the preview with real layout
  (Screens).

#### Offline, no account, no telemetry

Nothing here talks to the network or stores anything. Load it and Use … instead call the same
`pickModel` the card calls today; Summarise calls the same `continueInNewChat`. No new Tauri
command, no schema step, no new dependency.

### Words

In `src/lib/words.ts`, `CHAT_WORDS.modelGate` (each new entry marked `[0.5.0 B3]`):
```ts
    /** [0.5.0 B3] The card's sentence: which model this chat uses. */
    uses: (name: string) => `This chat uses ${name}.`,
    /** [0.5.0 B3] The card's main button: loads the chat's own model. */
    loadIt: "Load it",
    /** [0.5.0 B3] The card's link: switch this chat to the model that is loaded. */
    useInstead: (name: string) => `Use ${name} instead`,
    /** [0.5.0 B3] The tooltip of Load it when no other model is loaded or loading. */
    loadHintFree: (name: string) => `Loads ${name} for this chat.`,
```
`group`, `loadHint` and `continueHint` stay. In `CHAT_WORDS`:
```ts
  /** [0.5.0 B3] The box's placeholder while the card above it shows: the card says which model
   *  and has Load it. */
  loadToContinue: "Load a model to continue.",
```
Removed when unused: `modelGate.notLoaded`, `modelGate.load`, `modelGate.continueWith`,
`notLoadedBox`. No new words for the quiet header (it reuses the state words already in
`RuntimeIndicator.tsx:590-595`) or the too-long notice (`tooLong` stays as it is).

CHANGELOG.md, 0.5.0, Changed (written by the builders, one entry for B3, grown by each task):
"**When the chat's model is not loaded, there is one place to load it.** A card above the box names
the model the chat uses, with a Load it button and, when another model is loaded, a link to use
that one instead; the header and the box no longer repeat it. Long model names keep their start and
their end. A chat that has grown too long shows a calm notice whose main button summarises it into
a new chat."

CHANGELOG.md, 0.5.0, Known limits (B3.1-4):
"**One Linux check of the model line no longer runs.** The automatic Linux run checked that the
'Not loaded · Load' line beside the model's name is shown whole at each window width. That line is
not drawn while the card shows, so the run skips that check until it measures the card's Load it
instead."

### Screens

What changes, light and dark:
- **1200x800**: the card on one row (tile, sentence, Load it, the link). Header: the model chip
  with its grey dot and, with another model ready, the Model menu's three dots; no "Not loaded ·
  Load". The too-long notice is amber with its buttons inside it.
- **1024x768** (list shown, column about 736 px inside): the card fits one row for the Lisbon chat;
  with the long-named model the sentence's name is cut in the middle to keep one row.
- **720x480** (list folded after B1.2, column about 656 px inside): the card stays one row with the
  names cut; it is 64 px high (`NOTICE_CARD`'s 16 px padding and the 32 px tile) plus 8 px under it,
  about 36 px more than today's row (Risks 14). The compact header (B1.1) stays one row: the quiet
  line is at most 24 px.

New preview screens in `e2e/preview/shoot.mjs`, each pushed for every size in `TALK_SIZES` (ids end
in the size tag), opened with B1's `openChatAt(page, title)` (or `openChat` if B1.1-7 has not
landed when B3.3 runs; the list is then shown at every size), and added to `NOT_STUDIO` by one
`startsWith("b3-")` line (whichever B3 task adds the first screen adds it):
- `b3-notloaded` (B3.1): `?loaded=none`, "Lisbon in March: 4-day plan": the card with Load it only.
- `b3-other` (B3.1): `?approval=fullAccess`, "Lisbon in March: 4-day plan" (Qwen3-8B loaded, as the
  mock is): the card with "Use Qwen3-8B-Q4_K_M.gguf instead"; the header's three dots. Full access
  puts the header's widest buttons beside the quiet line, so B3.1's own screens prove the header
  rule for the quiet line (B3.1 is the task that changes the header); `b3-cut` proves it again
  with the cut chip.
- `b3-cut` (B3.2): `?approval=fullAccess`, "Vulkan or ROCm on a 7600?" (Qwen3-8B loaded): the long
  name cut in the middle in the card and in the header chip, the other model in the link; the
  too-long notice above. Full access puts the header's widest buttons (Full access, Whole computer)
  beside the quiet line and the cut chip, so this screen proves the file's header rule for B3.
- `b3-toolong` (B3.3): `?loaded=long`, "Vulkan or ROCm on a 7600?": the chat's model is the loaded
  one, so no card; the amber notice with Summarise as the main button and the two links.

The mock flag, read in `e2e/preview/mock/ipc.ts`'s `runtime_status` case (`:1229`), not in
`data.ts`: `?loaded=none` answers `RUNTIME` with `state: "stopped"`, `modelPath`, `modelName`,
`nCtx` and `speedTps` null; `?loaded=long` answers it with `modelPath` the long-named model
(`MODEL_OPTIONS[2]`'s path) and its file name as `modelName`. B3.1 adds `none`, B3.3 adds `long`;
if both lanes run at once, the second merge keeps both values. D3.2b later adds `?unloaded=idle`
and `?unloaded=user` to the same `runtime_status` case (`docs/dev/0.5.0/added/engine.md` 4.4):
each flag only changes the answer, a screen sets at most one of `loaded` and `unloaded`, and the
D3.2b merge keeps B3's two values beside its own.

Checks on these screens, using B1.1-7's `header: { max, see }` (B3.1 and later):
- `header.max`: 50 px at 720 and 1024, 112 px at 1200 (B1's limits; B2.1 later lowers the wide one).
- A new mark `gate` (B3.1, in the same mark table): `[data-model-gate]` wholly inside the viewport,
  and the box's `textarea` visible. `see: ["gate"]` on `b3-notloaded`;
  `see: ["gate", "approval", "whole"]` on `b3-other` and `b3-cut` (at every size, 720x480
  included).
- The Cloud mark: a chat on a cloud model never shows the card or the quiet line, so B3's only
  change beside the Cloud mark is the chip's CutName. B3.2-2 re-takes B1's `b1-compact-full` and
  `b1-compact-panel-full` (Full access and a cloud model, `see` approval, whole and cloud) with
  `--strict` after the chip change, rather than adding a B3 copy of them.
- A new screen option `oneMain: true` (B3.4): after `run`, the page counts `main .btn-primary`
  that are not `[aria-label="Send"]` and not `[type="submit"]` inside a `form`; more than one is
  pushed to `problems`, so `--strict` exits 1. Set on all four `b3-*` screens. B3.4 re-takes
  `b3-cut` (Summarise now secondary) and `b3-toolong`.

`e2e/preview/README.md` lists the four screens, the `loaded` flag, the `gate` mark and `oneMain`.

### Tests

Written first, seen failing, then the code. Names are the `it(...)` titles.

B3.1:
- `src/components/ModelGate.test.tsx`:
  - `it("B3: says which model the chat uses, with one Load it button")`: nothing loaded; the
    group's text is "This chat uses b.gguf." plus the button; the only button is "Load it", has
    `btn-primary`, its `title` is `loadHintFree("b.gguf")`, and it calls `pickModel("local:/models/b.gguf")`;
    the card has `rounded-2xl` (NOTICE_CARD) and an `aria-hidden` tile.
  - `it("B3: offers Use X instead as a link when another model is loaded")`: A ready, then A
    starting: buttons "Load it" and "Use a.gguf instead"; the second has `underline` and no
    `btn-primary`; it calls `pickModel("local:/models/a.gguf")`; Load it's title is
    `loadHint("b.gguf")`. A failed: "Load it" only.
  - `it("B3: gateShows agrees with the card in every state")`: for each case of today's "is absent
    ..." test and the three showing cases, `gateShows(...)` equals whether `[data-model-gate]`
    renders.
  - Retargeted (same cases, new words; each with a `B3:` comment): "offers Load and Continue ..."
    becomes the second new test; "names catalog models ..." wants "This chat uses Model B." and
    "Use Model A instead"; "offers Continue while the other model is starting, but not when it
    failed" and "offers only Load when nothing is loaded" want "Load it"; "names hidden characters
    as codes" reads the code in the group's text; "Continue sticks" clicks "Use a.gguf instead".
- `src/components/RuntimeIndicator.test.tsx`:
  - `it("B3: quiet, the not-loaded line shows no words and no Load, keeps its title, and keeps the Model menu")`:
    another model ready, `quiet`: no button named "Load"; `[title="Not loaded"]` exists; the only
    visible text is none (the state words are in an `sr-only` span); "Model menu" has no visible
    words and its item unloads the loaded model. Nothing loaded: no button at all.
  - `it("B3: quiet with a change waiting keeps the waiting line and its Cancel")`.
  - `it("B3: compact and quiet, the header draws the quiet line in place of the status chip; a waiting change keeps the Waiting chip")`
    (after B1.1; uses B1's ResizeObserver helper `src/lib/testing/measure.ts`).
  - Every existing test (rendered without `quiet`) stays green unchanged.
- `src/components/ChatView.unloaded.test.tsx`:
  - `it("B3: the box says Load a model to continue. after Unload to free memory")`, replacing
    the assertion at `:154-156`.
  - `it("B3: the box says Load a model to continue. when nothing was loaded")`, replacing
    `:159-161` (the fallback words are no longer reached there).
  - `it("B3: while a model unloads, no card shows and the box keeps Pick it again from the list above.")`
    (`stopping`): pins the branch that stays.
  - `it("B3: the header is quiet exactly while the card shows")`: the file's RuntimeIndicator mock
    becomes `(p) => <span data-testid="runtime" data-quiet={p.quiet ? "1" : "0"} />`; the chat on
    B with A ready, starting, failed, and stopped: "1" and a card; B ready, B starting, an
    endpoint chat, a can't-open file: "0" and no card.
  - Retargeted to `loadToContinue`: `:188`, `:231-236` (`it.each`), `:244-250` (the file-name and
    hidden-character cases: the name now shows in the card, which ModelGate's own test checks),
    `:361`, `:392-399`. The failed-load tests (`:195-226`) and Talk's (`:403-433`, `talkChatFix` keeps its values) stay as they are.
- `src/components/ChatView.queue.test.tsx:188-190`: the placeholder is `loadToContinue`; the
  buttons are "Load it" and "Use a.gguf instead".
- `src/components/ChatView.send.test.tsx:485`: `loadToContinue`.
- `src/lib/words.test.ts`, the "[0.4.0 A3] no dead ends in chat" block (`:2103-2120`): the list
  becomes `uses`, `useInstead`, `loadHint`, `loadHintFree`, `continueHint` (each names the model,
  none says context, LLM or "!"), and
  `it("B3: the card's button and the box's placeholder never point above or to the top")`
  checks `loadIt` and `loadToContinue` against `/above|at the top/i`.
- E2e (Linux only, not run on the Mac or Windows): `p_header_layout`, `p_model_settings`,
  `p_fine_control`'s comment, as in B3.1-4.

B3.2:
- `ModelGate.test.tsx`: `it("B3: cuts a long file name in its middle, keeps the whole name as its title and for a screen reader")`:
  a 64-character name (the mock's long one) and the room of 40: the drawn part starts with
  "Qwen3-Co", ends with "Q5_K_M.gguf" and holds "…"; the `[data-cut="gate"]` line's `title` is the
  whole name; the `sr-only` copy is the whole name. Also the link with a long other name.
- `ModelGate.test.tsx`: `it("B3: the tooltip over the other model's name in Use X instead is the link's own")`:
  a long other name; `closest("[title]")` from its drawn part is the button, whose `title` is
  `continueHint(<whole name>)`; the `[data-cut="gate-other"]` line has no `title`.
- `src/components/studio/CutName.test.tsx` (new): `it("B3: the line's title is the whole name by
  default, the given text when given, and none when null")`. And `it("B3: the markup the Linux
  probe reads: no drawn part for a whole name, the drawn part and the whole name for a cut one")`:
  for a whole name, `querySelector('[aria-hidden="true"]:not([data-cut-sizer])')` on the line
  finds nothing and `.sr-only` is absent; for a cut name it finds the span holding the shown text
  with "…", and `.sr-only` holds the whole name.
- `src/components/ModelPicker.test.tsx`: `it("B3: the chip cuts a long name in its middle, whole in its tooltip")`.
  And "keeps room for about 12 characters ..." (`:94-128`) is retargeted: `min-w-[9.75rem]` and
  the `title` assertions stay; the text and `line-clamp-1 break-all` assertions become: the
  `[data-model-name]` line is `[data-cut="chip"]`, its drawn part starts with "Qwen3-Coder" and
  ends with ".gguf", and its `title` is the whole name.
  `it("B3: over a catalog model's name, the tooltip is still the file's name")`: a model with a
  catalog name; from the drawn name, `closest("[title]")` has the file's name as its `title` (the
  button's own `title` is not enough: it reads the same before and after, `:248-252`).
  `ModelPicker.list.test.tsx:209` (a short name) stays green unchanged.

B3.3:
- `src/components/MessageItem.test.tsx`:
  - `it("B3: a too-long chat's error shows in the notice tone")`: `context_full` gives
    `role="status"` and the warning tile, no `role="alert"`; `network` stays an alert.
  - `it("B3: a memory error draws the actions it is given inside its card")`: `errorActions` is
    rendered inside the `role="status"` element.
- `src/components/MemoryErrorActions.test.tsx`:
  - `it("B3: Summarise is the main button; Start a new chat and Model settings are links")`.
  - `it("B3: with main off, Summarise is a secondary button and still works")`.
  - Retargeted orders (with a `B3:` comment): `:32` becomes `["Summarise and continue in a new
    chat", "Start a new chat", "Model settings"]`, `:44` `["Start a new chat", "Model settings"]`,
    `:49` `["Choose tools", "Model settings"]`. The busy tests (`:67-84`) stay unchanged.
- `src/components/ErrorBanner.test.tsx` (exists; added to):
  `it("B3: children are drawn first in the buttons row")`.
- `src/components/ChatView.test.tsx`: its MessageItem mock (`:27-34`) also renders
  `p.errorActions`, so "the Model settings button under a too-long error" (`:151-181`) keeps
  passing unchanged.

B3.4:
- `src/components/ChatView.test.tsx`:
  `it("B3: the chat column never shows two main buttons at once")`. Rendered with the chat on B
  and A ready (the card shows), a `context_full` error on the newest reply, and a `stepCap` stopped
  turn (`stoppedTurns`): in `main`, the `.btn-primary` elements that are not `[aria-label="Send"]`
  number exactly one, and it is "Load it". Then the chat moved to A, with A ready (no card): one,
  "Summarise and continue in a new chat". Then no error, only the stopped turn: one, "Continue".
  (Not `[data-chat-scroller]`, as the kit wrote: the card is outside it, Risks 4.)
- `ErrorBanner.test.tsx`: `it("B3: a secondary action is drawn as a secondary button, with its delay")`.
- Preview: `oneMain` on the `b3-*` screens.

### Steps

Each step is one agent run. The plan's tasks are B3.1 (steps B3.1-1 to -5), B3.2 (B3.2-1, -2),
B3.3 (B3.3-1, -2) and B3.4 (B3.4-1, -2).

| # | Step | Tier | Effort | Done when |
|---|---|---|---|---|
| B3.1-1 | `gateShows`; the card (NOTICE_CARD, tile, Load it, the link); `LINK_BUTTON`; the new words; the ModelGate and words tests (new and retargeted) | T2 | S | The ModelGate and words tests pass; `gateShows` is the only show test in ModelGate |
| B3.1-2 | RuntimeIndicator `quiet` (wide, and compact with B1.1's chip); its three tests | T2 | S | The three tests pass; every existing RuntimeIndicator test green unchanged |
| B3.1-3 | ChatView: `gate`, `quiet={gate}` in both headers, the placeholder's `gate` branch; the ChatView.unloaded, queue and send tests; remove the four old words after grep | T2 | S | The new and retargeted tests pass; `grep -rn "notLoadedBox\|continueWith" src` finds nothing; the whole vitest suite green |
| B3.1-4 | Linux probes: `p_header_layout`'s elsewhere check, `p_model_settings`'s placeholder and Load it, `p_fine_control`'s comment; the CHANGELOG Known limits entry on `p_fine_control` | T2 | S | `python3 -m py_compile e2e/scripted_agent.py` passes; the PR says the probes were not run (Linux only); `python3 -I scripts/docs_test.py` passes |
| B3.1-5 | Preview: `?loaded=none`, the `gate` mark, `b3-notloaded` and `b3-other`, the `b3-` NOT_STUDIO line, README; CHANGELOG entry (card and placeholder sentences) | T2 | S | 12 shots (2 x 3 sizes x 2 themes) with `--strict`, exit 0, looked at: one card, no "Not loaded · Load", the placeholder, header within its limit, Full access and Whole computer visible beside the quiet line on `b3-other` at 720x480 |
| B3.2-1 | CutName's `title` prop; CutName in the card (two marks, the link's with `title={null}`) and the header chip (`title={shownTitle}`); the CutName, ModelGate and ModelPicker tests (new and retargeted) | T2 | S | The tests pass, the two tooltip tests and the probe-markup test included; the chip keeps `min-w-[9.75rem]`, its `aria-label` and its `title`; every existing Studio and Models CutName test green unchanged |
| B3.2-2 | `p_header_layout`'s four name reads (`:6778-6781`) and its tooltip check (`:6952`) take the drawn part (the selector that leaves out `data-cut-sizer`, width by `getBoundingClientRect`) and the whole name; `b3-cut` screen (`?approval=fullAccess`, `see` gate, approval, whole); re-take `b1-compact-full` and `b1-compact-panel-full`; CHANGELOG sentence on names | T2 | S | `py_compile` passes; 6 `b3-cut` shots with `--strict`, exit 0, the name cut in the middle in card and chip at 720 and 1024, Full access and Whole computer visible at 720x480; the B1 `-full` shots re-taken with `--strict`, exit 0 |
| B3.3-1 | ErrorBanner `children`; MessageItem `tone` and `errorActions`; MemoryErrorActions `main`, order and links; ChatView passes `errorActions`; the MessageItem, MemoryErrorActions, ErrorBanner tests and ChatView.test's mock | T2 | S | The new and retargeted tests pass; ChatView.test's memory-error tests green unchanged but for the mock |
| B3.3-2 | Preview: `?loaded=long`, `b3-toolong` (and the `b3-` NOT_STUDIO line if B3.1-5 has not landed), README; CHANGELOG sentence on the notice | T2 | S | 6 shots with `--strict`, exit 0: amber notice, Summarise main, two links, Regenerate unchanged |
| B3.4-1 | `main={!gate}`; ErrorBanner `action.secondary`; Continue's `secondary`; the ChatView and ErrorBanner tests | T1 | S | The two tests pass; the whole vitest suite green |
| B3.4-2 | Preview: the `oneMain` option, set on every `b3-*` screen; re-take `b3-cut` and `b3-toolong`. A T2 step inside plan task B3.4, which is T1 (`docs/dev/0.5.0/plan.md:300`), and beyond the kit's vitest-only check for B3.4: run by the T2 builder (a sub-task's tier wins), see Risks 17 | T2 | S | `--strict` exit 0 with `oneMain` on; a deliberate second main button (tried locally, not committed) makes it exit 1 with the screen named |

Tiers: T1 x1, T2 x10, T3 x0, T4 x0. B3.1 needs B1.1 (the compact header and its preview helpers);
B3.2 needs B3.1; B3.3 needs nothing but this design; B3.4 needs B3.1 and B3.3.

### Owner decisions

None. B3 touches no OD and bends no app rule.

### Risks and open questions

Places where the planning notes and today's code differ, with the fix used above:

1. **MemoryErrorActions is drawn by ChatView, not MessageItem** (`ChatView.tsx:815-822`;
   `MessageItem.tsx:450-454` draws only the banner). Fix: ChatView builds the actions and hands
   them to MessageItem as `errorActions`, which puts them inside the notice. The plan's question
   "where is B3.3's main button wired" is answered: in ChatView.
2. **Model settings is one of MemoryErrorActions' own buttons** (`ModelSettingsAction`,
   `MemoryErrorActions.tsx:13-20`, drawn at `:48`), not a button beside them. It becomes a link
   inside the same component, last in the row.
3. **`:491` and `:494` also point up** (now `:492` and `:495`). `:492` stays: no card shows for a
   failed load of the chat's own model, and the header still holds Try again or Choose another
   model. `:495` stays for the two states where no card shows (unloading, no runtime yet); its
   third case (nothing ever loaded) moves to the card's placeholder.
4. **The card is not in `[data-chat-scroller]`** (`ChatView.tsx:980` against `:747-753`), so the
   kit's test scope would never count Load it. The test and the preview check count inside `main`
   and leave out the Sends.
5. **ErrorBanner's `action` cannot carry Summarise**: no `disabled`, `aria-busy` or `title`
   (`ErrorBanner.tsx:21`, `:57-66`), all three of which Summarise needs and its tests pin
   (`MemoryErrorActions.test.tsx:67-84`), and MessageItem does not know the carrying state or the
   card. Fix: a `children` slot in ErrorBanner, filled by MemoryErrorActions.
6. **The header chip's accessible name is "Model for this chat"** (`ModelPicker.tsx:136`), which 24
   places in tests and probes use. CutName's `sr-only` copy inside it is therefore not read as the
   name; the whole name reaches a screen reader as the button's description (its `title`). The
   kit's "what a screen reader reads" holds as a description for the chip and as the name in the
   card. Changing the chip's name is not worth 24 edits; VoiceOver and NVDA reading it is an owner
   hand check. For a catalog model the description is the file's name, so a long catalog name is
   read whole by neither (rare: catalog names are short). The plan's B3.2 line asks for the whole
   name "as the accessible name"; B3.2's reviewer reads it as above: the name in the card and the
   link, the description on the chip.
   **Nested tooltips.** CutName puts `title={full}` on its own line (`CutName.tsx:47`), and the
   nearest `title` wins on hover. Inside the chip (`title={shownTitle}`, `ModelPicker.tsx:137`)
   that would change the tooltip over a catalog model's name from the file's name to the catalog
   name; inside Use X instead (`title={continueHint}`) it would hide the link's hint over the name.
   A test that reads the button's own `title` (`ModelPicker.test.tsx:248-252`) stays green either
   way. Fix: CutName's optional `title` prop (B3.2), `shownTitle` in the chip and `null` in the
   link, and two tests that read `closest("[title]")` from the drawn name.
7. **More probes than `p_header_layout` read the not-loaded line**: `p_model_settings`
   (`e2e/scripted_agent.py:4530-4543`) and `p_fine_control` (`:6372-6385`, `:6456-6463`). B3.1-4
   covers all three.
8. **"Only the grey dot"**: the model chip's dot is already grey in exactly these states
   (`ModelPicker.tsx:88-105`), and the code removed a second dot beside the chip on purpose
   (`RuntimeIndicator.tsx:412-413`). Fix: no second dot; the chip's dot is the status dot, and the
   state words stay for a screen reader (`sr-only`) and in the `title`.
9. **The mock already has a too-long message** (`TOO_LONG`, `chats.ts:187-192`, `:258`, chat 5), so B3.3 does
   not edit `chats.ts` (the backup-undo plan's note that B8.1 waits for B3.3's `chats.ts` edit is
   moot). Chat 5 is on the long-named model, not loaded by default, so it shows the card too: the
   screen with Summarise as the main button needs `?loaded=long`, and the same chat without it
   makes the `b3-cut` screen.
10. **Line numbers moved**: `CHAT_WORDS.modelGate` is `words.ts:2003-2011` (the kit says
    `:1988-1996`), `notLoadedBox` `:2013` (kit `:1998`), the placeholders `ChatView.tsx:481` and
    `:485` (kit `:480`, `:484`), the not-loaded branch `RuntimeIndicator.tsx:583-663` (kit
    `:585-650`).
11. **More tests pin the old words than the one the kit names** (`ChatView.unloaded.test.tsx:155`):
    see Tests. Each is retargeted to the new words with the same case, none is dropped; the
    file-name and hidden-character checks of the placeholder move to the card, where the name now
    is.
12. **ModelPicker's name test pins the end cut** (`ModelPicker.test.tsx:125-127`: `line-clamp-1`,
    `break-all`, the whole text for a 44-character name). With a room of 40 the name is cut in
    jsdom, so the test is retargeted to the middle cut; its width and tooltip checks stay.
13. **Load's tooltip is wrong when nothing is loaded** (`ModelGate.tsx:50` with `words.ts:2007-2008`
    says the loaded model is unloaded). Fixed in passing with `loadHintFree`, since the card is
    rewritten anyway.
14. **The card is taller than today's row**: `NOTICE_CARD` has a fixed `p-4` (`styles.ts:29`), so the
    card is about 64 px against about 36 px, which matters at 720x480. Accepted: the card is the
    one thing to do in that state and nothing can be sent until it is done. If the 720 shots show
    fewer than about two lines of the last message above the card, B3.1-5 says so in its PR rather
    than shrinking the card (a narrower card style would be a new constant the kit did not ask for).
15. **B6.2 will widen the card's switching rule** (`docs/dev/0.5.0/added/chat-ui.md:292-299`: the
    card stays after Load it while `switching`). It should call `gateShows(modelRef, runtime,
    cantOpen, switching && !pressed)` inside ModelGate only; ChatView's `gate` (the header's
    quiet, the placeholder) keeps plain `switching`, so the header shows the load while the card
    shows its progress.
16. **D3.2b draws an idle unload differently** (`docs/dev/0.5.0/added/engine.md:584-593`): after an
    idle unload the header names the minutes and keeps its Load, and the box stays usable (Send
    loads first); after a manual unload the box stays disabled. B3.1 makes every `stopped` state
    quiet, with the card and `loadToContinue`, which is wrong for an idle unload. Fix: the rule in
    B3.1 ("The rule for an unload"): B3 is for a manual unload and a never-loaded chat; D3.2b,
    which depends on B3.1, B3.3 and B3.4 and so lands after them, adds the idle case as one
    condition in `gateShows` on the runtime's `unload_reason`, and draws the not-quiet line
    itself. B3 does not build the idle case: the field does not exist yet. D3.2b's `?unloaded=idle|user` share the `runtime_status`
    mock case with B3's `?loaded=none|long` (Screens).
17. **B3.4-2 is a T2 step in a T1 plan task** (`docs/dev/0.5.0/plan.md:300`: B3.4 is T1,
    small-task). The plan's B3.4 asks only for the jsdom count; the preview's `oneMain` check is
    added because the card sits outside the scroller and only real layout proves what shows. The
    sub-task's tier wins: B3.4-1 runs on small-task, B3.4-2 on the builder. If the release runs
    plan task B3.4 as one run, that run is the T2 builder's.

Open questions: none for the owner. Hand checks only the owner can do: the real window on Windows
and on the Mac (Unload from the Model menu, press Load it, the card goes; another model loaded,
Use … instead switches without loading), a long file name in the chip and the card at 720x480,
VoiceOver and NVDA on the card, the quiet header and the chip (Risks 6), and the Linux probes.

---

## B2. A calmer header: fewer controls that all look the same

Sub-tasks in 0.5.0: B2.1 the wide layout through More, B2.2 "Tools" without "(0)", B2.3 Load as a
bordered button, B2.4 the usage line at 12 px. B2 builds after B1.1 (HeaderMoreMenu, the header
store, `HEADER`, `useWide`, the preview's header check) and, for B2.1 and B2.3, after B3.1 (the
quiet not-loaded line). Line numbers were read on `claude/0.5.0` on 2026-12-10, before B1.1 and
B3.1 landed; B1.1 leaves the wide JSX as it is, so the wide lines below still point at the right
code, a few lines lower. The preview's files (`e2e/preview/shoot.mjs`, `e2e/preview/mock/ipc.ts`)
change often on the release branch: find their lines by the names given, not by number.

### Problem

In a wide window (the header at 56rem or more: 1200x800 with the chat list shown, and wider) the
chat header shows Thinking, "Tools (0)", the folder chip, the approval chip, a System prompt icon
and a Panel icon in one row, all the same height and the same grey, so nothing says which matter.
"Tools (0)" reads like an error when no tool is on. "Load", in the not-loaded line, looks like a
word, not a button. The usage line under the model's name is 11 px, the smallest text in the
header.

### Today

- The wide header is one wrapping flex box (`src/components/ChatView.tsx:635`). The model's group
  (`data-header-model`, `:651-713`) holds the model line (`data-model-line`, `:655-662`:
  ModelPicker, CloudMark, RuntimeIndicator at `:659-661`), then `data-model-below` (`:665`) with the
  UsageLine (`:666-668`) and `data-model-status` (`:669-711`).
- **Thinking sits in the model's group, not with the chat's buttons.** `data-model-status` shows
  when `used !== null || live?.tokensPerSecond != null || thinkingSwitch` (`:669`) and holds the
  meter (`:674`), the speed (`:675-682`) and the Thinking button (`:683-709`). Thinking's class is
  `${THINKING_BUTTON} @max-2xl:h-6` (`:702`; `THINKING_BUTTON` at `:131`), lower on the usage
  line's row under @2xl. `thinkingSwitch` and `offWord` are computed at `:522` and `:524`.
- The chat's buttons, `data-header-controls` (`:714-752`, the div at `:719`, only with a chat open):
  ToolsPanel keyed by chat id (`:722-728`), FolderChip (`:729`), ApprovalModeMenu (`:730`), System
  prompt (`:731-740`, `PROMPT_BUTTON` at `:133`, words from @5xl) and Panel (`:741-750`,
  `aria-pressed={workbench.open}`, `HEADER_PANEL_BUTTON` at `:136`, title "Artifacts, task, sources
  and context beside the chat"). The System prompt dialog is `open={promptOpen}` (`:1002`), set at
  `:733` (state at `:276`).
- Tools: the trigger reads `` `Tools (${enabled.length})` `` (`src/components/ToolsPanel.tsx:362`),
  `enabled` counted at `:220`, so a chat whose list is not read yet, or with nothing on, says
  "Tools (0)". An unsupported model reads "Tools (unavailable)", or "No tools" under `@max-md`
  (`:350-359`). The trigger's `title` is "Tools for this chat" (`:347`).
- Load: in RuntimeIndicator's not-loaded branch the line is a `span` with `title={stateWords}`
  (`src/components/RuntimeIndicator.tsx:602`, words at `:591-595`), the Model menu when another
  model is ready (`:603-627`), "·", Open Voice for a voice file (`:633-641`), then one button that
  is Load, or Choose another model for a file this version cannot open
  (`:642-648`, `className="underline hover:text-fg"`). With a change waiting, a wrapper puts the
  waiting line under it (`:657-660`, `@min-[22.25rem]:pt-1` so the 24 px line's centre is on the
  chip's).
- **The not-loaded line has no `data-header-state`.** Only the waiting-for-Studio (`:296`),
  loading (`:320`), ready (`:380`) and failed (`:529`) boxes carry one. The probe finds the
  not-loaded line by its title: `h.querySelector('[title="Not loaded"]')`
  (`e2e/scripted_agent.py:6754`) and `want = '[title="Not loaded"]'` (`:7059`).
- The usage line: the waiting placeholder `h-[15px]` (`src/components/UsageLine.tsx:145`), the
  button `h-[15px] ... text-[11px] leading-[15px]` (`:157`), icons `size={11}` (`:174`). Its form
  follows the header's width: wide from @5xl, medium from @3xl, small from @xl, icons below
  (`:159-170`). The owner asked for it always visible in 0.0.6 (`docs/dev/0.0.6/item6-spec.md:203-206`).
  `src/components/UsageLine.test.tsx:113` asserts `text-[11px]`.
- **The usage line never widens the model's group, so a line longer than its room is cut.** From
  @2xl its box is `w-0 min-w-full` (`ChatView.tsx:666`): the group asks only for the name, the
  state and the meter at their shortest (`w-min`, `:652`), the chat's buttons take the rest of
  the row, and the line's text is truncated (`truncate`, `UsageLine.tsx:157`) in what is left. The
  form is chosen by the header's width alone, never by the room actually left beside the buttons.
- The preview's reading is short: `usage_now` in the mock (`e2e/preview/mock/ipc.ts:1314-1321`)
  gives "Graphics card 4% · 5.2/8 GB · Processor 7% · Memory 13.2/32 GB" in the medium form, 62
  characters. A busy computer reads "Graphics card 100% · 15.9/16 GB · Processor 100% · Memory
  31.9/32 GB", 68 characters. Measured in the Mac's Chromium at 12 px with the app's font stack and
  tabular figures: the mock's medium line 375.5 px, the busy medium 420.9 px, the busy wide form
  ("15.9 of 16 GB") 449.9 px, the busy small form ("Graphics card 100% · Processor 100% · Memory
  100%") 313.9 px.
- The folder chip shows a folder's name up to 14rem from @3xl (`src/components/FolderChip.tsx:268`,
  `max-w-[5rem] truncate @3xl:max-w-[14rem]`), then " + 1 more" for a second folder (`:271-279`);
  "No folder · Choose" and "Whole computer" are shorter. The chip is in the row only in a wide
  header and, in B1.1's compact header, only in Full access, where it says "Whole computer".
- The probe `p_header_layout` (`e2e/scripted_agent.py:6833`, Linux only) allows 112 px for a header
  with the Panel closed and no note or failed load (`:6949`), checks the usage line is not cut
  (`u["cut"]`, `:6956`, measured at `:6791`), wants "System prompt" in words from a 1024 px content
  width (`:6972-6974`, read at `:6797`), and opens the Panel by `button[aria-label="Panel"]` in its
  `panel()` helper (`:6889-6895`). Four other probes use the same Panel button:
  - `settings_over_header` (`:520`): `panel_button` (`:529`) is
    `main header button[aria-label="Panel"]`; the probe waits 10 s for it (`:570`) and fails
    without it; its `panel(on)` (`:542-546`) reads `aria-pressed` and clicks.
  - `p_pinned` (`:2549`): `open_context_tab()` waits 10 s for `button[aria-label="Panel"]`
    (`:2559`) and opens the Panel with `s.click_button("Panel")` (`:2561`); the probe closes it with
    `s.click_button("Panel")` at its end (`:2639`).
  - `p_task_state` (`:2748`): the same in `open_task_tab()` (`:2766`, `:2768`) and at its end
    (`:2875`).
  - `p_context_inspector` (`:3138`): opens the Panel with `s.click_button("Panel")` (`:3177`) and
    closes it the same way at its end (`:3283`).
  `click_button` (`e2e/webdriver.py:152-166`) waits 20 s for a visible `button`, `menuitem`,
  `menuitemradio`, `radio` or `option` whose text contains the label or whose `aria-label` equals
  it (`:162`); it does not look at `menuitemcheckbox`, the role of More's "Panel beside the chat".
- The preview harness uses the same button: the `b21-artifacts-<size>` screens (B21.2, at 1200,
  1024 and 720) open the Panel with `page.getByRole("button", { name: "Panel", exact: true })`
  (`e2e/preview/shoot.mjs:1019`), right after `openChat` (`:1017`). Playwright waits for it, so a
  header without that button fails the screen and `--strict`.
- Already right: Thinking shows only for a model that can think (`ChatView.tsx:522`, the button
  only when `thinkingSwitch`, `:683`), and the System prompt and Panel icons have names and
  tooltips (`:734-736`, `:743-746`). The Panel has its own close button
  (`src/components/Workbench.tsx:95`, "Close the panel").
- The preview mock answers `list_chat_tools` and `list_approved_folders` with nothing
  (`e2e/preview/mock/ipc.ts:1293-1297`), and its runtime can think (`e2e/preview/mock/data.ts:1145`):
  a mock chat on the loaded model shows Thinking, "Tools (0)" and "No folder · Choose", the state of
  the source photo `chat/empty-1200-dark`.

### Design

#### What the person sees

At 56rem of header and wider (B1.1's compact header is below that and is not changed by B2.1):

```
1200x800, list shown, Ask first, local model ready, no tool on, no folder:
[● Qwen3-8B-Q4_K… ▾]  About 12,000 words  ▬▬ 12%     [No folder · Choose] [Thinking on] [🛡 Ask first] [Tools] [… ]
Graphics card 4% · Processor 7% · Memory 41%

1200x800, Full access, three tools on:
[● Qwen3-8B-Q4_... ▾]  About 12,000 words  ▬▬ 12%     [▣ Whole computer] [Thinking on] [⚠ Full access] [Tools (3)] [… ]
Graphics card 4% · Processor 7% · Memory 41%
```

At 1200 the model's chip is squeezed and the ready line takes its short tier in both sketches, as
the review's emulation showed: about 14 characters in Ask first with no folder, its 12 in Full
access with tools on. The probe already allows 12 characters (`e2e/scripted_agent.py:6953-6954`),
so this is the design, not a fault, in `b2-wide-1200` as in the Full access shots. The whole name
stays in the chip's tooltip; wider windows show more of it and the long ready line.

- **On the left**: the model chip, the Cloud mark, the model's state (RuntimeIndicator), then the
  meter and the speed; the usage line under them. As today, minus Thinking.
- **On the right**, in this order: the folder chip, Thinking (only for a model that can think),
  the approval chip, Tools, More ("…", `aria-label` "More for this chat"). Thinking keeps its box
  and its words ("Thinking on", "Thinking off", "Thinking low"), now full height (32 px) at every
  width.
- **More in the wide header** holds System prompt… and Panel beside the chat (a checkbox item,
  ticked while the Panel is open), then any items other tasks add (C2.2's Export chat…, C14.5's
  Repeat…). No Tools, folder or Thinking items (they are in the row) and no usage line (it is in
  the header).
- **Tools** says "Tools" when no tool is on and "Tools (3)" when three are; the unsupported labels
  stay ("Tools (unavailable)", "No tools" under `@max-md`). In both layouts (B2.2 changes the chip;
  B1.1's More item already uses the same words).
- **Load** in the not-loaded line is a button with a border and a surface, the header's 32 px
  control height, and the same word, "Load". Choose another model (the same button, for a file
  this version cannot open) gets the same look. Open Voice stays an underlined link beside it.
- **The usage line** is 12 px (`text-xs`, 16 px line), always visible, never cut. In a wide header
  with a chat open (the row with the chat's buttons) it picks a shorter form than today for each
  width, because at 12 px the medium form no longer fits beside the buttons at 1200:
  - under 72rem (windows under about 1,430 px with the list shown, 1200 and 1366 included): the
    small form, "Graphics card 4% · Processor 7% · Memory 41%";
  - from 72rem to 80rem: the medium form, "… 5.2/8 GB … 13.2/32 GB";
  - from 80rem (about 1,560 px with the list shown): the wide form, "5.2 of 8 GB".
  The whole line stays in its tooltip and its menu, as today. The welcome screen (no chat, no
  buttons) keeps today's forms.
- **The folder's name** in the wide row is shown up to 8rem (was 14rem), whole in the chip's name,
  tooltip and menu, so a long name cannot take the usage line's room.
- Rule 8 is kept: Allow all and Full access in words and colour, Whole computer, and the Cloud
  mark all stay in the row. Nothing safety-related moves into More.

Height with the Panel closed, one row: 8 px padding, the 32 px model row (the buttons on it), the
16 px usage line, 8 px padding and the 1 px border: 65 px. When the buttons do not fit beside the
model's own shortest parts they wrap under it, as today: two rows, about 101 px, never more than
today's 112 px limit. Width: Thinking (about 105 px) leaves the model's group and joins the
buttons, and System prompt and Panel (two 28 px icons) become one More (28 px), so the buttons'
group grows by about 75 px and the model's group shrinks by about as much.

The wide row starts at 56rem of header (896 px): a 1152 px window with the list shown, or any
window from about 900 px with the list folded (1024x768 after folding the list is wide). Measured by
the review (today's header, its parts moved to the designed places in the preview, Mac system font,
which is about 5% wider than Segoe UI):
- **One row (65 px)**: Ask first with "Tools" from about 904 px of header; Full access or Allow all
  with "Tools (3)", and Ask first with "Tools (14)", from 936 px. So at 1200x800 (944 px) the row is
  one line in all of these: by about 40 px for Ask first with "Tools", by only about 8 px for the
  others. Windows' narrower font adds a little.
- **Two rows (about 101 px), by design**, the buttons under the model at the left edge:
  - the narrowest wide headers, 896 to 935 px (windows 1152 to 1191 with the list shown), in Full
    access or Allow all with tools on, or Ask first with a two-digit Tools count;
  - a folder name near the 8rem cap, or more than one folder (" + 1 more"), with a two-digit Tools
    count, under about 1,010 px of header (estimated from the rows above plus the chip's width:
    1200 may wrap, 1366 and 1440 do not);
  - a chat on a cloud model in Full access at 1200 (estimated: the Cloud mark widens the model's
    own part by about 70 px);
  - a model that cannot use tools, whose chip says "Tools (unavailable)" (about 62 px wider than
    "Tools (3)"): two rows at 1200 in Ask first and in Full access, one row from a 1280 px window
    (measured);
  - the states with a line under the first: a note, a failed load, the waiting line and Studio's
    wait (as today's probe allows for notes and failed loads).

The e2e limit for a wide header becomes 80 px (one row) at 1366 and 1440 (headers of about 1,110
and 1,184 px: the measured rows above have about 170 px to spare, and the probe's folder is the
short "work", `e2e/scripted_agent.py:7869`); the tall states stay exempt, as today. At 1200 it
stays 112 px (two rows at most), because the margin there is a few pixels and the Linux probe's
font is not the Mac's or Windows'.

#### How it works

- **B2.1, HeaderMoreMenu (`src/components/HeaderMoreMenu.tsx`, made by B1.1)** gets one prop:
  ```ts
  export type HeaderMoreItem = "tools" | "folder" | "thinking" | "systemPrompt" | "panel" | "usage";
  /** The B1 items drawn, in this fixed order; default all six (the compact header). [0.5.0 B2] */
  items?: readonly HeaderMoreItem[];
  ```
  The menu draws only the listed items, always in B1's order, and the usage line's separator and
  label only when `"usage"` is listed. `children` (other tasks' items) are drawn in both layouts,
  after Panel beside the chat. The compact header passes no `items` (all six, B1.1 unchanged). The
  wide header passes `items={["systemPrompt", "panel"]}` and the same other props as the compact
  call (`chatId`, `toolsUnsupported`, `fullAccess`, `thinking`, `onSystemPrompt`, `panelOpen`,
  `onPanel`). If the owner answers OD-10 question 2 with "Tools into More", the wide list becomes
  `["tools", "systemPrompt", "panel"]` and the wide row drops its ToolsPanel trigger for B1.1's
  compact anchor; that is not built (see Owner decisions).
  - The sixth value, `"usage"`, is not in the planning notes' five: the wide header draws its own
    usage line, so More must be able to leave it out, and an item in the list is the plain way.
  - B1's design said B2 would add its entries through `children`; B2 adds none. `children` stays
    for C2.2 and C14.5.
- **B2.1, the wide branch of ChatView** (`ChatView.tsx:635-753` today; B1.1 keeps it as the
  `wide` branch):
  - `data-model-status`'s condition loses `thinkingSwitch` (`used !== null ||
    live?.tokensPerSecond != null`), and the Thinking button leaves it.
  - `data-header-controls` becomes, in order: `<FolderChip>`, Thinking (when `thinkingSwitch`),
    `<ApprovalModeMenu>`, `<ToolsPanel key={detail.chat.id} ...>` (same props, moved after the
    approval chip), `<HeaderMoreMenu items={["systemPrompt", "panel"]} ... />`. The System prompt
    and Panel buttons go, and so do `PROMPT_BUTTON` and `HEADER_PANEL_BUTTON` (no other user:
    `grep -n` in `src` before removing).
  - Thinking's button keeps its `aria-pressed`, name, title and words, its class becomes
    `THINKING_BUTTON` alone (no `@max-2xl:h-6`: it is never on the usage line's row now), and its
    click calls B1.1's `setThinking(detail.chat.id, !detail.chat.thinking)`
    (`src/components/chatThinking.ts`), the same function More's Thinking item calls.
  - The header's long comment (`:603-634`) and the controls' comment (`:715-718`) are rewritten
    for the new layout: the meter and the speed stay with the model; Thinking, Tools and More sit
    with the chat's buttons; System prompt and Panel are in More.
  - `ToolsPanel` keeps its trigger in the wide header and the store-driven `open` from B1.1, so
    FolderChip's "Open in Tools panel", MemoryErrorActions' Choose tools and a dropped program
    still open it (through `openToolsPanel()`), anchored to the visible Tools chip.
- **B2.2, the Tools label**: `ToolsPanel.tsx:362` becomes `HEADER.tools(enabled.length)` (B1.1's
  words: "Tools" for 0, "Tools (n)" otherwise). The unsupported branch (`:350-359`) is unchanged
  (the kit keeps "Tools (unavailable)"; the two rows it costs at 1200 are listed in the height
  paragraph and Risk 15).
- **B2.3, Load** (after B3.1, which owns the quiet form):
  - The one button at `RuntimeIndicator.tsx:642-648` (Load, or Choose another model) takes
    `className={LOAD_BUTTON}` with
    ```ts
    /** [0.5.0 B2] The not-loaded line's one step, Load (or Choose another model): a real button
     *  in the header's control height, with a border and the surface, as Thinking's box. */
    const LOAD_BUTTON = `${HEADER_CONTROL} border border-border bg-surface px-2.5`;
    ```
    Its click handler and words do not change. Open Voice (`:633-641`) stays an underlined link.
  - The line's `span` keeps `title={stateWords}` (the probe's `[title="Not loaded"]`) and its
    classes; with the 32 px button in it the line is 32 px high instead of 24. The waiting
    wrapper's `@min-[22.25rem]:pt-1` (`:658`), which centres a 24 px line on the chip, is kept only
    for B3.1's quiet line (24 px: the Model menu's dots or nothing visible); a line with the
    button needs no offset. No `data-header-state` is added: the line never had one.
  - B3.1 agreement (B3's block records it too; this design amends B3's sentence there, which gives
    the border to "Choose another model and Open Voice": the border goes to the one Load / Choose
    another model button and Open Voice stays a link, Risk 9): B3.1 owns the quiet form. B2.3's
    bordered Load applies only to the not-quiet line: Load while a switch to this chat's model waits
    for a reply to end, Choose another model for a file this version cannot open, D3.2b's idle
    unload later, and every RuntimeIndicator render without `quiet`. In the quiet form B2.3 draws
    nothing and changes nothing (no Load, the Model menu's `MORE_BUTTON` as B3.1 leaves it). In
    B1.1's compact header the same not-quiet line is drawn inside the status chip's popover, so the
    popover's Load is the bordered one too.
- **B2.4, the usage line**: `UsageLine.tsx:145` becomes `h-4`; `:157` becomes `h-4 ... text-xs
  leading-4` (the other classes stay); the icons (`:174`) become `size={12}` to match the words.
  B1.1's `UsageText` in the compact More is a menu label and keeps the menu's size.
  - UsageLine gets one prop:
    ```ts
    /** [0.5.0 B2] In a wide header beside the chat's buttons: shorter forms for each width
     *  (small under 72rem, medium to 80rem, wide from 80rem), so 12 px text is never cut. */
    crowded?: boolean;
    ```
    With `crowded` the form spans' classes are: wide `hidden @7xl:inline`, medium
    `hidden @6xl:inline @7xl:hidden`, small `hidden @xl:inline @6xl:hidden`; the icons span is
    unchanged (`@xl:hidden`). Without it, today's classes (`:159-170`). The wide branch of ChatView
    passes `crowded` exactly when it draws `data-header-controls` (a chat is open); the welcome
    screen does not.
  - FolderChip's name (`FolderChip.tsx:268`): `@3xl:max-w-[14rem]` becomes `@3xl:max-w-[8rem]`. The
    name is drawn only in a wide header (B1.1's compact row has the chip only in Full access, where
    it says "Whole computer"), so this changes only the wide row. The chip's `aria-label`, `title`
    and menu keep the whole name.
  - Why these widths (Mac font, 12 px, busy reading; room measured by the review at 944 px and
    taken to grow one pixel per pixel of header, since the buttons' group has a fixed width):
    | Form | Busy line | Worst case it must fit | Room there |
    |---|---|---|---|
    | small, under 72rem | 314 px | the narrowest one-row header, 936 px, Full access, Tools (3) | about 378 px (measured); when the buttons wrap, the whole header width |
    | medium, 72rem to 80rem | 421 px | 1152 px, Ask first, an 8rem folder name " + 1 more", "Tools (unavailable)" | about 460 px (estimated) |
    | wide, from 80rem | 450 px | 1280 px, the same | about 590 px (estimated) |
    The medium form at 944 px (today's choice there) has 384 to 413 px of room (measured) and a
    busy 421 px line, so it would be cut by up to about 37 px; the wide form from 64rem (today's)
    would be cut from 1024 to about 1,150 px with a long folder name at today's 14rem.

#### Offline, no account, no telemetry

Nothing here talks to the network or stores anything. No new Tauri command, no schema step, no new
dependency, no new setting. The usage line reads the same local `usage_now` as today.

### Words

No new words in `src/lib/words.ts`. B2 uses B1.1's `HEADER` block: `HEADER.tools(n)` for the
Tools chip, `HEADER.more`, `HEADER.systemPrompt` and `HEADER.panel` in the wide More. Thinking's
words and titles and "Load" are unchanged. Removed from the screen: the Panel button's tooltip
("Artifacts, task, sources and context beside the chat"); More's item reads "Panel beside the
chat".

CHANGELOG.md, 0.5.0 (written by the steps below, not by this design):
- Changed: "**A calmer chat header in a wide window.** The model and what it is doing sit on the
  left; the folder, Thinking, the approval mode, Tools and a More menu sit on the right, and
  System prompt and the Panel are in More. Tools shows a number only when a tool is on, Load looks
  like a button, and the computer's usage line is larger (beside the chat's buttons it shows a
  shorter form in narrower windows; the whole line is in its tooltip). Allow all, Full access,
  Whole computer and the Cloud mark stay in sight."
- Known limits: "The header check on Linux (`p_header_layout`) and the other probes that open the
  Panel were updated but not run: they run on Linux only." (one line, merged with B1.1's if it is
  there).

### Screens

What changes, light and dark:
- **1200x800** (header about 944 px with the list shown: wide): the new row; Tools without a
  count; Thinking with the chat's buttons; More in place of System prompt and Panel; the usage
  line at 12 px in its small form. One row (65 px) in Ask first with no folder, the mock's state;
  in Full access with tools on, one row on the Mac and Windows by a few pixels, and two rows
  (about 101 px) is allowed there by the design (Design, the height paragraph).
- **1024x768** (header about 768 px with the list shown) and **720x480**: B1.1's compact header.
  B2 changes only what it shares with it: "Tools" in More (already B1.1's words), the bordered Load
  inside the status chip's popover, and the welcome screen's usage line at 12 px (today's forms).
- With the Panel open at any of the three sizes the header is compact (B1.1): unchanged by B2.
- Wider windows get the same wide row. The preview shoots four extra widths for the worst cases
  (below); 1366 and 1440 are also the Linux probe's.

Three mock flags, added by B2.1-4 to `e2e/preview/mock/ipc.ts` (beside `?approval=`, read the same
way with `URLSearchParams`), for the worst cases the default mock does not show:
- `?usage=busy`: `usage_now` reads graphics 100 % with `15.9 * 2 ** 30` of 16 GiB, the processor
  100 %, memory `31.9 * 2 ** 30` of 32 GiB: "Graphics card 100% · 15.9/16 GB · Processor 100% ·
  Memory 31.9/32 GB" in the medium form (68 characters, the longest a 16 GB card and 32 GB of
  memory give).
- `?tools=<n>`: `list_chat_tools` returns n built-in tools that are on (`enabledInChat`,
  `available`, not `companion`, no `schemaError`), so the chip says "Tools (n)". `list_tool_titles`,
  which shares the `case` today, keeps returning nothing.
- `?folders=long`: `list_approved_folders` returns two folders, the first named
  "harnessUI-design-notes-for-the-header" (37 characters), so the chip shows the name at its 8rem
  cap and " + 1 more".

New preview screens in `e2e/preview/shoot.mjs`, opened with B1.1's
`openChatAt(page, "Refactor the download queue")`:
- `b2-wide`, for every size in `TALK_SIZES` (ids end in the size tag): the chat in Ask first (the
  mock gives no tools and no folder: "Tools", "No folder · Choose", Thinking). Its 1200 dark shot is
  the re-take of the source photo `chat/empty-1200-dark`.
- `b2-wide-more`, for every size in `TALK_SIZES`: `?approval=fullAccess`, the same chat with More
  open (`[data-header-more]` clicked): at 1200 the two wide items; at 1024 and 720 B1.1's full
  compact list.
- `b2-wide-busy`, at four sizes of its own (`viewport` per screen, as the 1440x1640 screen already
  does; tags `1152`, `1200`, `1440`, `1600`, heights 800, 800, 900, 900):
  `?approval=fullAccess&tools=3&usage=busy`, the widest common row with the longest reading.
  Expected: at 1152 (896 px of header) two rows, the buttons under the model; at 1200 one row
  (two allowed: the margin is about 8 px), the small form; at 1440 (1,184 px) one row, the medium
  form; at 1600 (1,344 px) one row, the wide form.
- `b2-wide-folder`, at the same four sizes: `?folders=long&tools=14&usage=busy`, Ask first. Expected:
  two rows at 1152 and 1200, one row at 1440 and 1600, the folder's name cut at 8rem with " + 1
  more", the usage line whole at every size.

All four go into `NOT_STUDIO` by one `startsWith("b2-wide")` line. `NOT_STUDIO` and `--only` match a
screen's `id` (`shoot.mjs:46`, `:137`), and Studio already has a screen whose id is `b2` (name
"b2-after-switching-model"), which must keep the body-share rule: `startsWith("b2-wide")` cannot
take it, and the narrower prefix says what it is for. `--only 'b2-wide*'` takes the 28 shots;
`--only b2` still means the Studio screen.

Header checks (B1.1-7's `header: { max, see }`):
- `b2-wide`: `max` 72 px at 1200, 50 px at 1024 and 720; `see` at 1200 `["more", "usageWhole"]`, at
  1024 and 720 `["more"]` (a compact header with a chat has no usage line).
- `b2-wide-more`: `max` 112 px at 1200 (Full access: one row expected, two allowed), 50 px at 1024
  and 720; `see` at 1200 `["approval", "whole", "more", "usageWhole"]`, at 1024 and 720 the same
  without `usageWhole`.
- `b2-wide-busy`: `max` 112 px at 1152 and 1200, 80 px at 1440 and 1600; `see`
  `["approval", "whole", "more", "usageWhole"]` at every size.
- `b2-wide-folder`: `max` 112 px at 1152 and 1200, 80 px at 1440 and 1600; `see`
  `["more", "usageWhole"]` at every size.
- Two small additions to the check, made by B2.1-4: `see` may be an object keyed by the size tag,
  as `max` is (a plain list still means every size); and a mark `usageWhole`: the header's
  `button[aria-label="Computer usage"]` is there, shown, and not cut (`scrollWidth <= clientWidth
  + 0.5` and its shown form's right edge inside the button), the probe's own test of `u["cut"]`
  (`e2e/scripted_agent.py:6791`). It is the only check of the 12 px line's "never cut" that runs on
  the Mac and Windows, and it is only as strong as the reading it measures: the mock's default 62
  characters fit where a real 68 do not, so the busy and folder screens carry `?usage=busy`.
- The 1200 limits of the earlier chat screens in Ask first with no folder drop from 112 to 80 px:
  B1's `b1-compact`, `-more`, `-new` and `-welcome`, and B3's `b3-notloaded` and `b3-toolong`. The
  Full access ones keep 112 at 1200 (one row expected, two allowed, as `b2-wide-more`):
  `b1-compact-full` (also a cloud model, whose Cloud mark widens the model's part), `b3-other` and
  `b3-cut`. `b1-compact-status` (a failed load, two or three lines) keeps 112, as the probe exempts
  failed loads. `b1-compact-full-1200` (wide at 1200, `see` approval, whole and cloud) is the wide
  header's Cloud-mark proof.

The existing `b21-artifacts-<size>` screens open the Panel through a helper, `openPanel(page)`,
in place of the Panel button (`shoot.mjs:1019`). B1.1 adds it (B1's block carries a pointer to
here): if the header has a button named "Panel" it clicks that (the wide header at 1200 before
B2.1); else it clicks `header[data-chat-header] [data-header-more]` and then
`page.getByRole("menuitemcheckbox", { name: "Panel beside the chat" })`; either way it waits for
`aside[aria-label="Workbench"]` (`src/components/Workbench.tsx:67`). B2.1-4 drops the button
branch, since after B2.1 no header has that button: the compact and the wide More both hold the
checkbox item. The screens' shots do not change.

`e2e/preview/README.md` lists the four screens, the three mock flags, the keyed `see` and the
`usageWhole` mark.

### Tests

Written first, seen failing, then the code.

- `src/components/ChatView.header.test.tsx` (B1.1's file; header stubbed at 1000 px, wide):
  - `it("B2: a wide header has the folder, Thinking, the approval chip, Tools and More on the right, and no System prompt or Panel button")`:
    `[data-header-controls]`'s children in order are the folder chip, the Thinking button, the
    approval chip, the Tools trigger (title "Tools for this chat") and `[data-header-more]`; no
    button named "System prompt" or "Panel" anywhere in the header; `[data-model-status]` holds the
    meter and no Thinking.
  - `it("B2: More in a wide header opens System prompt and toggles the Panel")`: More's items are
    exactly "System prompt…" and "Panel beside the chat" (a `menuitemcheckbox`); no Tools, folder or
    Thinking item and no usage label; "System prompt…" opens the dialog; the Panel item sets
    `workbench.open` and shows ticked when More opens again.
  - `it("B2: a wide header keeps Allow all, Full access, Whole computer and the Cloud mark in the row")`:
    Allow all and Full access by name with their words, the folder chip's "Whole computer" in Full
    access, and `[data-cloud-mark]` for a chat on a cloud endpoint, none of them inside a menu.
  - `it("B2: a wide header's usage line is crowded only while the chat's buttons are there")`: with a
    chat open, `[data-usage="medium"]` has `hidden @6xl:inline @7xl:hidden`; on the welcome screen
    (no chat) it keeps `hidden @3xl:inline @5xl:hidden`.
- `src/components/FolderChip.test.tsx`: `it("B2: shows a folder's name up to 8rem in the row and the whole name in its label")`:
  the name's `bdi` has `max-w-[5rem] truncate @3xl:max-w-[8rem]`; the trigger's `aria-label` and
  `title` hold the whole name.
- `src/components/ToolsPanel.test.tsx`:
  - `it("B2: says Tools with no count when no tool is on")`: trigger text " Tools", no "(0)".
  - `it("B2: says Tools (3) when three tools are on")`.
  - "Tools (unavailable)" and "No tools" keep their existing test (`:875`), unchanged.
- `src/components/RuntimeIndicator.test.tsx`, rendered without `quiet`, another model ready:
  - `it("B2: Load in the not-loaded line is a bordered button")`: the button named "Load" has every
    class of `HEADER_CONTROL` and `border`, `border-border`, `bg-surface`, `px-2.5`, no
    `underline`; its line is inside `[title="Not loaded"]`; clicking it still calls
    `pickModel("local:<chat's path>")`.
  - `it("B2: Choose another model for a file this version can't open is the same bordered button, and Open Voice stays a link")`.
- `src/components/UsageLine.test.tsx`: `it("B2: the usage line is 12 px or larger")`: the button has
  `text-xs`, `leading-4` and `h-4`, and no `text-[11px]`, `leading-[15px]` or `h-[15px]`; the
  waiting placeholder (no reading yet) has `h-4`.
  - `it("B2: a crowded usage line shows the small form under 72rem, the medium to 80rem and the wide from 80rem")`:
    with `crowded`, the four spans' classes exactly as in Design; without it, exactly today's.
- Existing tests that encode the old wide layout or the old words change with the code (each
  keeps its other assertions; none is deleted or skipped):
  - `ChatView.test.tsx:243` "keeps the model and its lines in one group ...": Thinking is in
    `controls`, not `model` (`:265`); More is in `controls` in place of System prompt and Panel
    (`:267-268`); the System prompt `@5xl` span check (`:269-272`) goes with the button.
  - `ChatView.test.tsx:281` "draws Thinking, System prompt and Panel in the header's one ghost
    look ...": becomes "draws Thinking and More in the header's one ghost look, only Thinking
    boxed, pressed in the accent"; More is checked for `HEADER_CONTROL`, `w-7` and no border, ground
    or `aria-pressed`; the controls' last button is More (`:317`); the Panel's pressed state moves
    to the B2 More test above.
  - `ChatView.test.tsx:359` "places the model's parts by the header's width only ...": `status`
    holds the meter and the speed and no Thinking (`:414`); Thinking is in `[data-header-controls]`.
  - `ChatView.test.tsx:891` "leaves room for the chat's buttons ...": assertions unchanged; its
    comment (`:886-890`) has its list of buttons updated.
  - B1.1's `it("B1: at 56rem and wider the header is as before")` becomes "B1: at 56rem and wider
    the header is the wide one: the Tools trigger and More, no status chip".
  - `ToolsPanel.test.tsx:464`, `:899`, `:1043`, `:1081`: "Tools (0)" becomes "Tools" (the exact text
    is still asserted: `" Tools"` where the test used `toBe`).
  - `UsageLine.test.tsx:113`: `text-[11px]` becomes `text-xs`.
- E2e (Linux only, not run on the Mac or Windows): `p_header_layout`, `settings_over_header`,
  `p_pinned`, `p_task_state` and `p_context_inspector`, as in step B2.1-3.
- Preview: the 28 `b2-wide*` shots and the re-taken 1200 shots, light and dark, `--strict`.

### Steps

Each step is one agent run. The plan's tasks are B2.1 (B2.1-1 to -4), B2.2, B2.3 and B2.4 (one
step each), and the CHANGELOG step closes the item.

| # | Step | Tier | Effort | Done when |
|---|---|---|---|---|
| B2.1-1 | Tests first: the three B2 tests in `ChatView.header.test.tsx`; the retargeted `ChatView.test.tsx` cases (`:243`, `:281`, `:359`, comment at `:886-890`) and B1.1's "as before" case | T2 | S | The new and retargeted tests fail for the expected reason (System prompt and Panel buttons still there, Thinking in the model group) |
| B2.1-2 | `items` on HeaderMoreMenu (with `"usage"`); the wide branch: Thinking moved after the folder chip on `THINKING_BUTTON` and `setThinking`, ToolsPanel after the approval chip, More last, System prompt and Panel buttons and their two constants gone; comments rewritten. OD-10 question 2 in the task report | T2 | M | The tests of B2.1-1 pass; every other ChatView, ChatView.cloud and ChatView.unloaded test green unchanged; the whole vitest suite green; the compact header's tests unchanged and green |
| B2.1-3 | Probes. (1) One helper `panel_via_more(s, on)`: if the Panel's state (`aside[aria-label="Workbench"]` present) differs from `on`, click `main header [data-header-more]` (in the wide and in the compact header), then the `[role=menuitemcheckbox]` whose text is "Panel beside the chat" (by its own selector: `click_button` does not look at that role, `e2e/webdriver.py:162`), and wait 10 s for the aside to appear or go. (2) Use it at every place listed under Today: `settings_over_header`'s `panel()` (`:542-546`) and its wait (`:570`, which then waits for `[data-header-more]`), `panel_button` (`:529`) removed; `p_pinned` (`:2559`, `:2561`, `:2639`), `p_task_state` (`:2766`, `:2768`, `:2875`), `p_context_inspector` (`:3177`, `:3283`), each wait for the Panel button becoming a wait for More, each opener `panel_via_more(s, True)`, each closer `panel_via_more(s, False)` (or the Workbench's "Close the panel", `src/components/Workbench.tsx:95`); `p_header_layout`'s `panel()` (`:6889-6895`). (3) `p_header_layout`: the wide limit is 80 px at 1366 and 1440 and stays 112 px at 1200 (note and failed states exempt, as today, `:6946`; B1.1-6's 50 px compact limit unchanged); the System prompt words check becomes "no System prompt button, a More button" at every width plus one More-items check at 1200 (contains "System prompt…" then "Panel beside the chat", no Tools, folder or Thinking item); `notools-messages` also runs without the Panel at 1200, 1366 and 1440 (`:7195-7196`, the widths `(720, 900, 1024, 1200, 1366, 1440)`), so the longest Tools label is measured in a wide header: two rows allowed at 1200, one row (80 px) at 1366 and 1440. (4) The two RuntimeIndicator comments that name the limit (`:186-196`, `:381-390`) say 80 at 1366 and wider, 112 at 1200 | T2 | S | `python3 -m py_compile e2e/scripted_agent.py` passes; `grep -nF -e 'click_button("Panel")' -e 'aria-label=\"Panel\"' e2e/scripted_agent.py` prints nothing (today it prints 11 lines: the places listed under Today); the task report says the probes were not run (Linux only) |
| B2.1-4 | Preview: the mock flags `?usage=busy`, `?tools=<n>`, `?folders=long`; `see` keyed by size, the `usageWhole` mark; `b2-wide`, `b2-wide-more`, `b2-wide-busy` and `b2-wide-folder`; the `startsWith("b2-wide")` NOT_STUDIO line; the 1200 limits of the Ask first B1 and B3 screens to 80 (not the Full access ones, not `b1-compact-status`); `openPanel(page)` keeps only its More branch (Screens; if B1.1 did not add the helper, B2.1-4 adds it More-only and uses it in `b21-artifacts-*` in place of `shoot.mjs:1019`); README | T2 | S | `grep -n 'name: "Panel"' e2e/preview/shoot.mjs` prints nothing; the three `b21-artifacts-*` screens pass with `--strict` and look as before; 28 new shots and the re-taken 1200 shots with `--strict`, exit 0, looked at: at 1200 `b2-wide` one row (at most 72 px) as designed; at every size of `b2-wide-busy` and `b2-wide-folder` the usage line whole in the form Screens expects; Full access and Whole computer visible in `b2-wide-more` at every size; the report gives each b2 shot's header height. A deliberately wrong `usageWhole` (tried locally, not committed) makes `--strict` exit 1. Run after B2.2 and B2.4 have landed, or re-taken once they have (the busy and folder screens prove their classes) |
| B2.2-1 | `HEADER.tools(enabled.length)` at `ToolsPanel.tsx:362`; the two B2 tests; the four "Tools (0)" assertions | T1 | S | The ToolsPanel tests pass; `grep -rn "Tools (0)" src e2e` finds nothing; the unsupported test unchanged and green |
| B2.3-1 | `LOAD_BUTTON` on the not-quiet Load / Choose another model button; the waiting wrapper's offset only for the quiet line; the two B2 tests | T1 | S | The two tests pass; every existing RuntimeIndicator test green unchanged, B3.1's quiet tests included |
| B2.4-1 | `h-4`, `text-xs leading-4`, icons `size={12}` in UsageLine; the `crowded` prop and its classes, passed by the wide branch with a chat; FolderChip's name cap `@3xl:max-w-[8rem]`; the three B2 tests (UsageLine twice, FolderChip) and the ChatView.header crowded test; `:113` retargeted. The largest T1 step (a prop with three container-query forms, two components, two test files), kept at the plan's T1 because every class and test is written out here; two failures move it to T2 by the escalation rule | T1 | S | The UsageLine, FolderChip and ChatView.header tests pass; `grep -n "11px\|15px" src/components/UsageLine.tsx` finds only the menu's privacy line (`:113`, not the usage line); the welcome screen's forms unchanged (the crowded test's second half) |
| B2-5 | CHANGELOG (the Changed entry and the Known limits line above), `e2e/preview/README.md` if B2.1-4 did not list the screens | T1 | S | `python3 -I scripts/docs_test.py` green |

Tiers: T1 x4, T2 x4, T3 x0, T4 x0. B2.1 and B2.3 need B1.1 and B3.1 merged; B2.2 and B2.4 need B1.1
(B2.2 the `HEADER` words; B2.4 B1.1's compact welcome row, which shows the same line, and the wide
branch that passes `crowded`). B2.1-4 runs after B2.2-1 and B2.4-1 (its screens show "Tools" and
check the usage line's forms: before B2.4 a busy reading is cut at 1200 and `--strict` fails).
E1.2's px-font check (`docs/dev/0.5.0/plan.md:352`) lands after B2.4.

### Owner decisions

**OD-10** (the usage line; Tools in More). Options: (a) keep the usage line always visible, only
larger (at least 12 px), and keep Tools a visible chip; (b) fold the usage line's numbers behind a
click, and/or move Tools into More. Safe default built: **(a)**. The usage line stays in the
header at 12 px, never cut; Tools stays a chip, because it counts what the model may do, which is
close to a safety control; the wide More holds System prompt… and Panel beside the chat only. To
keep 12 px whole beside the chat's buttons, the line shows its small form (no graphics memory or GB
figures) in windows under about 1,430 px with the list shown; the figures stay in its tooltip and
menu. B2.1-2's task report asks question 2 (Tools into More) and B2.4-1's task report asks question
1 (fold the usage line, or prefer the GB figures in sight at 1200 over the 12 px size), both for the
release PR's text. If the owner later picks (b) for Tools, the change is the `items` list and the
ToolsPanel's compact anchor in the wide row (Design), with one test changed. B2 bends no app rule.

### Risks and open questions

Places where the planning notes and today's code differ, with the fix used above:

1. **The not-loaded line has no `data-header-state` to keep.** The notes say Load keeps it and the
   e2e reads it. Only four other boxes carry one (`RuntimeIndicator.tsx:296`, `:320`, `:380`,
   `:529`); the probe finds this line by `[title="Not loaded"]` (`e2e/scripted_agent.py:6754`,
   `:7059`). Fix: B2.3 keeps the line's `title` (which B3.1 also keeps in the quiet form) and adds
   no attribute.
2. **Thinking is in the model's group** (`ChatView.tsx:669-711`, the button at `:683-709`), not
   among the chat's buttons. Moving it right means changing `data-model-status`'s condition, its
   class (`@max-2xl:h-6` goes) and three existing ChatView tests (Tests).
3. **Line numbers moved.** The wide controls are `ChatView.tsx:714-752` (notes: `:709-742`); Load is
   `RuntimeIndicator.tsx:642-648`; the probe's 112 is at `:6949` and `u["cut"]` at `:6956` (notes:
   `:6946`, and `:6948` in the task's list). The usage line's `:145` and `:157` and ToolsPanel's
   `:362` are where the notes say.
4. **Removing the wide Panel button breaks four more probes than `p_header_layout`.**
   `settings_over_header` waits 10 s for the Panel button and fails (`e2e/scripted_agent.py:570`;
   its `panel()`, `:542-546`, would also skip silently without it). `p_pinned` and `p_task_state`
   wait 10 s for it before opening (`:2559`, `:2766`), open with `click_button("Panel")` (`:2561`,
   `:2768`) and close the same way at their ends (`:2639`, `:2875`); `p_context_inspector` opens
   and closes with it (`:3177`, `:3283`). Once the wide header has no Panel button, and the header
   with the Panel open is compact with only More (B1.1), every one of these waits and fails: the
   whole `p_context_inspector` and the last line of the two others. `click_button` cannot be
   pointed at More's item instead, since it does not look at `menuitemcheckbox`
   (`e2e/webdriver.py:162`). Fix: one `panel_via_more` helper at every one of these places (the
   grep in B2.1-3's Done when prints the eleven lines that name the button today), and that grep
   as the step's Done when. It also covers `settings_over_header`'s 720x800 case, compact after
   B1.1, which B1's steps do not list. The probes run on Linux only, so the builder cannot run
   them; the grep is the check, the Linux CI the proof.
   The preview harness is the fifth user: the `b21-artifacts-<size>` screens click the Panel
   button (`e2e/preview/shoot.mjs:1019`) at 1200, 1024 and 720. After B1.1 the headers at 1024
   and 720 are compact with no Panel button, and after B2.1 the one at 1200 has none either, so
   the click times out and `--strict` fails, B1.1-8's and B2.1-4's runs included. Fix: B1.1 adds
   `openPanel(page)` with both branches and uses it there (pointer in B1's block); B2.1-4 drops
   the button branch, with `grep -n 'name: "Panel"' e2e/preview/shoot.mjs` printing nothing in its
   Done when (Screens, Steps). The vitest users of the button are under Tests (item 5).
5. **Existing tests encode the old wide layout and "Tools (0)".** Four ChatView cases, B1.1's
   "as before" case, four ToolsPanel assertions and one UsageLine assertion change with the code,
   each listed under Tests. They assert the new layout and words exactly; nothing is loosened.
6. **At 12 px today's forms would cut the usage line beside the buttons.** The review measured
   it (today's header with its parts moved to the designed places in the preview, Mac font): at
   944 px of header the room for the line's text is 386 px in Full access with "Tools (3)", 391 in
   Allow all, 413 in Ask first with "Tools", 384 in Ask first with "Tools (14)"; 402 px at 960 in
   Full access. Today's choice there, the medium form, is 375.5 px with the mock's reading (fits)
   and 420.9 px with a busy one (cut by about 35 px in Full access, 8 in Ask first). The earlier
   estimates in this design (a group of about 450 px) were too high and left out the button's
   20 px padding, and the fallback it named (`@[60rem]`) still cut at 960. Fix, built rather than
   held in reserve: the `crowded` forms (small under 72rem, medium to 80rem, wide from 80rem) and
   the folder name's 8rem cap (Design, B2.4, with the widths table); the busy and folder preview
   screens prove them at 1152, 1200, 1440 and 1600 with a 68-character reading. Note that 64rem,
   the step the header already uses for System prompt's words, is `@5xl`, where the wide form
   starts: a medium form "from 64rem" would never show. The table's 72rem and 80rem rows are
   estimated from the 944 px measurements; the preview's 1440 and 1600 shots are the proof. It
   never cuts and never folds (OD-10 (a)). Windows' font is narrower, so its margins are larger.
7. **The bordered Load is 32 px in a 24 px line.** The not-quiet not-loaded line grows by 8 px. With
   a waiting line under it that is about 81 px: inside the 112 px kept at 1200, over the 80 px at
   1366 and 1440; the probe has no waiting state (its states: remote, ready, loading, elsewhere,
   note, notools, failed), so nothing measures it. After B3.1 this line shows only while a switch
   waits or for a file this version cannot open, both rare. Fix: none in code; listed as a hand
   check, and the probe keeps the waiting state out of its 80 px check by not testing it, as today.
8. **More's `items` has six values, not five, and B2 adds no `children`.** The wide header draws
   its own usage line, so More must leave it out; and B1's block expected B2 to use `children`,
   which now stays for C2.2's Export chat… and C14.5's Repeat… (both shown in both layouts).
9. **B3's agreement sentence names "Choose another model and Open Voice".** Both are on the not-quiet
   line. This design amends B3's sentence (B3's block carries a pointer to here): B2.3 gives the
   bordered look to the one button that is Load or Choose another model (one element, `:642-648`)
   and keeps Open Voice a link, so a line never has two bordered buttons.
10. **C18.1b later turns Thinking into a menu button "Thinking: <level>"** in this same place
    (`docs/dev/0.5.0/added/automation.md:1527-1531`, depends on B2.1). Its longer words must keep
    `b2-wide-1200` in one row (72 px) and the busy and folder screens' limits; C18.1b re-takes the
    `b2-wide*` shots.
11. **A preview screen whose id is `b2` exists** (`shoot.mjs:137`, Studio, name
    "b2-after-switching-model"). `NOT_STUDIO` and `--only` match ids. Hence `startsWith("b2-wide")`.
12. **`chat/empty-1200-dark` is the source photo, not a preview id.** The mock's chat already has no
    tools and no folder (`mock/ipc.ts:1293-1297`), so `b2-wide-1200` dark is its re-take.
13. **The wide row starts at 896 px of header, not at 1200.** B1.1's wide header is 56rem and up: a
    1152 px window with the list shown, or about 900 px and up with the list folded (1024x768 after
    folding). At 1024x768 with the list shown the header is about 768 px, so compact. From 896 to
    935 px the buttons wrap under the model in Full access or Allow all with tools on, and in Ask
    first with a two-digit Tools count (measured: about 101 px), by design and as today;
    `b2-wide-busy-1152` and `b2-wide-folder-1152/1200` show it, with a 112 px limit, so a builder
    who sees two rows there is looking at the design. The 65 px one-row case is proven at 1200 by
    `b2-wide`, and at 1366 and 1440 by the Linux probe's new 80 px limit. One more flip, from
    today's code: the status line's context meter also widens at 72rem (`ChatView.tsx:178-184`,
    `data-meter="full"`, "1,432 / 32,768 tokens (4%)" in place of "4%"). In the worst state (Ask
    first, "Tools (unavailable)", a long folder name with " + 1 more", a busy reading) the review's
    emulation gave one row at a 1,431 px window, two rows from 1,432 to 1,438 and one row again
    from 1,439 (1,440: 77 px to spare). So a window just under 1,440 px can be two rows in that
    state; that is not a fault, and the usage line stays whole either way.
14. **The Panel now takes two clicks to open in a wide window** (More, then Panel beside the chat);
    it still closes in one with its own button (`Workbench.tsx:95`). Accepted for a calmer row.
    Focus on close goes back to what had it when the Panel opened (`Workbench.tsx:42-56`); opened
    from More's item, which is gone by then, it lands on the message box. Accepted.
15. **The kit's "at most 72 px at 1200" and "the wide limit drops from 112 to 80" cannot hold in
    every state.** Measured (the height paragraph): at 1200 the buttons wrap under the model, as
    they do today, for "Tools (unavailable)", for a long folder name or two folders with a
    two-digit Tools count, and, by a margin of a few pixels, may for Full access with tools on;
    the Linux probe's font differs from the Mac's and Windows'. Fix used: one row (at most 72 px)
    at 1200 is required and proven for the common state (`b2-wide`: Ask first, no folder, "Tools")
    and for the earlier Ask first screens (80 px); the probe's 80 px applies at 1366 and 1440,
    where the margin is about 170 px; 1200 keeps the probe's 112 px (two rows at most). The kit's
    words for Tools ("Tools (unavailable)") are kept rather than showing "No tools" in narrower
    wide headers, which would have kept that state on one row at 1200; if the owner prefers one
    row there, the change is two class names on the unsupported spans (`ToolsPanel.tsx:354-359`,
    `hidden @6xl:inline` and `@6xl:hidden`) and one test.

Open questions: none beyond OD-10. Hand checks only the owner can do: at 1200x800 on Windows and on
the Mac, and at 1152x800 and 1024x768 with the list folded (the narrowest wide headers), a chat
with no tools ("Tools"), one tool on ("Tools (1)"), the model unloaded by another chat's load ("Load" as a button, and with a change waiting, the header's height), the usage line
easy to read and whole, keyboard through More (System prompt…, Panel beside the chat), VoiceOver or
NVDA names of More and its checkbox item, widths 1366 and 1440, and the Linux probes.

---

## B4. Message box: three look-alike round buttons; Talk has no word

Sub-tasks in 0.5.0: B4.1 the labelled chips, B4.2 the first-use tip, B4.3 the hint on one line.
B4.1 and B4.3 need only this design; B4.2 builds after B4.1. B4.4 (the model chip and Thinking in
the box) is not in this block: it has its own design (`docs/dev/0.5.0/added/chat-ui.md`, section
8) and waits for the owner's yes; Risks 15 says what this block leaves ready for it. Line numbers
were read on `claude/0.5.0` at 7f2880a (E1.1 folded in) on 2026-12-11 and read again at 3f6b2b1
(B18.1, E10.1 and A7.2 folded in), where `src/lib/words.ts`, `CHANGELOG.md`, `src/App.tsx` and
`src/components/ChatView.tsx` moved the lines this block cites; B1.1, B1.2, B4.1 to B4.3 and B12 had
not landed. E1.1 changed the hint under the box, its tests and the preview runner; Today, Design 6,
Screens and Risks 18 say how. The preview's files (`e2e/preview/shoot.mjs`,
`e2e/preview/mock/ipc.ts`) change often: find their lines by the names given, not by number.

### Problem

The message box has three round buttons in a row, all 32 px and all the same grey: a paperclip, a
microphone and a waveform. Only a tooltip says what the last two do, and a tooltip needs a pointer
resting on the button: a keyboard, a touch screen and a person using the app for the first time
never see it. The microphone writes what you say into the box; the waveform starts a spoken
conversation with the model, and the word Talk is nowhere on the screen. Under the box, the
sentence about Enter and the approval mode is 12 px and wraps to two lines in a small window, so
the box grows by a line where there is least room.

### Today

- **The box.** `src/components/Composer.tsx:502` is `<div className="relative mx-auto w-full
  max-w-4xl">`. It holds the mention picker (first child), the card (`:515`, `composer flex
  flex-col gap-2 rounded-2xl p-2.5`) and the hint (`:794-810`). It is not a container: the chat
  header is one (`ChatView.tsx:682`, `glass @container z-10`) and so is Voice's composer
  (`voice/Composer.tsx:224`, `composer @container`), both unnamed, so a container named `box` is
  new. The chat's Composer is mounted once, at `ChatView.tsx:1055`.
- **The three buttons** share one row (`Composer.tsx:716`): Attach (`:717-725`, `aria-label="Attach
  files"`, title `DICTATE.file.attachTitle`, a `Paperclip` of size 16), the hidden file input
  (`:726-736`), `MicButton` (`:737`) and `TalkButton` (`:738`); Stop or Send follow on the right.
  Each is `COMPOSER_CHIP` (`src/components/studio/styles.ts:67-70`: `h-8 ... rounded-full
  bg-bg-muted/70 px-2.5 text-sm`) plus `w-8 justify-center px-0 text-fg-muted hover:text-fg`: a
  32 px circle with an icon and no word.
- **The `px-0` does nothing, and the circles' icons are 12 px.** In the compiled sheet (this repo's
  Tailwind, 4.3.5, with `src/styles.css`) `.px-0` comes before `.px-2.5`, so the chip's own `px-2.5`
  wins. Measured on the three real buttons in the preview, at 1200x800, 1024x768 and 720x480: 10 px
  of padding on each side, so the circle has a 12 px content box, and each icon (an `svg` flex item
  of that box, 16 px high) is squeezed to 12 px wide: the glyph is drawn about 12 px across, not
  16. It is the same on all three at every size, and Voice's microphone, the same component with
  the same classes, is drawn so too. Design 2 keeps it so: under 44rem the circles are today's
  circles, and nothing asks for a different icon size.
- **MicButton** (`src/components/MicButton.tsx`, also Voice's mic, `voice/Composer.tsx:264`) names
  itself by phase. `label` (`:85`) is "Stop and turn into text" while recording, "Turning your
  speech into text" while working and "Speak instead of typing" otherwise (`DICTATE.button`,
  `words.ts:3953-3957`). `aria-label={label}` (`:97`); the title is `label` alone while recording
  or working and `label (Hold Ctrl Shift Space to speak)` otherwise (`:100`); `aria-pressed` and
  `aria-busy` follow the phase. The icon is a 16 px Mic, a 13 px Square while recording and a
  16 px spinner while working (`:108-114`); the colour is `text-danger` while recording.
- **TalkButton** (`src/components/talk/TalkButton.tsx:15-33`) is the same chip inside a tooltip
  (`<Tip content={TALK.button}>`), named "Talk with the model" (`words.ts:4216`). It is off while
  a reply is written, while dictating and when the box says so. While Talk is on the box is hidden
  (`Composer.tsx:518`) and the talk panel takes its place, so neither button is drawn then.
- **One test holds the two together**: `Composer.talk.test.tsx:57-65` asserts that Talk is the
  mic's next sibling and that their class lists are identical.
- **The hint** (`Composer.tsx:794-810`, a comment and a `<p>`). Its classes are `mt-1.5 px-3
  text-center text-balance text-meta` and, since E1.1, ` [@media(max-height:28rem)]:hidden` while
  a reason blocks sending (`props.disabledReason`, `:798-802`): in a page under 28rem (448 px)
  high it is `display: none`, because at 150% in the smallest window (a 480x320 page) it was cut
  at the window's edge. While Talk is on it shows `hint` (`:277`, `talkHint(phase, pausedBy)`,
  `talk/TalkPanel.tsx:57-64`);
  otherwise "Enter to send · Shift+Enter for a new line · " and `ApprovalHint`
  (`AllowAllButton.tsx:55-72`). `ApprovalHint` renders `<span className="text-danger">` in Full
  access and a bare fragment in the other two modes, with `APPROVAL_HINTS` (`:45-49`): "the model
  asks before it changes anything", "Allow all is on: the model asks only before deleting and a few
  other things", "Full access is on: the model does everything without asking". It wraps on
  purpose: the comment above it (0.3.0 P1) says so, and `Composer.test.tsx:842-857` asserts the
  opposite of B4.3: none of `truncate`, `overflow-hidden`, `whitespace-nowrap`, `text-ellipsis`,
  `line-clamp-1`, and both `text-balance` and `text-center`. E1.1's two cases
  (`Composer.test.tsx:859-884`) find the `<p>` by its sentence,
  `screen.getByText(/Enter to send · Shift\+Enter for a new line/)`, which finds it only while
  that text is a direct child of the `<p>`: B4.3's markup puts it in a span (Design 6, Risks 18).
- **Measured in the preview** (Mac Chromium; the app's font stack, "Segoe UI Variable Text", "Segoe
  UI", system-ui, ..., resolves to the system font here; Windows' Segoe UI is narrower, by an
  estimated 5% that was not measured, so Windows has a little more room). The box is 896 px wide at
  1200x800, 736 at 1024x768 and 432 at 720x480 with the chat list shown; with the list folded, 896,
  896 and 688. With the Panel open it is about 360 at 1200 (computed from `src/lib/layout.ts`; the
  list stays), 521 at 1024 and 357 at 720 (the Panel is 46% of the window, from 20rem to 44rem; the
  list folds when it does not fit). The hint is 12 px (`text-meta`, 16 px line) with 24 px of
  padding. Its Enter part is 228 px wide, the three approval parts 239, 415 and 336 px, so the whole
  line is 478, 653 and 574 px (Ask first, Allow all, Full access). Today, at 432 px, all three modes
  are two lines; at 688 px all three are one.
- **The chips with words** would be about 84 px (Attach), 88 px (Dictate) and 68 px (Talk) wide:
  10 px of padding each side, the 16 px icon, a 6 px gap and the word at 14 px (42, 46 and 26 px),
  252 px with the two gaps. They fit at every size the app has. The word at rest is `fg-muted` on
  the chip: about 5.6:1 in light and 6:1 in dark (4.5:1 is the limit for 14 px text).
- **No word "Dictate" exists on screen** and none of `COMPOSER_TIP`, "Got it" or an `attachWord`
  in `words.ts`. The only browser storage used is `theme` (`src/lib/theme.ts`, in a try/catch)
  and `settings/OtherApps.tsx`. Nothing shows a first-use tip anywhere in the chat.
- **Who names the buttons today** (what B4.1 has to change). Found by searching the whole tree
  (not `node_modules`, `target`, `.git`, `.cache`) for each of the three names and for the
  constants `DICTATE.button.*` and `TALK.button`:

| Where | Says | After B4 |
|---|---|---|
| `Composer.test.tsx:949` | `name: "Speak instead of typing"` | `"Dictate: speak instead of typing"` |
| `Composer.talk.test.tsx:59` | `DICTATE.button.speak` as the name | `DICTATE.button.name` |
| `MicButton.test.tsx:116, 122, 124, 135, 141, 151, 192` (seven name queries) | `DICTATE.button.speak` and `.stop` as names | the new names; the two title expectations (`:136`, `:142`, the text after the query in the title tests) keep `DICTATE.button.speak`, which stays the tooltip |
| `voice/Composer.test.tsx:113-115` | "Speak instead of typing", "Stop and turn into text" | the new names |
| `TalkButton.test.tsx:36`, `e2e/preview/shoot.mjs:706`, `:716` (the `t-button-*` screens) | `TALK.button`, "Talk with the model" | unchanged |
| `docs/dev/0.4.1/owner-tryout.md:33` (M1) and `:42` (M10, its second mention: "Then install this build over it, and press "Speak instead of typing" once"), `docs/dev/0.5.0/f4-signing-checklist.md:80` | "Speak instead of typing" as the name of this build's button | reworded by B4.1-3 (three mentions) |
| `docs/dev/0.4.1/owner-tryout.md:42` (M10, its first mention: "install the previous release, 0.4.0, press the microphone button ("Speak instead of typing") once") | the name of the 0.4.0 build's button | unchanged: that build still calls it so |
| `scripts/docs_test.py:1589`, `:1592`, `:1777-1778` | the pins `button: "Talk with the model",`, `*Talk with the model*` in the README, and `speak: "Speak instead of typing",` | unchanged: the keys and the README stay |
| README.md `:41`, `:69`, `:73`, `:77`; CHANGELOG.md `:82`, `:116`; `docs/dev/0.5.0/a9-website-wording.md:94` | "the microphone button", the feature's name "Speak instead of typing" (the card's title), "its tooltip says *Talk with the model*" | still true |

### Design

#### What the person sees

From 44rem of box width (704 px: 1200x800 and 1024x768 with the chat list shown, and any wider
window) the three buttons carry their words, in the same soft pills:

```
[📎 Attach] [🎙 Dictate] [≋ Talk]                                                   [↑]
        Enter to send · Shift+Enter for a new line · the model asks before it changes anything
```

Narrower (720x480 with the list folded or shown, and any window with the Panel open) they are the
32 px circles of today, with the same names for a screen reader and for voice control:

```
[📎] [🎙] [≋]                                                                       [↑]
        Enter to send · Shift+Enter for a new line · the model asks before it changes anything
```

(≋ is the waveform icon; [↑] is Send.) What shows in each state:

| Window | Box | The three buttons | The hint |
|---|---|---|---|
| 1200x800, list shown | 896 px (720 once B12 lands) | words | one line, all three modes |
| 1024x768, list shown | 736 px (720) | words | one line, all three modes |
| 720x480, list folded (B1.2) | 688 px | icons | one line, all three modes |
| 720x480, list shown | 432 px | icons | two lines, as today |
| 720x480 at 150% (E1.1: a 480x320 page, the list folds itself) | 448 px (measured on the welcome screen) | icons | two lines, as today; left out while a reason blocks sending, the page being under 28rem high (E1.1) |
| the Panel open at 1200 / 1024 / 720 | about 360 / 521 / 357 px | icons | two lines (one in Ask first at 521) |

- **The words.** Attach, Dictate and Talk, after the icon, from 44rem of the box's own width, not
  the window's (the box is narrower with the Panel open or the list shown). 14 px, grey at rest
  and `fg` on hover, as the icon is. Under 44rem only the icon is drawn, as today.
- **The names.** Each accessible name starts with the word on screen, so "Click Dictate" (Windows
  Voice Access, macOS Voice Control) and a screen reader agree with what is drawn: "Attach files",
  "Dictate: speak instead of typing", "Talk with the model". The tooltips keep their words
  (Attach: "Attach images, PDFs, text files or audio"; Dictate: "Speak instead of typing (Hold
  Ctrl Shift Space to speak)", with the Mac's keys on a Mac; Talk: "Talk with the model"). Name
  and tooltip differ, so a screen reader reads the tooltip too, as the button's description.
- **Dictate keeps its word and its width in every phase.** While it records, the square and the
  word turn red (today's colour); while the speech is turned into text, the spinner and the word
  dim (the button is off, as today). The name follows the phase ("Dictate: stop and turn into
  text", "Dictate: turning your speech into text"). The reason is under How it works, 3.
- **A first-use tip.** The first time the box is drawn empty on this computer, a small card opens
  above the Dictate button and says what Dictate and Talk do:

```
        ┌─────────────────────────────────────────────────┐
        │ 🎙  Dictate turns your speech into text you can  │
        │     edit before sending.                         │
        │ ≋   Talk is a spoken conversation: you speak,   │
        │     the model answers aloud.                     │
        │                                      [ Got it ]  │
        └─────────────────────────────────────────────────┘
[📎 Attach] [🎙 Dictate] [≋ Talk]                                                   [↑]
```

  It closes with Got it, with Esc, with a click or the keyboard going anywhere else, when Talk or
  a recording starts, and when the person types or attaches something; it never comes back. The
  card never takes the keyboard from the message box, and when it is closed from inside (Got it,
  or Esc with the keyboard on the card) it gives the keyboard back to the box; a click or the
  keyboard going elsewhere leaves it where the person put it. It is not shown at all where the
  computer's storage cannot keep the "seen" mark, since nothing would stop it coming back every
  time.
- **The hint is one line from 36rem of box width** (576 px), in every mode: the Enter part is cut
  with "…" when the line is too long and keeps its whole words in a tooltip (the page has the
  whole text for a screen reader); the part about the approval mode is never cut or shrunk, since
  it is what says that Allow all or Full access (in red) is on. Under 36rem (the Panel open, or
  720x480 with the list shown) the hint wraps onto two even, centred lines as it has since 0.3.0
  (P1 item 6): nothing is cut there either. The Talk panel's own line ("Esc to end", ...) is a
  part of the same kind. E1.1's rule stays over all of it: while a reason blocks sending, a page
  under 28rem high (a zoomed small window) leaves the hint out, at any box width.

#### How it works

**1. The box is a container (B4.1).** `Composer.tsx:502` becomes `@container/box relative mx-auto
w-full max-w-4xl`. B12 changes `max-w-4xl` to `CHAT_COLUMN` on the same line: whichever lands
second keeps both edits. Tailwind compiles `@container/box` to `container-type: inline-size;
container-name: box` and `@min-[44rem]/box:` to `@container box (width >= 44rem)`; the repo
already names a container (`@container/ready`, `RuntimeIndicator.tsx`). The container and every
`@min-[...]/box:` class named in this block were compiled with the repo's Tailwind (4.3.5) and
produce the rules written here, inside `@container box (width >= 44rem)` or `(width >= 36rem)`.
The name matters: a query that names `box` ignores the unnamed containers (the chat header, Voice's
composer) and, in Voice, which has no `box`, never matches, so Voice's microphone stays a circle
without a change. The hint is inside the same div, so one container serves the buttons and the
hint.

What a container does to the box: inline-size containment (its width cannot depend on what is
in it; it is `w-full`, so nothing changes) and nothing else that shows. No child of the box is
`fixed` or `sticky`. The mention picker (`MentionPicker.tsx:109`, `absolute ... z-20`) is placed
against the same `relative` div. In Chromium, which is what Windows' WebView2 and the preview run,
`container-type: inline-size` does not make a stacking context: measured with a z-20 child under
a z-10 sibling, where `contain: layout` does trap it. WebKit (the Mac app's WKWebView) could not
be measured on this Mac: a hand check, with a one-class fix ready (Risks 12).

**2. The buttons (B4.1).** Three constants in `src/components/chatStyles.ts` (beside B12's
`CHAT_COLUMN` if it landed: add, do not reorder):

```ts
/** [0.5.0 B4.1] A button in the message box's bottom row: a 2rem circle with its icon and, from
 *  44rem of box width, a pill with its word (the box is `@container/box`, Composer.tsx). Each
 *  button adds its own colours. The chip's own `px-2.5` stays in both: the `px-0` that the three
 *  buttons added never took effect. */
export const BOX_CHIP = `${COMPOSER_CHIP} w-8 justify-center @min-[44rem]/box:w-auto`;
/** Its word, drawn from the same 44rem. Hidden, it takes no room and leaves no gap. */
export const BOX_CHIP_WORD = "hidden @min-[44rem]/box:inline";
/** Dictate's icon slot: no box in the circle (the icon is the chip's own child, as on Attach and
 *  Talk); from 44rem a 16 px box, so the 13 px Square holds the width of the 16 px Mic. */
export const BOX_CHIP_ICON =
  "contents @min-[44rem]/box:grid @min-[44rem]/box:size-4 @min-[44rem]/box:shrink-0 " +
  "@min-[44rem]/box:place-items-center";
```

`chatStyles.ts` imports `COMPOSER_CHIP` from `./studio/styles` (no cycle: that file imports only
`ui/styles`). `MicButton.tsx` and `TalkButton.tsx` import `BOX_CHIP` from `chatStyles` in place
of `COMPOSER_CHIP`, and `MicButton.tsx` also `BOX_CHIP_ICON`; `Composer.tsx` keeps `COMPOSER_CHIP`
for the queued button (`:763`). The three buttons then read:

```tsx
// Attach, Composer.tsx:717-725
className={`${BOX_CHIP} text-fg-muted hover:text-fg`}
<Paperclip size={16} aria-hidden /><span className={BOX_CHIP_WORD}>{COMPOSER_WORDS.attachWord}</span>
// Dictate, MicButton.tsx:104-115
className={`${BOX_CHIP} disabled:opacity-60 ${recording ? "text-danger" : "text-fg-muted hover:text-fg"}`}
<span className={BOX_CHIP_ICON}>{icon}</span>
<span className={BOX_CHIP_WORD}>{DICTATE.button.word}</span>
// Talk, TalkButton.tsx:27-30
className={`${BOX_CHIP} text-fg-muted hover:text-fg disabled:opacity-60`}
<AudioLines size={16} aria-hidden /><span className={BOX_CHIP_WORD}>{TALK.word}</span>
```

(`icon` is today's Mic, Square or spinner, each with its own `aria-hidden`, so the slot has none.)
Dictate and Talk have the same classes at rest, so `Composer.talk.test.tsx:57-65` (equal class
lists, Talk right after the mic) keeps passing as it is written. Attach's `aria-label` ("Attach
files") and Talk's (`TALK.button`) are unchanged, and so is Talk's tooltip wrapper.

**The circle is today's circle.** `BOX_CHIP` leaves out the `px-0` of today's three buttons, and
the `@min-[44rem]/box:px-2.5` that would have gone with it: that is the chip's own padding, and
`px-0` never took effect (Today). Under 44rem each button keeps its 10 px of padding and its icon
squeezed to 12 px wide, as now. With a word the chip is as wide as its content (10 px, the 16 px
icon, a 6 px gap, the word, 10 px) and the icons are the 16 px they ask for. Measured on the real
buttons in the preview (a throwaway edit of the components, reverted): 84.1, 88.3 and 67.7 px wide
with the words (box 896 and 736 px), and 32 px circles with the words hidden (box 432 and 688 px).

**Dictate's icon slot.** The Mic and the spinner are 16 px and the Square 13, so with a word the
chip would be 3 px narrower while it records (85.3 px against 88.3) and Talk would slide left under
the pointer: from 44rem the icon sits in a 16 px box. In the circle there must be no box. One that
does not shrink (`grid size-4 shrink-0`) draws Dictate's mic 16 px wide between two 12 px icons, and
Voice's microphone, which never has a word, 16 px against today's 12 (measured on the real buttons,
at 720x480 with the list shown or folded, and in Voice). `BOX_CHIP_ICON` is `display: contents`
until the word shows, so in the circle the icon is the chip's own child, as on Attach and Talk: all
three are 12 px, Voice's microphone keeps its 12, and whatever an engine draws for today's circle
it draws still (WebKit's way with a squeezed `svg` was not measured, and need not be). With the
words all three are 16 px, and the chip is 88.3 px in each of the three phases (idle, recording,
working), measured on a scratch page with the repo's compiled Tailwind and the real icons, which
also gave the 85.3 px.

**3. Dictate's names and why its word stays (B4.1).** In `MicButton.tsx`, `label` stays what it
is (the tooltip's words); beside it `name` is chosen by the same three phases and goes into
`aria-label`:

```tsx
const label = recording ? DICTATE.button.stop : working ? DICTATE.button.working : DICTATE.button.speak;
const name = recording ? DICTATE.button.nameStop : working ? DICTATE.button.nameWorking : DICTATE.button.name;
// aria-label={name}; title={recording || working ? label : `${label} (${DICTATE.shortcut(isMac)})`}
```

All three names start with "Dictate: ", so the name always contains the word on screen (the label
in name rule, WCAG 2.5.3). Voice's microphone is the same component and gets the same names; it
draws no word, which the rule allows. The word is drawn in every phase for a reason a click
finds: a chip that lost its word while recording would shrink by about 56 px, Talk would slide
left under the pointer, and the line under the box tells the person "Click again, or let go of
the keys, to finish" (`DICTATE.listeningHint`): the second click would land on Talk.

**4. The tip (B4.2).** One new file, `src/components/ComposerTip.tsx`, and one line in
`Composer.tsx` that mounts it (`<ComposerTip target={micRef} box={ref} quiet={boxHasSomething} />`,
last child of the box's container; `ref` is the message box's own, `Composer.tsx:215`, which
MicButton already takes as its `box`). It draws nothing in the buttons' row.

- **The mark.** `export const COMPOSER_TIP_KEY = "harnessui.composerTipSeen"`, value `"1"`. One
  function takes the tip: it reads the key, writes it, reads it back, all in one try/catch (as
  `src/lib/theme.ts` does), and answers yes only if the key was not set and now is:

```tsx
function takeTip(): boolean {
  try {
    if (window.localStorage.getItem(COMPOSER_TIP_KEY) === "1") return false;
    window.localStorage.setItem(COMPOSER_TIP_KEY, "1");
    return window.localStorage.getItem(COMPOSER_TIP_KEY) === "1";
  } catch {
    return false; // storage that cannot say, or keep, the mark: never show
  }
}
```

  The mark is written the moment the tip opens, so a closed window, a crash or a chat switch
  cannot bring it back. Where the kit's A8.3 shows its own tip when storage fails, this one does
  the opposite on purpose (design.md, B4: "if storage throws, never show"); the two tips and
  keys are separate (Risks 9).
- **When it opens.** Once, in a mount effect, if the box is drawn with nothing in it and neither
  Talk nor a recording is on: `away = quiet || talking || dictating` is read at the first draw
  through a `useRef`, so later changes do not reopen it:

```tsx
const awayAtFirstDraw = useRef(away);
useEffect(() => {
  if (!awayAtFirstDraw.current && takeTip()) setOpen(true);
}, []);
```

  Written so, the effect needs no lint exception: `npm run lint` with this repo's config is clean
  for it (checked in a scratch copy). It also opens once under `<StrictMode>`, which `main.tsx`
  uses: the effect's second run finds the mark set and does nothing, and `open` stays true.
  `quiet` is `text !== "" || images.length + documents.length + audios.length > 0` (what
  `Composer.tsx` already holds, `:208`). `talking` is `useTalk((s) => s.phase !== "off")` and
  `dictating` is `useDictate((s) => s.phase !== "idle")` (read so at `Composer.tsx:237` and
  `TalkButton.tsx:17`).
  A box restored with a draft in it does not open the tip, and does not use up the mark: the next
  empty draw does.
- **When it closes.** Got it; Esc; a pointer press or focus outside it (Radix's defaults, which
  also close it when the person clicks Dictate or Talk, the click still going through); and for
  good when `away` becomes true. That last one is set while rendering, not in an effect:

```tsx
if (away && open) setOpen(false); // before the return, as ChatView.tsx:569-576 sets its own state
```

  This is the "adjusting state when a prop changes" pattern that `ChatView.tsx:547-576` follows
  (its comment, at `:557`, names it) and `App.tsx:179-180` uses too. The usual
  `useEffect(() => { if (away) setOpen(false); }, [away])` fails `npm run lint` here:
  `react-hooks/set-state-in-effect` is an error in this config, and no disable for it exists
  anywhere in `src`. The render-time line passes lint and `tsc` (checked in a scratch copy, as was
  the effect above), so no disable is needed. Closing sets only `open`; the mark was written
  already.
- **A switch to Studio or Voice.** The chat stays mounted under them, hidden (`App.tsx` draws it
  with `hidden`), and the card is in a portal, so hiding the chat would not hide the card. What
  closes it is the switch itself: a press on whatever switches the view is a press outside, and
  the keys and events that open Studio or Voice send the keyboard to Studio's prompt or Voice's
  text box on the next frame (`focusStudioPrompt`, `focusVoiceText`), which is a focus outside.
  The chat is also the view at every start (`useStudio`'s `view` begins as `"chat"` and nothing
  saves it), so the card opens on a chat that is on screen. Read in `App.tsx` and
  `store/studio.ts`, not run: the hand checks at the end of this block include it.
- **Where.** `Popover.Root` with `open` and `onOpenChange={setOpen}` (Esc, and a press or focus
  elsewhere, close the card only through it), a `Popover.Anchor virtualRef={target}` (no element
  is added to the row; `target` is the Dictate button, passed with a `ref` prop: MicButton takes
  `ref` as a prop, React 19, and passes it to its `<button>`), and a `Popover.Portal` with a
  `Popover.Content`: `side="top" align="start" sideOffset={8} collisionPadding={12}`,
  `aria-label={COMPOSER_TIP.label}`, `onOpenAutoFocus={(e) => e.preventDefault()}` (focus never
  moves into the card), `onEscapeKeyDown={() => box.current?.focus()}` (the next bullet), and the
  classes `enter z-50 w-80 max-w-[calc(100vw-2rem)] rounded-xl border border-border bg-surface p-3
  text-sm shadow-pop`, the surface `ToolsPanel` uses (`ToolsPanel.tsx:367-370`). It has no
  `fixed` class, so E1.1's base rule for dialogs (`styles.css`, `[role="dialog"].fixed`) does not
  apply to it. Import `Popover` from `"radix-ui"` as `ToolsPanel.tsx:2` does. Inside: a list of two
  rows (a 16 px `Mic` or `AudioLines`, then the sentence), and a `SECONDARY_BUTTON`
  (`studio/styles.ts:22`) "Got it" at the right: not the primary button, so the box has no second
  main button.
- **Focus: the card returns it itself.** The card never takes the keyboard, and gives it back to
  the message box when it is closed from inside. Radix does not do that for this card: a
  non-modal Popover gives focus back on close only to its Trigger (`PopoverContentNonModal`'s
  `onCloseAutoFocus` in `@radix-ui/react-popover`: `context.triggerRef.current?.focus()`), and
  this card has none. With the Got it button focused, as a pointer press focuses it, the keyboard
  would fall to the page when the card closes and the person could not type on. So Got it's click
  handler calls `box.current?.focus()` before `setOpen(false)`, as Send's does
  (`Composer.tsx:770-773`, `ref.current?.focus()` first), and `onEscapeKeyDown` calls it too (Esc
  with the keyboard on the card). `box` is the textarea's ref, passed as a prop. A press or focus
  elsewhere gets no such call: the keyboard stays where the person put it. No `onCloseAutoFocus`
  is needed, since Radix's own handler has nothing to focus. (WebKit, the Mac app's engine, does
  not focus a button that is pressed, and the box may lose the keyboard to the press itself: the
  same call covers it; not tried here, a hand check.)
- **Checked in throwaway jsdom tests on this branch (not kept; radix-ui 1.8.1, jsdom 31, React
  19.3).**
  - With `onOpenAutoFocus` prevented, the keyboard stays in the box when the card opens. The
    test's box is `autoFocus`: a `focus()` on the box after the card is open is a focus outside
    it, which closes it.
  - Without the two `focus()` calls the keyboard is lost: with the Got it button focused first, as
    a press does, `document.activeElement` is `BODY` once the card has closed. A bare
    `fireEvent.click(gotIt)` moves no focus, leaves the box focused and hides this: a test of
    "the textarea has focus after Got it" written that way passes with nothing in the card that
    does it.
  - With the two calls: the box has the keyboard after Got it and after Esc pressed with the
    keyboard on the card; Esc pressed on the box closes the card and the box keeps the keyboard;
    a press on another button closes the card and leaves the keyboard on that button.
  - Radix arms its outside-press listener one timer tick after the card mounts, and the Popover
    defers a left-button press to the `click` that follows it (`deferPointerDownOutside: true` in
    `@radix-ui/react-popover` 1.3.1, handled in `react-dismissable-layer` 1.2.1). A press in a
    test is `pointerDown`, `focus()` on the target, then `click`, after a tick (`await act(async
    () => { await new Promise((r) => setTimeout(r, 0)); })`): a `pointerDown` alone closes
    nothing, and a `focus()` on another element closes it at once (focus outside).
  - `typeof ResizeObserver` is `"undefined"` in this jsdom, and the card (it has no
    `Popover.Arrow`) still rendered, found its dialog and closed. It needs no stub here; the test
    file stubs it as `ToolsPanel.test.tsx:7-11` does, as a precaution, since an Arrow or another
    Radix would call it.
- **Esc.** Radix handles Esc in the capture phase and prevents its default (checked: a `keydown`
  listener on the window sees `defaultPrevented` true for the Esc that closes the card and false
  for the next one), and `App.tsx:337-340` already returns when a key was prevented, so the Esc
  that closes the tip never also stops a reply; the next Esc does, as before.

**5. Keeping the tip out of tests and shots.** The chat's message box is drawn in dozens of
vitest files (Composer, ChatView, App, useDroppedPrograms ...), and every preview screen starts
with empty storage, so as written the tip would open in all of them. (The kit's "never in
`?empty=1` screens" holds by itself: `?empty=1` is Studio's flag and Studio draws no chat box; the
hazard is the opposite one.) So: `src/lib/testing/composerTipSetup.ts`, a vitest setup file
listed in `vite.config.ts`'s `setupFiles` after `asyncWaitSetup.ts`, whose one `beforeEach` sets
the key to `"1"` in a try/catch; `ComposerTip.test.tsx` removes it in its own `beforeEach`. In
the preview runner (`shoot.mjs`), a list `SEEN_KEYS = ["harnessui.composerTipSeen"]` is written
to `localStorage` for every screen by `context.addInitScript`, except a screen that says
`tip: true` (the `b4-tip-*` ones). The main loop makes one browser context per screen and theme,
so each starts with empty storage, and it already seeds `screen.platform` the same way (E1.1's
`e1-zoom150-*` screens are in the list too, and get the seeding). A8.3 adds its own key to the
list when it lands. What each of the existing test files would do with an open card was not
tried: the setup file is the precaution, and Risks 8 says what is and is not claimed.

**6. The hint (B4.3).** E1.1 (0.5.0, in the release branch this block was read on) already put a
class on the hint's `<p>`: ` [@media(max-height:28rem)]:hidden` while a reason blocks sending.
B4.3 keeps it. Three constants in `chatStyles.ts`, and the `<p>`'s class is `BOX_HINT` followed by
that conditional (the code below):

```ts
/** [0.5.0 B4.3] The hint under the box: one line from 36rem of box width; under it, the 0.3.0
 *  wrap (centred, even lines). */
export const BOX_HINT =
  "mt-1.5 px-3 text-center text-balance text-meta @min-[36rem]/box:flex " +
  "@min-[36rem]/box:justify-center @min-[36rem]/box:whitespace-nowrap";
/** Its first part (Enter ..., or the Talk panel's line): cut with an ellipsis when it must. */
export const BOX_HINT_START = "min-w-0 @min-[36rem]/box:truncate";
/** Its end (what the approval mode means): never shrunk. */
export const BOX_HINT_END = "@min-[36rem]/box:shrink-0 @min-[36rem]/box:pl-1";
```

and `Composer.tsx:794-810` (the comment and the `<p>`, with E1.1's class kept) becomes:

```tsx
{/* [0.5.0 B4.3] One line from 36rem of box width; under it, wrapped as in 0.3.0 P1. Where a
    reason blocks sending, a page under 28rem high leaves it out (0.5.0 E1.1). */}
<p
  data-composer-hint
  className={`${BOX_HINT}${props.disabledReason ? " [@media(max-height:28rem)]:hidden" : ""}`}
>
  {talking ? (
    <span title={hint} className={BOX_HINT_START}>{hint}</span>
  ) : (
    <>
      <span title={COMPOSER_WORDS.sendHint} className={BOX_HINT_START}>{COMPOSER_WORDS.sendHint}</span>{" "}
      <span data-approval-hint className={BOX_HINT_END}>· <ApprovalHint /></span>
    </>
  )}
</p>
```

The text is what it was: "Enter to send · Shift+Enter for a new line", a space, "· ", then
`ApprovalHint`. In the flex layout the space between the two spans is dropped, and `pl-1` (4 px)
stands in for it. `ApprovalHint` returns a fragment outside Full access, so the part that must
not shrink is a span Composer draws itself (`data-approval-hint`), not `ApprovalHint`'s own; the
Composer tests mock `ApprovalHint` to nothing (`Composer.test.tsx:13`, `Composer.talk.test.tsx:8`
and others) and still find the span.

E1.1's hide and B4.3's `flex` meet on the same element, and the hide must win. It does, by
order: both are the same strength (one class each), the compiled stylesheet has the
`@container box (width >= 36rem)` rule before the `@media (max-height:28rem)` one (compiled with
the repo's Tailwind; the container rule is the earlier), and in Chromium a 1000x400 page with a
600 px box gave `display: none`, 1000x600 gave `flex`, 1000x400 with a 500 px box `none`, 1000x600
with a 500 px box `block`. So a short window still leaves the hint out while a reason blocks
sending, at any box width. B4.3-2 keeps a screen for it (Screens, `b4-hint-short`). E1.1's own
two cases find the `<p>` by its sentence with `getByText`, which under this markup finds the
inner span, so B4.3 retargets them to `[data-composer-hint]` (`document.querySelector`), same
assertions (Tests).

Why 36rem (all measured with the preview's font, on the Mac; Windows' Segoe UI is narrower, by an
estimated 5%, so it has more room):

- Allow all's end part with its "· " and its 4 px gap is 425 px, the longest (Full access 347,
  Ask first 250). With the box's 24 px of padding it needs 449 px (28.1rem) to be on a line alone.
  To leave an Enter part worth reading ("Enter to send…" is 85 px) it needs 534 px (33.4rem).
  36rem (576 px) leaves 42 px of margin.
- From 42.3rem (677 px) all three modes are whole. Between 36rem and that, Ask first is whole
  (it needs 31.4rem) and Full access is whole down to 37.4rem; Allow all's Enter part shows 167 of
  228 px at 616 px and 128 px at 577 px, Full access's 206 px at 577 px. The approval part is
  whole at every width tried, 357 to 720 px, in all three modes. The tightest wide case a person
  meets is the smallest window with the list folded: the box is 688 px, Allow all's two parts are
  228 and 425 px of the 664 px inside the box's padding, so 10 px are left over, about 5 px on
  each side (Risks 16, and a hand check).
- Why one line is not used at every width. The classes of this design, put on the real DOM at
  every width instead of from 36rem (flex, centred, no wrap, `truncate` on the Enter part,
  `shrink-0 pl-1` on the end), squeeze the Enter part to nothing at 432 px in Allow all (720 wide,
  list shown), and the end part runs 9 px (8.7) past the box's text edge there; at 357 px (the
  Panel open at 720) it runs 46 px (46.2) past in Allow all and the line overflows its box, and 7
  px (6.9) past in Full access. (The kit's own wording, which has no centring and no `pl-1`, gave
  13, 88 and 10 px at the same three; with centring only, 7, 44 and 5.) Every set breaks the
  kit's "never cut" under 36rem, which is why the one-line layout starts at 36rem and the 0.3.0
  wrap stays under it. Measured in the preview's Chromium on this Mac.

**7. Words and tests that move with it.** See Words and Tests.

#### Offline, no account, no telemetry

B4 adds no command, no network call, no file and no setting. The one thing it keeps is a single
key in the webview's own storage, `harnessui.composerTipSeen` = `"1"`, beside the theme, on this
computer. Nothing is sent: no account, and the tip's being shown or closed is not counted. The
tip asks for nothing: the microphone permission is still asked only when Dictate or Talk is
used. No Tauri command is added, so none of the places in the commands checklist is touched.

### Words

All in `src/lib/words.ts`, each addition in a comment block naming the release and the item (for
example `[0.5.0 B4.1]`), beside the object it extends:

```ts
// DICTATE.button, [0.5.0 B4.1]
word: "Dictate",
name: "Dictate: speak instead of typing",
nameStop: "Dictate: stop and turn into text",
nameWorking: "Dictate: turning your speech into text",
// TALK, [0.5.0 B4.1]
word: "Talk",
// COMPOSER_WORDS, [0.5.0 B4.1] and [0.5.0 B4.3]
attachWord: "Attach",
sendHint: "Enter to send · Shift+Enter for a new line",
// a new object after COMPOSER_WORDS, [0.5.0 B4.2]
export const COMPOSER_TIP = {
  label: "What Dictate and Talk do",
  dictate: "Dictate turns your speech into text you can edit before sending.",
  talk: "Talk is a spoken conversation: you speak, the model answers aloud.",
  ok: "Got it",
} as const;
```

Unchanged: `DICTATE.button.speak`, `.stop` and `.working` (the tooltips; `scripts/docs_test.py:1777`
pins the `speak` line), `TALK.button` (the name and the tooltip), the literal `aria-label="Attach
files"` (`Composer.tsx:719`) and `DICTATE.file.attachTitle`. `DICTATE.card.title` ("Speak instead
of typing", `words.ts:4011`, the speech model's card in Voice) and the comment at
`voice/DictateCard.tsx:38` belong to the card, not the button: untouched.

What the words tests care about: "Dictate" with a capital D, because `words.test.ts:1480` refuses
a lower-case `dictat` anywhere inside `DICTATE` (the code word); no `!`, no `_` and no em dash
(`plain()`, `words.test.ts:140-146`); no "Ctrl+" in a new word (none here). The two extra names
(`nameStop`, `nameWorking`) are this design's, not the kit's: Risks 1. So is `COMPOSER_TIP.label`,
the card's accessible name.

Docs touched, by the steps below:
- `CHANGELOG.md`, 0.5.0 (written by the last step, not by this design). Changed: "**The message
  box's buttons say what they do.** In a wide window Attach, Dictate and Talk carry their words
  beside their icons; in a narrow one they stay round icons, with the same names for a screen
  reader and for voice control. The first time the box is shown, a small tip says what Dictate and
  Talk do. The line under the box stays on one line in a small window, with the part about what
  the model may do always whole; where the box is too narrow for that it wraps, as before."
  Known limits: "The message box's labelled buttons, its first-use tip and its one-line hint were
  checked in the preview in Chromium at three window sizes in both themes. They were not tried in
  the real app on Windows or the Mac, nor with a screen reader or voice control." (merged with the
  release's other "not tried" lines if there is one.)
- `e2e/preview/README.md`: a section "The message box's buttons, tip and hint (0.5.0)" naming the
  `b4-*` screens, `SEEN_KEYS`, the `tip: true` option and the `box` check.
- `docs/dev/0.4.1/owner-tryout.md` M1 (`:33`) and M10 (`:42`) and
  `docs/dev/0.5.0/f4-signing-checklist.md:80` (the owner's hand sheets) say the microphone
  button's name is "Speak instead of typing". After B4.1 that is its tooltip; in this build its
  name is "Dictate: speak instead of typing" and, in a wide window, it shows the word Dictate.
  B4.1-3 rewords the three mentions that name this build's button: M1's, f4's and M10's second
  ("Then install this build over it, and press "Speak instead of typing" once"). M10's first
  ("install the previous release, 0.4.0, press the microphone button ("Speak instead of typing")
  once") describes the 0.4.0 build, where that still is the button's name: it stays as it is, and
  the step reads M10 whole instead of grepping for the name. None of the lines is among the parts
  `scripts/docs_test.py` pins (sections, check ids, grid cells, words-and-sounds rows), which the
  step proves by running it.
- Stay true, found by the search of Today and left alone: `README.md` `:41`, `:69`, `:73` and
  `:77`, `CHANGELOG.md` `:82` and `:116`, and `docs/dev/0.5.0/a9-website-wording.md:94` (the
  microphone button, the feature's name "Speak instead of typing", and Talk's tooltip).

### Screens

What changes, light and dark:
- **1200x800 and 1024x768** (box 896 and 736 px with the list shown): the three buttons with
  their words, Send on the right, the hint on one line in every mode.
- **720x480** with the list folded (box 688 px): the three buttons as circles, the hint on one
  line in every mode. With the list shown (432 px): circles, the hint on two lines as today.
- **The Panel open at any size**: circles, the hint on two lines (the box is 357 to 521 px). Not
  shot: it is B4's smallest case, and `b4-hint-narrow-720` shows the same layout.
- **The smallest window at 150%** (E1.1's zoom: a 480x320 page, the list folded, the box 448 px):
  circles, the hint on two lines, or left out while a reason blocks sending. Not a standing `b4-*`
  screen: E1.1's own `e1-zoom150-*` screens take the chat there, and they get the tip's mark like
  every other screen. By hand, `--zoom 1.5` with `--only 'b4-*'` shows each screen at that size
  (the `box` check does not run under it).
- The header is not changed by B4 (Allow all, Full access, Whole computer and the Cloud mark stay
  where B1 and B2 put them); the hint's end part keeps Full access in red, whole, at every size.

New screens in `e2e/preview/shoot.mjs`, one per size of `TALK_SIZES` where the id says so (ids end
in the size tag), all with the first-use tip marked seen except `b4-tip-*`:

| Id | Opens | Expected |
|---|---|---|
| `b4-box-1200`, `-1024`, `-720` | `open(page, "")`, then `openChatAt(page, "Refactor the download queue")`: Ask first, nothing typed; the list is folded at 720 | 1200 and 1024: words Attach, Dictate, Talk, hint one line; 720: icons only, hint one line |
| `b4-hint-allow-720`, `b4-hint-full-720` | the same at 720 with `open(page, "approval=allowAll")` and `"approval=fullAccess"` (existing mock flags) | icons, hint one line, its end part whole (Full access in red) |
| `b4-hint-narrow-720` | at 720 with the list shown (`openChat`), `approval=allowAll` | icons, hint two lines, its end part whole |
| `b4-hint-short` | a screen of its own size, 1000x400 (`viewport`), `open(page, "")`, `openChat(page, "Lisbon in March")`: the model is not loaded, so a reason blocks sending | the hint is `display: none`: the box is 712 px (wide enough for B4.3's `flex`) and the page is under 28rem high, and E1.1's hide must win; the picture shows the box with no hint under it |
| `b4-tip-1200`, `-1024`, `-720` | `open(page, "")`, no chat opened, the mark not set | the card open above Dictate and fully inside the window; words at 1200 and 1024, icons at 720 |

B4 invents no helper; it uses the runner's own, as E1.1 left them. `open(page, query)` waits for
Studio's view, the chat list or the chat's Show chats button (`attached`), so it works with the
list folded or shown, before and after B1.2. `openChat(page, title)` calls `showList` first
(nothing happens where the list is shown) and clicks the row, so the list is shown after it: that
is what `b4-hint-narrow-720` and `b4-hint-short` want. Where the list must be folded (the 720
screens, box 688 px), `openChatAt(page, title)` of B1.1-7 does it: it opens the chat as `openChat`
does and, in a viewport under 800 px, folds the list again with `app:toggle-sidebar`; at 1200 and
1024 it leaves the list shown, so one call serves the three `b4-box-*` screens. B4.1 needs only
this design, so B1.1-7 may land after B4.1-3: then B4.1-3 adds `openChatAt` as B1's Screens
paragraph describes it, with that name and in that place, and B1.1-7, landing second, keeps one
copy (as B3.3 does). The tip screens open no chat on purpose: a click on a chat row is a press
outside the card and would close it, and the welcome screen's box is the same Composer
(`ChatView.tsx:1055`) and the place the tip really shows first.

`NOT_STUDIO` gets one `startsWith("b4-")` line (no screen has an id starting with `b4-` today:
checked in `shoot.mjs`; Studio's are `b`, `b2` and `b21-...`, and the B3 line is `startsWith("b3-")`).
`--only 'b4-*'` takes the ten screens, 20 shots. `chat/short-720` of the kit is a source photo,
not a preview id: `b4-box-720` re-takes it.

The check, added to the runner by B4.1-3 and extended by B4.2 and B4.3. A screen carries a
`box: {...}` option; the main loop reads it right after `screen.run`, before the picture, and
reports a mismatch with E1.1's `note(page, text)`: the picture is still taken, the row's error is
the note, and `--strict` exits 1 (E1.1's own path, the same as for an unanswered command). It is
not run under `--zoom` (a zoomed page has other sizes: at 150% the smallest window's box is 448
px, and the expectations below are the 100% window's).
- `words`: the text of the three buttons in order, read as
  `page.getByRole("button", { name }).innerText()` for "Attach files", "Dictate: speak instead of
  typing" and "Talk with the model" (a `display: none` span reads as empty): `["Attach",
  "Dictate", "Talk"]` or `["", "", ""]`.
- `icons` (`icons: true`, on `b4-box-*`): the width of the first `svg` in each of the three
  buttons, read as `page.getByRole("button", { name }).locator("svg").first().evaluate((el) =>
  el.getBoundingClientRect().width)`: the three are equal, within 0.5 px. Today's circles draw 12
  px and the buttons with words 16 (Design 2); the check names no number, so changing the circles'
  icon size later is a change in the code only. It is what fails when Dictate's slot keeps its
  16 px in the circle.
- `hint`: for `[data-composer-hint]`, its line count (`height / 16`, rounded), expected 1 or 2,
  and the end part whole: `[data-approval-hint]`'s right edge is not past the hint's content edge
  (by more than 0.5 px) and the hint does not overflow (`scrollWidth <= clientWidth + 0.5`); or,
  for `b4-hint-short`, `hint: "hidden"`: its computed `display` is `none`.
- `tip` (the `b4-tip-*` screens): the dialog named "What Dictate and Talk do" is visible and
  inside the page (`insideWindow(page, dialog, "the tip")`, E1.1's), and its bottom edge is above
  the Dictate button's top edge.

By eye, in every shot: clipped or overlapping text; the word level with the icon; the three
icons the same size, and in the circles as in the before shots from `main`; sideways scroll; the
tip clear of the header; the hint readable (12 px, as today); light and dark. The
header-change rule (Allow all, Full access, Whole computer, the Cloud mark in sight) applies only
to a screen where the header shows: it does, unchanged, in all of them.

### Tests

Written first, seen failing, then the code. Cases are named "B4.n: ...", as B2's are.

**B4.1** (written by B4.1-1):
- `src/components/Composer.test.tsx`, a new `describe("the message box's buttons (0.5.0 B4)")`:
  - `it("B4.1: the box is a container named box")`: `[data-composer] > div` has `@container/box`,
    `relative`, `mx-auto` and `w-full`.
  - `it("B4.1: Attach, Dictate and Talk each have a word, drawn from 44rem, and keep their names")`:
    each of the buttons named "Attach files", "Dictate: speak instead of typing" and "Talk with
    the model" ends in a `span` whose text is "Attach", "Dictate" or "Talk" and whose classes are
    exactly `hidden` and `@min-[44rem]/box:inline`; the button has `w-8`, `justify-center` and
    `@min-[44rem]/box:w-auto`; its accessible name contains its word.
  - the order case (`:794-815`, Attach files before Send) gains Dictate and Talk between them
    ("Attach files", then the Dictate button, then Talk, then Send).
  - `it("B4.1: Voice's microphone has no container to draw its word in")` (in
    `voice/Composer.test.tsx`): nothing in Voice's composer has `@container/box`.
- `src/components/MicButton.test.tsx`: the seven name queries (`:116, 122, 124, 135, 141, 151,
  192`) move to `DICTATE.button.name` (idle), `.nameStop` and `.nameWorking`; the two title
  expectations (`:136`, `:142`) keep `DICTATE.button.speak` as the tooltip. New: `it("B4.1: keeps
  the word Dictate, and a name that begins with it, in every phase")`: idle, recording and working
  each have the `span` "Dictate", the matching name, the title they had (idle: "Speak instead of
  typing (Hold Ctrl Shift Space to speak)"; recording and working: the tooltip's own words), the
  same width classes, and its icon in a `span` with `BOX_CHIP_ICON`'s classes (`contents`,
  `@min-[44rem]/box:grid`, `@min-[44rem]/box:size-4`, `@min-[44rem]/box:shrink-0` and
  `@min-[44rem]/box:place-items-center`), the same in the three; only `text-danger` differs while
  recording.
- `src/components/talk/TalkButton.test.tsx`: `it("B4.1: shows the word Talk beside the icon and
  keeps its name and tooltip")`; the existing case's "no native title" assertions stay.
- `src/components/Composer.talk.test.tsx`: `:59` queries `DICTATE.button.name`; the class-equality
  assertion is unchanged.
- `src/components/voice/Composer.test.tsx:113-115` and `Composer.test.tsx:949` use the new names.
- `src/lib/words.test.ts`: `it("B4.1: the box's words are plain, and each name contains its word")`:
  the three Dictate names start with `DICTATE.button.word + ": "`; "Attach files" contains
  `COMPOSER_WORDS.attachWord`; `TALK.button` contains `TALK.word`; `plain()` on each; the existing
  DICTATE and TALK plain tests (`words.test.ts:1469` and `:1515`) still pass.

**B4.2** (written first by B4.2-1):
- `src/components/ComposerTip.test.tsx` (new; its `beforeEach` removes the key; it stubs
  `ResizeObserver` as `ToolsPanel.test.tsx:7-11` does, as a precaution: in this repo's jsdom the
  card rendered and closed without it; Talk and dictation are set through the stores as
  `Composer.talk.test.tsx` and `TalkButton.test.tsx` do; the textarea is `autoFocus`, or focused
  before the card opens, since a `focus()` on it afterwards is a focus outside the card and
  closes it):
  1. `it("B4.2: opens once above the Dictate button, and not on the next mount")`: the dialog is
     there after the first render; the key reads "1"; unmounted and rendered again, no dialog.
  2. `it("B4.2: says what Dictate and Talk do, and offers Got it")`: the dialog's name is
     `COMPOSER_TIP.label`; both sentences and a "Got it" button are in it.
  3. Closing it, three cases, each seen failing for the expected reason:
     - `it("B4.2: Got it closes it and gives the keyboard back to the box")`: the Got it button is
       focused first (`gotIt.focus()`, as a press focuses it; a bare `fireEvent.click` moves no
       focus, leaves the textarea focused and passes with no focus call in the card), then
       clicked: no dialog, and `document.activeElement` is the textarea. Without the card's own
       `box.current?.focus()` it is `BODY`.
     - `it("B4.2: Esc closes it, and the box has the keyboard")`: Esc on the textarea closes it
       and the textarea keeps the keyboard; Esc with the keyboard on Got it closes it and the
       textarea has the keyboard.
     - `it("B4.2: a press elsewhere closes it and leaves the keyboard where it went")`: after one
       timer tick (Radix arms its outside listener then), another button is pressed as a person
       presses it: `pointerDown`, `focus()` on it, `click`. No dialog, and that button, not the
       textarea, has the keyboard. (`pointerDown` alone closes nothing in this Radix, which waits
       for the `click`; the `focus()` alone closes it at once.)
  4. `it("B4.2: is not shown when storage cannot be read, or cannot keep the mark")`: `getItem`
     throws; `setItem` throws; `setItem` does nothing (a read back gives null): no dialog each time.
  5. `it("B4.2: is not shown while Talk is on or a recording runs, and closes for good if one
     starts")`.
  6. `it("B4.2: is not shown over a box with text in it, and closes for good when text is typed")`:
     with a draft, no dialog and the key still unset; with an empty box open, typing closes it,
     and clearing the text does not bring it back.
- `src/components/Composer.talk.test.tsx`: `it("B4.2: with the tip open, Talk is still the mic's
  next sibling")`: the key removed, the card present (in `document.body`, outside
  `[data-composer]`), `mic.nextElementSibling` is Talk and the two class lists are equal.
- `src/lib/testing/composerTipSetup.test.ts` (new): `it("marks the tip seen before each test")`:
  `localStorage.getItem("harnessui.composerTipSeen")` is "1" at the start of a plain test.
- `src/lib/words.test.ts`: `it("B4.2: the tip's words are plain, and name both buttons")`: `plain()`
  on all four strings; `dictate` contains "Dictate", `talk` contains "Talk", `ok` is "Got it".

**B4.3** (written first by B4.3-1; replaces `Composer.test.tsx:842-857`, whose name and comment say
the hint wraps and which asserts the old classes, and retargets E1.1's two cases):
- `src/components/Composer.test.tsx`, `describe("the hint under the box (0.5.0 B4.3)")`:
  - `it("B4.3: is one line from 36rem of box and wraps below it, as in 0.3.0 P1")`: the
    `[data-composer-hint]` element has `text-center`, `text-balance`, `@min-[36rem]/box:flex`,
    `@min-[36rem]/box:justify-center` and `@min-[36rem]/box:whitespace-nowrap`, and none of
    `whitespace-nowrap`, `truncate`, `overflow-hidden`, `text-ellipsis` and `line-clamp-1`
    without a `@min` prefix. This keeps the old test's goal (never cut short) and states the new
    rule.
  - `it("B4.3: the Enter part is cut with an ellipsis and whole in its tooltip")`: the span with
    the text "Enter to send · Shift+Enter for a new line" has `min-w-0` and
    `@min-[36rem]/box:truncate`, and its `title` is that text.
  - `it("B4.3: the approval part is never cut")`: `[data-approval-hint]` has
    `@min-[36rem]/box:shrink-0` and none of `truncate`, `overflow-hidden`, `text-ellipsis` and
    `line-clamp-1`; the Composer test's mocked `ApprovalHint` renders nothing and the span is still
    there.
  - `it("B4.3: reads as before")`: the hint's `textContent` is `"Enter to send · Shift+Enter for
    a new line · "` with the mocked `ApprovalHint`.
- `src/components/Composer.test.tsx`, E1.1's `describe("the hint under a box that cannot send, in a
  short window (0.5.0 E1.1)")` (`:859-884`): the two cases keep their names, their comment and
  their assertions (the class `[@media(max-height:28rem)]:hidden` is on the hint while
  `disabledReason` is set, and no `max-height` class is on it where sending works). Only how they
  find the hint changes: `screen.getByText(/Enter to send · Shift\+Enter for a new line/)` finds
  the sentence's own element, which under B4.3's markup is the inner span, so they look for
  `document.querySelector("[data-composer-hint]")` instead (a `toBeTruthy()` first, so a missing
  attribute fails with its own message). Retargeted first, they fail for the expected reason (no
  `data-composer-hint` yet), then pass; B4.3's `${BOX_HINT}${props.disabledReason ? ... : ""}`
  keeps them passing.
- `src/components/Composer.talk.test.tsx`: `it("B4.3: the Talk panel's line is the same kind of
  part")`: with Talk listening, the hint holds one span with class `min-w-0
  @min-[36rem]/box:truncate`, text `TALK.hint` and the same `title`, and no `[data-approval-hint]`.
- `src/lib/words.test.ts`: `COMPOSER_WORDS.sendHint` is "Enter to send · Shift+Enter for a new
  line" and passes `plain()`.

**The preview** is the real proof of the three layouts (jsdom has no container queries, so the
vitest cases pin the classes and the preview's `box` check measures what they do): Screens.

### Steps

Each step is one agent run. The plan's tasks are B4.1 (B4.1-1 to -3), B4.2 (B4.2-1, -2) and B4.3
(B4.3-1, -2); the CHANGELOG step closes the item (numbered 5, so that it is not mistaken for
B4.4, the later model-chip task).

| # | Step | Tier | Effort | Done when |
|---|---|---|---|---|
| B4.1-1 | Tests first: the B4.1 cases of Tests (`Composer.test.tsx`, `MicButton.test.tsx`, `TalkButton.test.tsx`, `voice/Composer.test.tsx`, `words.test.ts`) and the retargeted name queries (`Composer.test.tsx:949` and the order case, `Composer.talk.test.tsx:59`, the seven in `MicButton.test.tsx`, `voice/Composer.test.tsx:113-115`) | T2 | S | `npx vitest run` on those files fails, and only in the new and retargeted cases, for the expected reason: no `@container/box`, no word span, the names still "Speak instead of typing" |
| B4.1-2 | `words.ts` (the B4.1 keys); `BOX_CHIP`, `BOX_CHIP_WORD` and `BOX_CHIP_ICON` in `chatStyles.ts`; `@container/box` on `Composer.tsx:502`; the three buttons with their words (Attach; Dictate with its icon slot and three names; Talk); no tooltip changed; no `px-0` (Risks 20). Reads B12's final column width first (Risks 10) | T2 | M | The tests of B4.1-1 pass; the whole vitest suite passes; `grep -rn 'name: "Speak instead of typing"' src` prints nothing; `grep -n 'Speak instead of typing' src/lib/words.ts` prints two lines (the button's `speak`, the card's title) |
| B4.1-3 | Preview: the `box` check (the `words` and `icons` parts), reported with E1.1's `note`, in the runner; `b4-box-*`, which open their chat with `openChatAt` (B1.1-7's; added here if it has not landed, Screens), the `startsWith("b4-")` line, the README section; the owner's hand sheets (`owner-tryout.md` M1 `:33` and M10's second mention in `:42`, `f4-signing-checklist.md:80`) | T2 | S | `--only 'b4-box-*' --strict` exits 0 and the six shots are looked at: words at 1200 and 1024, circles at 720 with the three icons the same size and as in the before shots from `main`, nothing clipped or overlapping, no sideways scroll, light and dark; the existing `t-button-*` screens pass `--strict` and show the words at 1200 and 1024; a deliberately wrong `words` expectation (tried locally, not committed) makes `--strict` exit 1, and so does Dictate's slot made `grid size-4 shrink-0 place-items-center` (the `icons` part); the three mentions that name this build's button are reworded and M10's 0.4.0 mention is left alone (read, not grepped: the old name may stay in a line as the tooltip's); `python3 -I scripts/docs_test.py` passes |
| B4.2-1 | `COMPOSER_TIP` in `words.ts`; `composerTipSetup.ts` with its test and its line in `vite.config.ts`; the Tests of B4.2, seen failing; then `ComposerTip.tsx` (the `box` prop and its two `focus()` calls, the render-time close), MicButton's `ref` prop and the mount in `Composer.tsx` | T1 | S | The new tests fail first for the expected reason (no `ComposerTip`, no setup file), then pass; the whole vitest suite passes with no existing Composer, ChatView or App test edited; `grep -rn "harnessui.composerTipSeen" src` finds `ComposerTip.tsx`, the setup file and tests only |
| B4.2-2 | Preview: `SEEN_KEYS` and the `addInitScript` seeding (every screen but `tip: true`), the `tip` check, `b4-tip-*`, the README lines | T1 | S | `--only 'b4-tip-*' --strict` exits 0 and the six shots are looked at (the card above Dictate, inside the window, readable, clear of the header); `--only 'b4-box-*,t-button-*,e1-*' --strict` shows no tip; once by hand, `--only 'b4-tip-720' --zoom 1.5` (E1.1) and a look at the picture: the card inside the 480x320 page, said in the report (not a standing screen) |
| B4.3-1 | `COMPOSER_WORDS.sendHint`; the Tests of B4.3, seen failing (they replace `Composer.test.tsx:842-857` and retarget E1.1's two cases at `:859-884`); then `BOX_HINT`, `BOX_HINT_START`, `BOX_HINT_END` and the hint's markup with `data-composer-hint` and `data-approval-hint`, E1.1's conditional class kept | T1 | S | The new cases and the two retargeted ones fail first for the expected reason (no `@min-[36rem]/box:` classes, no `[data-approval-hint]`, no `[data-composer-hint]`), then pass; the whole vitest suite passes; `grep -n "wraps in a narrow window" src/components/Composer.test.tsx` prints nothing; `grep -n "max-height:28rem" src/components/Composer.tsx` still finds the conditional |
| B4.3-2 | Preview: the `hint` check, `b4-hint-*` (four screens, `b4-hint-short` among them), the hint expectation on `b4-box-*`, the README lines | T1 | S | `--only 'b4-hint-*,b4-box-*' --strict` exits 0 and the 14 shots are looked at: one line at 720 (list folded) in Ask first, Allow all and Full access with the end part whole and Full access in red; two lines at `b4-hint-narrow-720` with nothing cut; no hint at `b4-hint-short`; a deliberately wrong `hint` expectation (tried locally, not committed) exits 1, and so does one that expects a visible hint at `b4-hint-short` |
| B4-5 | CHANGELOG (the Changed entry and the Known limits line above) | T1 | S | `python3 -I scripts/docs_test.py` passes |

Tiers: T1 x5, T2 x3, T3 x0, T4 x0. B4.1-2 first; B4.2-1 and B4.3-1 follow it (the container,
`BOX_CHIP` and the same files: `Composer.tsx`, `Composer.test.tsx`, `words.ts`, `chatStyles.ts`,
`MicButton.tsx`), and B4.2-2 and B4.3-2 follow B4.1-3 (they extend its `box` check in
`shoot.mjs`). B4.2 and B4.3 can run side by side: their hunks are apart, and each merges the
other's branch before its final checks. The plan lists B4.3 as needing only this design; it can
run first only if B4.3-1 also adds `@container/box` to `Composer.tsx:502` (the same class, so the
merge is clean), since its classes name `/box` and do nothing without it. The tip needs B4.1 (the
Dictate button it points at and the `BOX_CHIP` look); B4-5 comes last. B4.2-1 is the largest T1
step (a component, a setup file, a `ref` prop and eleven tests), kept at the plan's T1 because
every class, key and test is written out above; two failures move it to T2 by the escalation
rule.

### Owner decisions

None. B4 changes no setting and bends no app rule: offline, no account, no telemetry, data stays
on the computer, no secret and no recording. The one open choice, what the tip does where storage
fails, is built as `design.md` says (it does not show).

### Risks and open questions

Places where the planning notes and today's code differ, with the fix used above:

1. **MicButton has three names, and the notes change one.** `design.md` says "only MicButton's idle
   name changes" (its labels switch by phase, `:85`, `:97`, `:100`). If only the idle name began
   with "Dictate", a recording chip would be named "Stop and turn into text" under the word Dictate,
   which breaks the label-in-name rule and "Click Dictate" while recording; and if the word were
   dropped in those phases the chip would shrink by about 56 px, so Talk would slide under the
   pointer between the two clicks the person is told to make. Fix: the word stays in every phase and
   all three names begin with "Dictate: " (`nameStop` and `nameWorking` are added to the kit's
   `name`); the titles are unchanged. Voice's microphone, the same component, gets the same names.
   The tests under Today change with it.
2. **The hint wraps on purpose, and a test says so.** 0.3.0 P1 item 6 made it wrap because "…the
   model asks before it ch…" was cut at 720; `Composer.test.tsx:842-857` asserts none of the
   cutting classes and both `text-balance` and `text-center`. B4.3 reverses it from 36rem and keeps
   its goal under it. The old case is replaced, not loosened: the new cases assert the goal in a
   stronger form (the end part is never cut, measured at 11 widths in three modes) and the same wrap
   under 36rem. The Talk branch (`hint`, `:277`, drawn at `:803-805`) is the same kind of part.
3. **The kit's one-line classes cut the approval part in a narrow box.** The one-line classes put
   on the real DOM at every width, in the preview's Chromium: at 432 px (720x480, list shown) the
   Enter part is squeezed to nothing and Allow all's end part runs 9 px (8.7) past the text edge;
   at 357 px (the Panel open at 720) it runs 46 px (46.2) past and the line overflows its box, and
   Full access runs 7 px (6.9) past. That is this design's class set (flex, centred, no wrap,
   `truncate` on the Enter part, `shrink-0 pl-1` on the end part); the kit's wording alone, with no
   centring and no `pl-1`, gave 13, 88 and 10 px, and with centring only 7, 44 and 5. Every set
   breaks the kit's own "never cut". Fix used: the one-line classes apply from 36rem of box width
   and the 0.3.0 wrap stays under it (Design 6). The cost: under 36rem Allow all and Full access
   take two lines, where the kit's rule gives one line with the Enter part cut or squeezed away.
   Ask first loses nothing: it stays on one line down to 31.4rem (502 px), which includes the
   Panel open at 1024 (521 px). If the owner would rather keep the kit's single rule, the change
   is removing the `@min-[36rem]/box:` prefixes, and Allow all and Full access are then cut in
   the narrow boxes.
4. **`ApprovalHint` returns a bare fragment outside Full access** (`AllowAllButton.tsx:67-71`), so
   `shrink-0` cannot go on it. Fix: Composer draws the span (`data-approval-hint`). The Composer
   tests mock `ApprovalHint` to nothing (`Composer.test.tsx:13`, `Composer.talk.test.tsx:8`, and the
   queue, dropped-programs and ChatView tests), so the span, not `ApprovalHint`, is what they find.
5. **The microphone's name is used in more places than the notes list.** The kit and `design.md`
   name `Composer.test.tsx`, `voice/Composer.test.tsx`, `voice/DictateCard.tsx`,
   `TalkButton.test.tsx` and `shoot.mjs`. A search of the whole tree for each of the three names and
   for the constants found the table under Today. Not on their lists: `MicButton.test.tsx` and
   `Composer.talk.test.tsx` (they use the constant `DICTATE.button.speak`, which a search for the
   words misses) and the owner's hand sheets, three mentions in three lines of two files:
   `owner-tryout.md` M1 (`:33`), M10's second mention (`:42`) and `f4-signing-checklist.md:80`.
   M10's first mention, in the same line, names the 0.4.0 build's button ("install the previous
   release, 0.4.0, press the microphone button ("Speak instead of typing") once"): that build still
   calls it so, and it stays. On their lists but needing no edit: `voice/DictateCard.tsx:38` (a
   comment on the card's title), `TalkButton.test.tsx:36` (it uses `TALK.button`, unchanged) and
   `shoot.mjs:706` and `:716` (they name Talk).
   `scripts/docs_test.py:1777-1778` pins `speak: "Speak instead of typing",` and `button: "Talk with
   the model",` in `words.ts`: the keys stay and the new keys are added beside them.
6. **The kit's sketch ends the hint with "Ask first".** The code's words are "the model asks before
   it changes anything" (`APPROVAL_HINTS`). The sketch is a picture; the strings stay.
7. **Two tip texts.** `design.md` (B4, Words) has one string, `COMPOSER_TIP.text`: "Dictate types
   what you say into the box. Talk is a spoken back-and-forth with the model." The kit's section has
   two sentences and a Got it. This block follows the kit's: one sentence per button, so each gets
   an icon row, and its Dictate sentence says what the README says (the text lands in the box for
   the person to check and change before sending). Read `design.md`'s Words line with that change.
8. **`?empty=1` is not the preview's hazard; empty storage is.** The notes say never in `?empty=1`
   screens. That flag is Studio's (`mock/ipc.ts`) and Studio draws no chat box, so it holds by
   itself. What would break: every Playwright context starts with empty storage, so the tip would
   open in every chat screenshot, and in every vitest file that draws the box (Composer, ChatView,
   App, `useDroppedPrograms` and more), where an open card could change what a test finds (a
   dialog in the page, a closing animation, focus moved or not) and would be a surprise in a file
   that has nothing to do with it. (Not claimed: that it would throw. A Radix popover may call
   `ResizeObserver`, which this repo's jsdom lacks, and `ToolsPanel.test.tsx:7-11` stubs it; the
   tip card, which has no arrow, rendered and closed without the stub in a scratch test, so what
   each existing file would do with an open card was not tried.)
   Fix: the setup file and the runner's `SEEN_KEYS` (Design 5). "With a microphone" in the notes is
   read as "whenever the Dictate button is drawn", which is always in the chat's box.
9. **B4.2 and A8.3 differ on storage failure on purpose.** A8.3 (the headphones line inside the Talk
   panel, key `harnessui.talkTipSeen`) shows its tip when storage fails. B4.2 does not, as
   `design.md` says: a card over the box on every start is a worse fault than a missing tip. They
   are two tips on two surfaces with two keys; Talk starting closes this card, so a person never has
   both on screen.
10. **B12's column and the 44rem threshold.** B12 caps the box at 45rem (720 px) on the same line as
    `@container/box` (`Composer.tsx:502`, which holds `max-w-4xl` today). Words need a box of at
    least 704 px, so a 720 px box passes with 16 px to spare: 1200 and 1024 show words, as designed.
    If B12's own check (65 to 85 characters a line, `plan.md:371`) sends it to 42rem (672 px;
    `design.md:733`), the words would never show at any window size. Fix: B4.1-2 reads B12's final
    value and, if it is narrower than 45rem, changes `44rem` to `40rem` in both constants in the
    same commit. Whichever of B4.1 and B12 lands second keeps both edits on that line; both also
    edit `chatStyles.ts` (add, do not reorder). B14's design already uses 44rem
    (`added/projects-prompts.md:121`).
11. **The one-line hint at 720x480 needs the list folded (B1.2), and the preview opens chats from
    the list.** Today the list is shown at 720, the box is 432 px and the hint is two lines. After
    B1.2 the page starts folded. The runner already copes since E1.1: `open()` waits for the list
    or for Show chats, and `openChat` shows the list first (`showList`). The `b4-*` screens use
    those and B1.1-7's `openChatAt` (it folds the list again under 800 px); B4 adds no helper of
    its own. Before E1.1, `open()` waited only for Studio's view or the chat list, so with the
    list folded `open(page, "")` timed out; E1.1 widened the wait (it is in the release branch this
    block was read on). If B1.1-7 lands after B4.1-3, B4.1-3 adds `openChatAt` with B1's name and
    body, and B1.1-7 keeps one copy.
12. **A container might trap the mention picker in WebKit.** Measured in Chromium, it does not
    (Design 1). WKWebView could not be tried here. If the picker (`z-20`, up to 18rem high) draws
    under the header (`z-10`, `ChatView.tsx:682`) at 720x480 on the Mac, add `z-20` to the
    container's classes. A hand check.
13. **The tip's anchor must add no element, so MicButton takes a `ref`.**
    `Composer.talk.test.tsx:57-65` needs Talk to be the mic's next sibling and the two class lists
    equal: a wrapper around Dictate or a different class set would break it. A `ref` prop (React 19)
    with `Popover.Anchor virtualRef` adds nothing to the row, and the portal puts the card in
    `body`.
14. **The card sits over the text box, and a screen reader may not announce it.** Above the button
    is also above the text box, so words being typed would be covered: hence `quiet` (typing or
    attaching closes it for good). Focus never moves into the card, so a screen reader is not told
    it appeared; the buttons' own names say the same in short. A hand check with NVDA and VoiceOver;
    if it should be announced, `role="status"` on the content is the change (it overrides Radix's
    `dialog`). The card is reached by a pointer in practice: it sits in a portal at the end of the
    page, so a Tab from the box goes to Attach first, and that focus outside closes it (Radix's
    rule), and Esc closes it from anywhere. It needs no keyboard route of its own, being a tip
    that Esc or carrying on dismisses; the card's two `focus()` calls (Design 4, which is why the
    box's ref is a prop) are for the pointer on Got it and for Esc with the keyboard on the card.
15. **B10, B14 and B4.4 build on this.** B10's `below` slot sits inside this container under the
    hint (`added/chat-ui.md:627-630`); the tip is a card in a portal, not a line, so nothing under
    the hint moves when it shows. B14.2 replaces Attach with a "+" menu button and takes `BOX_CHIP`
    and `BOX_CHIP_WORD` for its word, so every button changes at the same width
    (`added/projects-prompts.md:121`); `COMPOSER_WORDS.attachWord` goes with the Attach button. B4.4
    (planned, waits for the owner's yes; `design.md` says it is not in 0.5.0) puts the model chip
    and Thinking at the start of the row and shortens them under 44rem; its `BOX_CHIPS` words
    (`added/chat-ui.md`, section 8) are separate from the keys here. The tip is anchored to Dictate,
    not to the row, so it follows Dictate if chips are added before it.
16. **Everything was measured on the Mac only.** The numbers are Mac Chromium with the system font;
    this Mac cannot run WebView2 or WKWebView. Windows' Segoe UI is narrower (an estimated 5%), so
    the 36rem and 44rem thresholds have margin there; the real windows are hand checks. The
    tightest margin is Allow all at 720x480 with the list folded: the box is 688 px and the line is
    654 px (228 px for the Enter part and 425 for the end part, 653.6 together) in the 664 px
    inside the box's padding, so 10 px are left over, about 5 on each side. A webview whose text
    is a few percent wider would cut the last letters of the Enter part with an ellipsis, never
    wrap the line, and never touch the end part. Still a hand check, in Allow all, on Windows and
    on the Mac. Full access has 89 px to spare there and Ask first 186.
17. **The tooltip of the cut Enter part is a `title`.** A pointer shows it; a keyboard does not. The
    page text is whole, so a screen reader reads all of it, and the shortcut sheet lists the keys.
    Accepted, as the notes ask for a tooltip.
18. **E1.1 landed on the same hint, and B4.3 must keep what it did.** E1.1 (0.5.0) put
    ` [@media(max-height:28rem)]:hidden` on the `<p>` while a reason blocks sending, with two cases
    (`Composer.test.tsx:859-884`) that look the `<p>` up by its sentence. B4.3's markup puts the
    sentence in a span, so those cases would find the span and fail: B4.3-1 retargets them to
    `[data-composer-hint]`, same assertions (Tests). The two rules meet in CSS too: one class each
    on one element, so the later one in the compiled sheet wins, and today that is E1.1's hide
    (Design 6). The meeting is real: any page under 28rem high with a box of 36rem or more, for
    instance a 1280x720 window at 175% (a 731x411 page, the list folded, a box of 699 px). If a
    later Tailwind or a new variant flipped the order, the hint would come back in a short window
    and be cut at its edge as E1.1 found; `b4-hint-short` (Screens) is the proof that fails first.
    E1.1's other change that B4 meets is the zoomed window: at 150% in the smallest window the box
    is 448 px (icons, the hint on two lines or left out), and `--zoom` is a way to look, not a
    baseline: B4's `box` check is not run under it.
19. **Two things that look like Radix's job, or an effect's, are neither.** (a) The keyboard after
    Got it. Radix gives focus back on close to a non-modal Popover's trigger only, and this card
    has none, so once a pressed Got it is gone the page has no focused element (`BODY`; seen in a
    scratch jsdom test). The card focuses the message box itself, in Got it and in Esc (Design 4);
    a test that clicks Got it without focusing it first cannot see the difference (Tests, B4.2,
    case 3). (b) Closing for good when `away` turns true. A `useEffect` that calls `setOpen(false)`
    fails `npm run lint` here (`react-hooks/set-state-in-effect`, an error in this config, with no
    disable anywhere in `src`), so it is set while rendering, as `ChatView.tsx:569-576` does
    (Design 4).
20. **The circle already has the padding the kit gives the word.** The kit has the chip give up
    `w-8` and take `px-2.5` when the word shows, as if the circle had no padding. Today's three
    buttons add `px-0` to `COMPOSER_CHIP`, which has `px-2.5`, and in the compiled sheet `.px-0` is
    the earlier rule, so `px-2.5` wins: measured on the real buttons, 10 px of padding in the 32 px
    circle and each icon squeezed to 12 px wide (Today). Fix: `BOX_CHIP` has neither the `px-0` nor a
    `@min-[44rem]/box:px-2.5` (two no-ops), and only `w-8` gives way to `w-auto` (Design 2). What
    follows for Dictate: an icon box that keeps its 16 px in the circle (`size-4 shrink-0`) would
    draw its mic larger than the paperclip and the waveform, and Voice's microphone too;
    `BOX_CHIP_ICON` is a box only from 44rem, and the preview's `icons` check fails for the other
    (Screens). If the owner wants the 16 px icons the code asks for in the circles, that is a change
    to 0.4.1's look that nobody asked for: `px-0` would have to win, on the three buttons and
    Voice's microphone together.

Open questions: none for the owner. Hand checks only the owner can do, in the real window on Windows
and on the Mac: the words at 1200x800 and 1024x768 and circles at 720x480 with the three icons the
same size, as in 0.4.1 (Risks 20), nothing clipped; the hint on one line at 720x480 with the list
folded, in Ask first, Allow all and Full access, and on two lines with the Panel open, the end part
whole in both; Dictate keeping its place while recording (click it, then click it again without
moving the pointer); the tip showing once on a fresh start, closing with Got it, with Esc and with a
click, and staying closed after the app is restarted, and not showing while Talk is on; the card
gone, with nothing left over Studio or Voice, when the person switches to either with it open, by
key and by click; Windows Voice Access and macOS Voice Control saying "Click Dictate", "Click Talk"
and "Click Attach"; NVDA and VoiceOver reading the three names, the recording and working names and
the tip (Risks 14); the keyboard after Got it, on Windows and on the Mac (type a letter: it should
land in the box; WebKit does not focus a button that is pressed, Risks 19); Allow all on one line at
720x480 with the list folded, which has only about 5 px to spare on each side here: the end part
must be whole, and the Enter part may lose its last letters to an ellipsis (Risks 16); the smallest
window at 150%: icons, the hint on two lines or left out while the box says it cannot send, and, on
a first start, the tip inside the window (Risks 18); and the mention picker over the header at
720x480 on the Mac (Risks 12).

---

## B5. The Talk panel: a failure points to "the top" instead of giving a button

Sub-tasks in 0.5.0: B5.1 paused heading, calm sentence and fix button; B5.2 End centred below the
line; B5.3 short windows (64 px circle and two-line last-exchange caption).

### Problem

When Talk pauses because of a failure (for example, the model is not loaded or no model is chosen),
its line is drawn in red, starts with "Paused. ", and tells the person to pick or load a model "at
the top of the chat" instead of offering a button right there. The End button sits in the top-right
corner away from the circle and line, and in a short window (under 600 px high, such as 720x480)
the 96 px circle leaves little room to see what was just said.

### Today

- `src/store/talk.ts`: `pause(line, by)` (`:452`) stores `pausedBy: TalkPause | null` and `line`,
  with no action hint (`pauseFix`). `errorWords(e)` (`:241`) joins `e.message` and `e.nextStep`,
  which for `model_not_loaded` and `no_model` (`src-tauri/src/chat.rs:860-879`) ends with "at the
  top of the chat". `sendWords` (`:694`, `:705`) appends `TALK.wordsKept` when words were saved to
  the chat box.
- `src/components/talk/TalkPanel.tsx`: a failed pause draws `data-talk-line` in `text-danger`
  (`:165`, `:195`), has no heading or fix button, and places End at `absolute top-0 right-0`
  (`:200`) in every non-needs phase. `ChatNeed` (`:396-417`) already loads the chat's model via
  `useApp.getState().pickModel(modelRef)` or opens the picker via `app:choose-model`.
- `src/components/talk/TalkCircle.tsx`: fixed `size-24` (96 px, `:165`) and 26 px icon (`:186`).
- `src/lib/words.ts`: `TALK.paused`, `pausedIdle`, `heardFailed`, `turningTimeout`, `sendFailed`,
  `replyFailed`, `voiceFailed`, `busy`, `micFailed` (`:4197-4224`) all start with `"Paused. "`.

### Design

#### B5.1 Paused heading, calm sentence, fix button

- **Store (`src/store/talk.ts`)**:
  - `export type TalkPauseFix = "load" | "choose" | "retry" | null;`
  - `TalkState` gains `pauseFix: TalkPauseFix` (initial `null`). `go(...)`, `start()`, `open()`,
    and `end()` reset it to `null`. `pause(line, by = "failure", fix: TalkPauseFix = null)` sets it.
  - `export function fixFor(error: ErrorInfo | null | undefined): TalkPauseFix`:
    - `code === "model_not_loaded"` → `"load"`;
    - `code === "no_model"` → `"choose"`;
    - any other non-null error → `"retry"`;
    - `null` / `undefined` → `null`.
  - `pauseErrorWords(e, fix)`: when `fix === "load"` or `fix === "choose"` (a button is offered on
    the panel), drop `e.nextStep` if it points "at the top" (`/at the top/i`), leaving `e.message`
    alone; otherwise keep `errorWords(e)`. `TALK.wordsKept` ("Your words are in the chat box.")
    still appends when words were kept in the draft.
  - Every failure pause passes `fix`: `settle()` and `sendWords()` pass `fixFor(failure)`;
    `transcribe()` failure, `turningTimeout`, `readingEnded("failed")` and `micFailed` pass
    `"retry"`; idle and busy pauses pass `null`.
- **Panel (`src/components/talk/TalkPanel.tsx`)**:
  - When `phase === "paused"`, show `<h3 data-talk-paused-title>` with `TALK.pausedTitle` ("Paused"),
    followed by `<p data-talk-line>` in the normal text colour (`text-fg`, never `text-danger`).
  - When `phase === "paused" && pauseFix !== null`, show one button right under the line:
    - `"load"` → `TALK.loadModel` ("Load model"), calling `pickModel(modelRef)` (reusing the same
      helper as `ChatNeed`);
    - `"choose"` → `TALK.chooseModel` ("Choose a model"), dispatching `app:choose-model`;
    - `"retry"` → `TALK.tryAgain` ("Try again"), calling `useTalk.getState().start()`.
  - Screen reader (`[data-talk-said]`): in `toldNow`, when `phase === "paused"`, announce
    `${TALK.pausedTitle}. ${line}` (once per pause line), since the `"Paused. "` prefix moved out
    of `TALK`'s sentences into the heading.

#### B5.2 End at the bottom centre

- In every non-needs phase, remove the `absolute top-0 right-0` corner wrapper and render `end` in a
  centred row below the panel's line (and below the pause fix button when shown).
- In the `needs` phase (`inNeeds`), `end` stays beside the heading line, as today.

#### B5.3 Short windows (under 600 px high)

- **`src/components/talk/TalkCircle.tsx`**: under `[@media(max-height:599px)]`, the circle shrinks
  from `size-24` (96 px) to `size-16` (64 px), `inset-2.5` core ring to `inset-1.5`, and icon from
  26 px to 20 px.
- **`src/components/talk/caption.ts` (new file)**: pure `lastExchange(messages, generation)` returning
  `{ said: string | null; reply: string | null }`:
  - `said`: the last non-empty `user` message's text, whitespace collapsed to one line.
  - `reply`: if `generation` is running for this chat and has non-empty `text`, that text collapsed
    to one line; otherwise the newest non-empty `assistant` message after that user message (or the
    newest assistant message if no user message exists), collapsed to one line.
  - Both return `null` when empty.
- **`src/components/talk/TalkPanel.tsx`**: outside `needs` and `paused`, when either `said` or
  `reply` is non-null, render a two-line caption block (`data-talk-caption`, `hidden
  [@media(max-height:599px)]:flex flex-col items-center gap-0.5 max-w-full px-2 text-xs text-fg-muted`)
  with one truncated (`truncate max-w-full`) line for what Talk last heard and one for how the
  reply begins.

### Words

In `src/lib/words.ts` (`TALK`, marked `[0.5.0 B5]`):
- `pausedTitle: "Paused"`
- `loadModel: "Load model"`
- `tryAgain: "Try again"`
- `chooseModel` already exists (`MODEL_PICKER.choose`, "Choose a model").
- `paused`, `pausedIdle`, `heardFailed`, `turningTimeout`, `sendFailed`, `replyFailed`,
  `voiceFailed`, `busy`, `micFailed`: drop the leading `"Paused. "`.

### Screens

- `t-failed-load` (paused with `pauseFix: "load"`, showing the Paused heading, calm sentence, Load
  model button, and centred End) and existing `t-failed-*`.
- `t-speaking-720` (720x480: 64 px circle, two-line caption, centred End).

### Tests

- `src/store/talk.test.ts`: `fixFor` maps `model_not_loaded` → `"load"`, `no_model` → `"choose"`,
  other errors → `"retry"`; `pauseFix` is set on failure and cleared on `start()` and `end()`;
  no "at the top" next step when `"load"` or `"choose"` is offered.
- `src/components/talk/TalkPanel.test.tsx`: Paused heading and normal text colour (no `text-danger`);
  the three fix buttons (`Load model`, `Choose a model`, `Try again`, where Try again restarts Talk);
  screen reader hears `"Paused. <line>"` once; End is centred below the line (not `absolute top-0
  right-0`) in non-needs phases and beside the line in `needs`; short-window caption renders the
  two truncated lines.
- `src/components/talk/TalkCircle.test.tsx`: shrinks to `size-16` under `max-height:599px`.
- `src/components/talk/caption.test.ts` (new): `lastExchange` picks the last user message and the
  live or stored reply, collapses whitespace, and returns nulls on an empty chat.

