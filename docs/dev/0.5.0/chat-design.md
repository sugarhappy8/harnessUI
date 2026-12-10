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
  setup (`src-tauri/src/lib.rs:845-848`), and whether WebView2 and WKWebView report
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
existing rule at `shoot.mjs:867-874` fails on any problem). The table gets a `header` column with
the height. The limits:
- 50 px at 720 and 1024 for `b1-compact`, `-more`, `-status`, `-new`, `-full` and `-welcome`;
  112 px (today's wide limit, `e2e/scripted_agent.py:6941`) at 1200, where these headers are wide.
- 50 px at every size for `b1-compact-panel`; 90 px at every size for `b1-compact-panel-full`.
- `see`: `more` on every `b1-compact*` with a chat; `approval`, `whole` and `cloud` on
  `b1-compact-full` and `b1-compact-panel-full`; `usage` on `b1-compact-welcome`.

`b1-compact*`, `b1-list-*` go into `NOT_STUDIO` (as `:711` does for `t-`); `studio-main-*` is
Studio's own and keeps the body-share rule. The existing chat screens at 720 (`t-*-720`,
`y20-shortcuts-*-720`) will show the compact header and a folded list: expected, and listed in the
PRs' before/after notes. `e2e/preview/README.md` lists the new screens, the header check and the
`cloud=1` and `fresh=1` flags.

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
    commands and the body share (`shoot.mjs:791-810`, `:867-874`). Fix: the header check in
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
start at 1200x800 that shows the chat list (the window is created hidden, `src-tauri/src/lib.rs:848`;
`listFitsWindow` treats a width of 0 as wide in case the page reads it before the window shows),
and the Linux probe.
