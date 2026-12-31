// Plain words for chat navigation, composer, tools, approvals, headers, exports, and projects.
import { APP_NAME } from "../app";
import { shortcut } from "../shortcut";
import { count, wordsPerSecond } from "./runtime";

/** The sidebar's section tabs: Chat, Studio and Voice, switched like tabs. Studio's and Voice's
 *  names and shortcuts are STUDIO_NAV and VOICE_NAV. */
export const SECTION_TABS = {
  label: "Sections",
  chat: "Chat",
  chatTitle: "Chat (open the chat you were in)",
} as const;

/** [0.5.0 B20.3] The sidebar's other tooltips and the search box's hint, each with its key as this
 *  computer writes it ("New chat (Ctrl+N)", "New chat (⌘N)" on a Mac). */
export const SIDEBAR_WORDS = {
  newChat: (mac: boolean) => `New chat (${shortcut("Mod+N", mac)})`,
  models: (mac: boolean) => `Models (${shortcut("Mod+M", mac)})`,
  settings: (mac: boolean) => `Settings (${shortcut("Mod+,", mac)})`,
  /** [0.5.0 A6] The search box's placeholder, with the number of chats when it is known: "Search
   *  734 chats (Ctrl+K)", "Search 734 chats (⌘K)" on a Mac, "Search 1,234 chats (Ctrl+K)". */
  search: (total: number | null, mac: boolean) =>
    total === null
      ? `Search chats (${shortcut("Mod+K", mac)})`
      : `Search ${count(total)} ${total === 1 ? "chat" : "chats"} (${shortcut("Mod+K", mac)})`,
  /** [0.5.0 A6] The row at the end of a full chat list: it loads 200 older chats. */
  showOlder: "Show older chats",
} as const;

// [1.1.0 V2] Archiving a chat: the chat list's Archived switch, its row buttons and the chat's More
// menu, and what the list says while it shows the archived chats.
export const ARCHIVE_WORDS = {
  switch: "Archived",
  archive: "Archive",
  unarchive: "Unarchive",
  archiveChat: (title: string) => `Archive ${title}`,
  unarchiveChat: (title: string) => `Unarchive ${title}`,
  none: "No archived chats.",
  noMatch: "No archived chats match.",
  /** The chat list when every chat is archived: it has chats, under the switch. */
  allArchived: "All chats are archived.",
  searchLabel: "Search archived chats",
  /** The search box's placeholder in the archived view, with their number when there are some and
   *  it is known. It is shorter than the other view's, to fit the box. */
  search: (total: number | null, mac: boolean) =>
    !total
      ? `Search archived (${shortcut("Mod+K", mac)})`
      : `Search ${count(total)} archived (${shortcut("Mod+K", mac)})`,
} as const;

// 0.6.5 (E2.1, E2.5): the delete question in the chat list.
export const DELETE_CHAT = {
  title: "Delete this chat?",
  /** What goes: messages, attached files and pictures. */
  body: "Its messages, attached files and pictures are removed from this computer. This cannot be undone.",
  /** What the audit log keeps after E2.2 removes the chat's details. */
  audit:
    "The audit log keeps only that a tool was used, its decision and when — never what the tool was given or returned.",
  /** Shown only when upgrade copies exist on disk (`appInfo.upgradeCopies`). */
  copies: "Copies made before an app update may still hold this chat until newer copies replace them.",
  cancel: "Cancel",
  confirm: "Delete chat",
  deleting: "Deleting…",
} as const;

// 0.6.5 (E2.5): Settings → Audit log redacted rows after a chat is deleted.
export const AUDIT_REDACTED = {
  label: "Removed when the chat was deleted",
  tooltip:
    "When a chat is deleted, its tool arguments, previews, notes and result summaries are removed from the audit log. Only the time, tool name and decision are kept.",
} as const;


/** The chat's message box (Task B11): its list of attached files, and the limits it keeps to
 *  (the backend's `MAX_IMAGES`, for pictures and for other files). */
export const COMPOSER_WORDS = {
  attachments: "Attachments",
  /** While files are held over the window. */
  dropHere: "Drop files to attach them",
  /** A drop, a paste or *Send to chat* that went past the limit. */
  tooManyPictures: (max: number) => `${max} pictures at most in one message. The rest were not added.`,
  /** [0.3.0 F3] The same for files that are not pictures (PDFs, text files). */
  tooManyFiles: (max: number) => `${max} files at most in one message. The rest were not added.`,
  /** [0.3.0 F3] Under the attached pictures, and why Send is off: the chat's local model was
   *  loaded without its picture file, and the app refuses a message with a picture then. */
  cantReadPictures: "This model can't read pictures",
  /** [0.4.0 A3] Send pressed while the model loads: the line above the box, and its button. */
  queued: "Your message will send when the model is ready.",
  queuedCancel: "Don't send",
  /** The model did not become ready: the message stayed in the box. */
  queueDropped: "The model didn't load, so your message was not sent. It is still in the box.",
  queuedSendTitle: "Send when the model is ready",
  /** [0.5.0 B4.1] Word drawn beside the paperclip in a wide box. */
  attachWord: "Attach",
  /** [0.5.0 B4.3] First part of the hint line under the box. */
  sendHint: "Enter to send · Shift+Enter for a new line",
} as const;

/** [0.5.0 B4.2] First-use tip above the Dictate button saying what Dictate and Talk do. */
export const COMPOSER_TIP = {
  label: "What Dictate and Talk do",
  dictate: "Dictate turns your speech into text you can edit before sending.",
  talk: "Talk is a spoken conversation: you speak, the model answers aloud.",
  ok: "Got it",
} as const;

/**
 * [0.3.0 F3] The chat's notice, with Continue, when the app kept the person's message but
 * could not start the reply to it (the error line under it says why): the message shows in
 * the chat, and Continue asks for the reply to it again without sending anything more.
 */
export const NO_REPLY_WORDS = {
  message: "Your message was saved, but the reply did not start.",
  nextStep: "Choose Continue to ask for the reply again.",
} as const;

/** [WW2] The chat's own words that are not the message box's. */
export const CHAT_WORDS = {
  /** A link in an answer, when the browser could not be opened: said under the link's address. */
  linkNotOpened: "The page could not be opened in your browser. Copy the address above and open it there.",
  /** [R2-17] The message box after the chat's own model failed to load: the failure's own next
   *  step (`nextStep`), else what the header offers for it. */
  loadFailed: (nextStep: string) => `The model didn't load. ${nextStep}`,
  /** The header offers Try again: a new load may work (out of memory, a port in use). */
  loadAgain: "Choose Try again above.",
  /** The header offers another model: a new load fails the same way (an unreadable file, a kind
   *  of model this runner has not learned). */
  loadAnother: "Choose another model at the top.",
  /** [R2-18] Said politely, outside the reply being written (which holds back what it says),
   *  while this chat's reply waits for the person's answer on its cards. [WW4] It names what
   *  waits by its card's own title ("Run a command"), the newest card's when several wait. */
  approvalsWaiting: (n: number, title: string) => {
    const what = `“${title.trim().replace(/\.$/, "")}”`;
    return n === 1
      ? `The reply is waiting for your approval: ${what}. The question is at the end of the chat.`
      : `The reply is waiting for ${n} approvals. The newest is ${what}. The questions are at the end of the chat.`;
  },
  /** The note's box on an approval card: only a refusal takes the note to the model. */
  approvalNote: "Note for the model (optional, sent only if you deny it)",
  /** [R2-23] Read before each message's text, for a screen reader: who wrote it. [0.5.0 A5] Each
   *  is a level-2 heading, so the heading keys of a screen reader jump from message to message. */
  you: "You",
  app: APP_NAME,
  /** [0.5.0 A5] The hidden status line, said once, politely, when this chat's own reply ends: how
   *  it ended, by the newest reply's own status and error. Opening another chat says nothing. */
  statusFinished: "Reply finished.",
  statusStopped: "Reply stopped.",
  statusCutOff: "Reply cut off.",
  statusError: (message: string) => `Error: ${message}`,
  /** [R2-21] The names of the blocks that scroll, which the keyboard can reach and scroll. */
  code: "Code",
  /** [WW4] A code block's name with its fence's language, as its head line shows it ("Code,
   *  rust"); "Code" alone for a fence that names none. */
  codeIn: (language: string | null) => (language ? `Code, ${language}` : "Code"),
  table: "Table",
  /** An approval card's action as the app will run it. */
  action: "The action in full",
  /** [WW5 Q-1] The button at the start of the chat's top bar while the chat list is folded: its
   *  name and tooltip, with the shortcut that does the same (written as the sidebar's are).
   *  [0.5.0 B20.3] A function of the computer: "Show chats (Ctrl+B)", "Show chats (⌘B)" on a Mac. */
  showChatsFor: (mac: boolean) => `Show chats (${shortcut("Mod+B", mac)})`,
  /** [0.5.0 B21.1] Added to the Show chats tooltip and aria-description when showing the list
   *  closes the open Panel to make room. */
  closesPanel: "The Panel closes to make room.",
  showChatsClosesPanel: (mac: boolean) => `Show chats (${shortcut("Mod+B", mac)}). The Panel closes to make room.`,
  /** [0.5.0 B3] Above the message box when the chat's model is not loaded. */
  modelGate: {
    group: "Model for this chat",
    /** [0.5.0 B3] The card's sentence: which model this chat uses. */
    uses: (name: string) => `This chat uses ${name}.`,
    /** [0.5.0 B3] The card's main button: loads the chat's own model. */
    loadIt: "Load it",
    loadHint: (name: string) =>
      `Loads ${name} for this chat. The model that is loaded now is unloaded to make room.`,
    /** [0.5.0 B3] The tooltip of Load it when no other model is loaded or loading. */
    loadHintFree: (name: string) => `Loads ${name} for this chat.`,
    /** [0.5.0 B3] The card's link: switch this chat to the model that is loaded. */
    useInstead: (name: string) => `Use ${name} instead`,
    continueHint: (name: string) => `Switches this chat to ${name} from now on. Nothing is loaded.`,
    /** [0.6.0 B6] Shown in the card after Load it is pressed while the model loads. */
    loadingTitle: (name: string) => `Loading ${name}`,
    loadingPct: (pct: number) => `${pct}%`,
    /** The card's heading after the chat's own model failed to load; the reason goes under it. */
    failed: (name: string) => `${name} did not load`,
    tryAgain: "Try again",
    settings: "Model settings…",
  },
  /** [0.6.0 B6] One short line beside the dots saying what the model is doing, and time left under the box. */
  wait: {
    loading: "Loading the model",
    left: (s: number) => {
      if (s < 60) return `About ${s} seconds left`;
      const m = Math.round(s / 60);
      return m === 1 ? "About 1 minute left" : `About ${m} minutes left`;
    },
    reading: "Reading your message",
    toolOne: "Reading what the tool found",
    toolMany: (n: number) => `Reading the results of ${n} tools`,
    thinking: "Thinking",
  },
  /** [0.5.0 B3] The box's placeholder while the card above it shows: the card says which model
   *  and has Load it. */
  loadToContinue: "Load a model to continue.",
  /** [0.4.0 A3] The visible word on the Regenerate button. */
  regenerate: "Regenerate",
  /** [0.5.0 A3.2] The visible word on the Continue button under the newest reply that was cut off
   *  part-way (and on the chat's own step-limit notice): it asks the model for the rest. */
  continue: "Continue",
  /** [0.4.0 A3] What the memory errors offer besides Model settings. */
  tooLong: {
    summarise: "Summarise and continue in a new chat",
    summarising: "Summarising…",
    summariseHint:
      "Writes a summary of this chat and starts a new chat with it, your pinned instructions and the task.",
    newChat: "Start a new chat",
    editPins: "Edit pinned instructions",
    chooseTools: "Choose tools",
  },
  /** [0.4.0 A3] The first line of a chat made by "Summarise and continue in a new chat" (the
   *  title is the old chat's, hidden characters shown). The app stores the same sentence for the
   *  chat's search (`carry_over.rs`, tested word for word). */
  carriedNote: (title: string) =>
    `This chat carries on from “${title}”. The earlier messages were summarised.`,
  fork: "Branch to new chat",
  forkTip: "Start a new chat branched from this reply",
} as const;

/** [0.5.0 A7] The line above the message box while a model's server has turned down the tools of
 *  the connected servers (the app remembers it until it quits, so each reply does not ask again),
 *  and its button, which makes the next reply ask with them once more. */
export const TOOLS_REFUSED = {
  line: "This model's server turned down the tools from your connected servers, so they are off for this model until you quit or try again.",
  again: "Try tools again",
} as const;

/** [0.4.0 A2] The kinds of tool a card has an icon for. The first 15 are exactly the `group`
 *  values of src-tauri/src/tool_catalog.rs; a tool from an MCP server is "mcp". */
export type ToolKind =
  | "files"
  | "terminal"
  | "git"
  | "skills"
  | "subagents"
  | "coding_apps"
  | "toolfinder"
  | "browser"
  | "computer"
  | "outputs"
  | "artifacts"
  | "search"
  | "library"
  | "media"
  | "task"
  | "reverse"
  | "mcp"
  | "other";

/** [0.4.0 A2] A built-in tool's name on its card, in one imperative form ("Run a command", as
 *  the approval cards' titles are), with its kind. src/lib/toolNames.test.ts keeps this in step
 *  with the app's tool catalog: a tool added there needs a name here. */
export const TOOL_NAMES: Readonly<Record<string, { kind: ToolKind; name: string }>> = {
  list_dir: { kind: "files", name: "List a folder" },
  read_file: { kind: "files", name: "Read a file" },
  search_files: { kind: "files", name: "Search in files" },
  write_file: { kind: "files", name: "Write a file" },
  edit_file: { kind: "files", name: "Edit a file" },
  delete_file: { kind: "files", name: "Delete a file" },
  make_folder: { kind: "files", name: "Make a folder" },
  move_path: { kind: "files", name: "Move or rename" },
  delete_folder: { kind: "files", name: "Delete a folder" },
  run_command: { kind: "terminal", name: "Run a command" },
  git_status: { kind: "git", name: "Check git status" },
  git_diff: { kind: "git", name: "Compare git changes" },
  git_log: { kind: "git", name: "Read git history" },
  git_commit: { kind: "git", name: "Make a git commit" },
  git_clone: { kind: "git", name: "Clone a git repository" },
  git_pull: { kind: "git", name: "Pull git changes" },
  git_push: { kind: "git", name: "Push git changes" },
  load_skill: { kind: "skills", name: "Load a skill" },
  read_skill_file: { kind: "skills", name: "Read a skill's file" },
  run_subagent: { kind: "subagents", name: "Hand a task to a helper" },
  ask_claude_code: { kind: "coding_apps", name: "Ask Claude Code" },
  ask_codex: { kind: "coding_apps", name: "Ask Codex" },
  find_tools: { kind: "toolfinder", name: "Look for a tool" },
  call_tool: { kind: "toolfinder", name: "Use a tool" },
  browser_navigate: { kind: "browser", name: "Open a web page" },
  browser_snapshot: { kind: "browser", name: "Look at the page" },
  browser_find: { kind: "browser", name: "Find on the page" },
  browser_read_text: { kind: "browser", name: "Read the page's text" },
  browser_click: { kind: "browser", name: "Click on the page" },
  browser_type: { kind: "browser", name: "Type on the page" },
  browser_fill_form: { kind: "browser", name: "Fill in a form" },
  browser_press_key: { kind: "browser", name: "Press a key on the page" },
  browser_screenshot: { kind: "browser", name: "Take a picture of the page" },
  browser_back: { kind: "browser", name: "Go back a page" },
  browser_capture_site: { kind: "browser", name: "Save a copy of a site" },
  computer_screenshot: { kind: "computer", name: "Take a screenshot" },
  computer_click: { kind: "computer", name: "Click on the screen" },
  computer_move: { kind: "computer", name: "Move the pointer" },
  computer_drag: { kind: "computer", name: "Drag on the screen" },
  computer_scroll: { kind: "computer", name: "Scroll the screen" },
  computer_type: { kind: "computer", name: "Type on the keyboard" },
  computer_key: { kind: "computer", name: "Press a key" },
  read_output: { kind: "outputs", name: "Read saved output" },
  create_artifact: { kind: "artifacts", name: "Create an artifact" },
  update_artifact: { kind: "artifacts", name: "Update an artifact" },
  read_artifact: { kind: "artifacts", name: "Read an artifact" },
  list_artifacts: { kind: "artifacts", name: "List the artifacts" },
  web_search: { kind: "search", name: "Search the web" },
  read_source: { kind: "search", name: "Read a search result" },
  search_library: { kind: "library", name: "Search your library" },
  read_passage: { kind: "library", name: "Read more of a passage" },
  make_picture: { kind: "media", name: "Make a picture" },
  make_clip: { kind: "media", name: "Make a video clip" },
  make_voice_clip: { kind: "media", name: "Make a voice clip" },
  update_task: { kind: "task", name: "Update the task" },
  open_binary: { kind: "reverse", name: "Open a program file" },
  close_binary: { kind: "reverse", name: "Close the program file" },
  binary_session: { kind: "reverse", name: "Check the open program file" },
  binary_overview: { kind: "reverse", name: "Get an overview of the program file" },
  list_procedures: { kind: "reverse", name: "List the functions" },
  search_procedures: { kind: "reverse", name: "Search the functions" },
  procedure_pseudo_code: { kind: "reverse", name: "Read a function as code" },
  procedure_assembly: { kind: "reverse", name: "Read a function's machine code" },
  procedure_info: { kind: "reverse", name: "Look up a function" },
  procedure_callers: { kind: "reverse", name: "Find what calls a function" },
  procedure_callees: { kind: "reverse", name: "Find what a function calls" },
  procedure_references: { kind: "reverse", name: "Find uses of a function" },
  list_strings: { kind: "reverse", name: "List the text strings" },
  search_strings: { kind: "reverse", name: "Search the text strings" },
  list_names: { kind: "reverse", name: "List the names" },
  list_segments: { kind: "reverse", name: "List the sections" },
  xrefs: { kind: "reverse", name: "Find cross-references" },
  find_xrefs_to_name: { kind: "reverse", name: "Find uses of a name" },
  get_call_graph: { kind: "reverse", name: "Map the calls" },
  analyze_function: { kind: "reverse", name: "Analyse a function" },
  batch_decompile: { kind: "reverse", name: "Read several functions as code" },
  trace_call_path: { kind: "reverse", name: "Trace a call path" },
  trace_feature: { kind: "reverse", name: "Trace a feature" },
  inspect_analysis_view: { kind: "reverse", name: "Look at an analysis view" },
  inspect_pe_imports: { kind: "reverse", name: "Inspect a program's imports" },
  inspect_pe_resources: { kind: "reverse", name: "Inspect a program's resources" },
  inspect_pe_certificates: { kind: "reverse", name: "Inspect a program's certificates" },
  inspect_native_exports: { kind: "reverse", name: "Inspect a program's exports" },
  inspect_binary_hardening: { kind: "reverse", name: "Check a program's protections" },
  inspect_go_binary: { kind: "reverse", name: "Inspect a Go program" },
  inspect_rust_binary: { kind: "reverse", name: "Inspect a Rust program" },
  inspect_managed_artifact: { kind: "reverse", name: "Inspect a .NET or Java file" },
  inspect_managed_members: { kind: "reverse", name: "List what is in a .NET or Java file" },
  inspect_python_pyc: { kind: "reverse", name: "Inspect compiled Python" },
  inspect_desktop_application: { kind: "reverse", name: "Inspect a desktop app" },
  inspect_electron_fuses: { kind: "reverse", name: "Check an Electron app's switches" },
  analyze_javascript_application: { kind: "reverse", name: "Analyse a JavaScript app" },
};

/**
 * [0.4.0 A2] How a tool call's card names itself. A built-in tool has its plain name and kind;
 * a tool from an MCP server has the server's own title when it gave one; anything else keeps the
 * raw name, as the card always showed it. The names are the model's text: own entries only.
 */
export function toolLook(name: string, title?: string): { kind: ToolKind; name: string } {
  if (Object.hasOwn(TOOL_NAMES, name)) {
    const known = TOOL_NAMES[name];
    if (known) return known;
  }
  if (title !== undefined && title !== "") return { kind: "mcp", name: title };
  return { kind: name.includes("__") ? "mcp" : "other", name };
}

/** The most characters of a failure's reason the closed card shows. */
const FAILURE_REASON_CHARS = 160;

/** [0.4.0 A2] The words on a tool card that are not its name. */
export const TOOL_CARD = {
  /** Above the raw name, in the opened card. */
  rawName: "Tool name",
  /**
   * Why a call failed, in one line for the closed card: the first line of its result that says
   * something (an empty line and the app's "[Shortened: ...]" and "[output beyond ...]" lines do
   * not). A command that stopped with an exit code says so, with the last line it printed.
   * `null` when there is nothing to say.
   */
  failureReason(text: string): string | null {
    const lines = text
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l !== "" && !l.startsWith("[Shortened:") && !l.startsWith("[output beyond"));
    const first = lines[0];
    if (first === undefined) return null;
    const exit = /^Exit code (-?\d+)/u.exec(first);
    let reason = first;
    if (exit) {
      const last = lines.length > 1 ? lines[lines.length - 1] : undefined;
      reason = `Stopped with exit code ${exit[1]}${last ? `: ${last}` : ""}`;
    }
    reason = reason.replace(/\s+/gu, " ");
    return reason.length > FAILURE_REASON_CHARS ? `${reason.slice(0, FAILURE_REASON_CHARS - 1).trimEnd()}…` : reason;
  },
  /** The reply's speed, as the tooltip of the small gauge under it. */
  speedTip: (tokensPerSecond: number) =>
    `Speed: ${wordsPerSecond(tokensPerSecond)} (${tokensPerSecond.toFixed(1)} tokens/s)`,
} as const;

/** [0.4.0 A2] The approval card's two answers that last for the chat, each with a line under it
 *  saying what it covers and for how long. The lines are not inside the buttons. */
export const APPROVAL_CHOICES = {
  tool: {
    label: "Allow this tool in this chat",
    help: "It won't ask again for the same kind of action here. This lasts until you close the app.",
  },
  everything: {
    label: "Allow everything in this chat",
    help: "Turns on Allow all for this chat. It still asks before deleting files, sending things in your name and other risky actions.",
  },
} as const;


/** [0.5.0 B20.3] The shortcut sheet's group headings (the fifth, In Studio's viewer, is
 *  STUDIO_VIEWER_KEYS.title) and the rows the sheet gained: what Enter does in Studio's box,
 *  what Ctrl or ⌘ with Enter does in Voice's, and what Esc does in Talk. The keys themselves are
 *  written by shortcutKeys() (src/lib/shortcut.ts), so no word here holds one. */
export const SHORTCUT_WORDS = {
  groups: { anywhere: "Anywhere", chat: "Chat", studio: "Studio", voice: "Voice and Talk" },
  studioCreate: "Create a picture or video",
  voiceClip: "Make the clip",
  talkEnd: "End Talk",
} as const;

// [1.1.0 V7] The chat's Esc, as the sheet's two rows: with the focus in the chat it stops the reply,
// and with the focus in the panel beside the chat it closes the panel (App.tsx, Workbench.tsx). The
// sheet writes the key itself (shortcutKeys()).
export const SHORTCUT_ESC = {
  stopReply: "Stop the reply and any running tool, with the focus in the chat",
  closePanel: "Close the panel, with the focus in it",
} as const;

// 0.5.0 (E1.2): Settings → General → Text size, and the zoom keys in the Shortcuts dialog. E1.1
// wrote `keys`, the words of the sheet's three rows; E1.2 adds the Settings words to this block.
// The sheet writes the keys themselves with shortcutKeys() (src/lib/shortcut.ts), so none of
// these holds one.
export const TEXT_SIZE = {
  label: "Text size",
  choice: (pct: number) => `${pct}%`,
  keys: {
    bigger: "Make text bigger",
    smaller: "Make text smaller",
    normal: "Normal text size",
  },
} as const;

/** [0.5.0 B13.1, 0.6.5 B13.4] Group headings and pin labels in the sidebar chat list. */
export const CHAT_GROUP_WORDS = {
  pinned: "Pinned",
  pin: (title: string) => `Pin ${title}`,
  unpin: (title: string) => `Unpin ${title}`,
  pinnedLabel: "Pinned",
  earlierThisMonth: "Earlier this month",
  month: (name: string, year?: number) => (year !== undefined ? `${name} ${year}` : name),
} as const;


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
  // [0.5.0 C2.6]
  backup: "Back up my data…",
  backupTitle: "Back up your data",
  backupHint: "One file with your chats, the files attached to them and your voices.",
  backupNote: "This file holds your chats and voices without a password. Keep it somewhere private.",
  backupLeavesOut:
    "Downloaded models, audiobook recordings, imported skills and saved keys (in your system's keychain) are not in the backup. You may need to add keys again after restoring.",
  includeGallery: (size: string | null) =>
    size ? `Include Studio pictures and videos (${size})` : "Include Studio pictures and videos",
  save: "Save backup…",
  backingUp: (pct: number) => `Backing up… ${pct}%`,
  backedUp: (path: string, size: string) => `Saved backup (${size}) to ${path}.`,
  missing: (n: number) =>
    n === 1
      ? "1 file is not in the backup: it was missing, damaged or over 4 GB."
      : `${n} files are not in the backup: they were missing, damaged or over 4 GB.`,
  restore: "Restore from a backup…",
  restoreTitle: "Restore from a backup",
  restoreSummary: (date: string, version: string, chats: number, voices: number) =>
    `Backup from ${date} (version ${version}): ${chats === 1 ? "1 chat" : `${chats} chats`}, ${voices === 1 ? "1 voice" : `${voices} voices`}.`,
  withGallery: "Studio pictures and videos are included.",
  restoreAsk:
    "Restore this backup? Your chats, voices and Studio history are replaced by the ones in the backup, and the app restarts. Instructions for every chat and most settings stay as they are. A copy of what you have now is kept next to it.",
  restoreSafety:
    "For safety, tool servers that differ from yours come back turned off and without saved keys, pages made in chats wait until you allow their scripts, and the model only gets folders already approved on this computer. Only restore a backup you made yourself.",
  restoreButton: "Restore and restart",
  restoreTooNew:
    "This backup was made by a newer version of harnessUI. Update harnessUI first, then restore it.",
  restoreBroken: "This file is not a valid harnessUI backup or it is damaged.",
  restoreBusy: "Wait until the reply, Studio, Voice and downloads have finished, then restore.",
  preparing: (pct: number) => `Getting the backup ready… ${pct}%`,
  backupBusy: "A backup or restore is already running.",
  restoreSpace: (size: string) =>
    `There isn't enough free space to restore this backup. It needs ${size}.`,
  chooseAgain: "Choose the backup again.",
  voiceFolderMissing: "The Voice folder's drive isn't connected. Connect it, then restore.",
} as const;

/** [0.6.0 C17] "How it answers" in a local model's settings. */
export const ANSWER_STYLE = {
  heading: "How it answers",
  sliderLabel: "Answer style",
  precise: "Precise",
  creative: "Creative",
  avoidRepeating: "Avoid repeating",
  avoidRepeatingHint: "Nudges the model away from repeating the same words or phrases.",
  reset: "Reset",
  fromMaker: (v: number) => `Recommended by the model's maker: ${v}`,
  fromModel: (v: number) => `Model's own default: ${v}`,
  fromProfile: (v: number) => `Set by Model check: ${v}`,
  notSet: "Not set: the model's own default is used.",
  yourChoice: (v: number) => `Your choice: ${v}`,
} as const;

/** [0.6.0 C18] The chat header's Thinking menu and how long a reply thought. */
export const THINKING_HEADER = {
  button: (level: string) => `Thinking: ${level}`,
  off: "Off",
  low: "Low",
  short: "Short",
  medium: "Medium",
  long: "Long",
  modelSetting: "Model's setting",
  thinking: "Thinking",
  thoughtFor: (ms: number | null | undefined): string => {
    if (ms === null || ms === undefined || ms < 0) return "Thinking";
    if (ms < 1000) return "Thought for a moment";
    const totalSec = Math.round(ms / 1000);
    if (totalSec < 60) return totalSec === 1 ? "Thought for 1 second" : `Thought for ${totalSec} seconds`;
    const min = Math.floor(totalSec / 60);
    const sec = totalSec % 60;
    return sec === 0 ? `Thought for ${min} min` : `Thought for ${min} min ${sec} s`;
  },
} as const;

/** [0.6.0 C16] Editing a selected part of an artifact from its source view. */
export const ARTIFACT_EDIT = {
  save: "Save as new version",
  discard: "Discard changes",
  keysHint: "Tab indents. Press Escape, then Tab, to leave the box.",
  barLabel: "Change selected text",
  changeThis: "Change this…",
  changePlaceholder: "What should change?",
  send: "Send",
  cancel: "Cancel",
  shorter: "Shorter",
  simpler: "Simpler",
  fixMistakes: "Fix mistakes",
  translateTo: "Translate to…",
  translatePlaceholder: "Another language",
  unsaved: "Save or discard your edits first.",
  noTools: "This model can't change artifacts.",
  tooLong: "Select less text to change it this way.",
  busy: "Wait for the reply to finish.",
  message: {
    header: (title: string, id: number) => `In artifact "${title}" (id ${id}), change only this selected part:`,
    lineNotUnique: (n: number) =>
      `(It starts on line ${n}. The same text appears elsewhere too, so put a little of the text around it in old_text.)`,
    useUpdateArtifact: "Use update_artifact with old_text so only this part changes.",
    instruction: {
      shorter: "Make this part shorter while keeping its meaning.",
      simpler: "Rewrite this part in simpler, clearer words.",
      fixMistakes: "Fix any spelling, grammar, or other mistakes in this part.",
      translate: (language: string) => `Translate this part into ${language}.`,
    },
  },
} as const;


export const CHAT_FORMAT = {
  label: "Chat format",
  automatic: "Automatic",
  hint: "Only needed if a model's own template is broken. Changing it may stop tools from working.",
} as const;

// [0.6.5 B14] Composer "+" menu, "/" list, and empty-chat links.
export const COMPOSER_ACTION_WORDS = {
  addLabel: "Add to this message",
  addWord: "Add",
  attach: "Attach files…",
  attachHint: "Pictures, PDFs or text files",
  folder: "Add a folder…",
  folderHint: "Let this chat read and edit files in a folder",
  skill: "Use a skill",
  skillHint: "Insert a skill instruction",
  skillsOff: "Skills are off in this chat.",
  openTools: "Open Tools…",
  noSkills: "No enabled skills.",
  tools: "Tools…",
  toolsHint: "Turn tools and folders on or off for this chat",
  instructions: "Instructions for this chat…",
  instructionsHint: "Set a system prompt for this chat",
  whatCanItDo: "What can this chat do?",
  shortcuts: "Keyboard shortcuts",
  placeholderNoFolder: "Ask anything, type / for actions, or @ to mention a file",
  slashLabel: "Actions and prompts",
  groupActions: "Actions",
  groupSkills: "Skills",
  groupSavedPrompts: "Saved prompts",
  groupMcpFrom: (server: string) => `From ${server}`,
  noMatches: "Nothing matches.",
  mcpResourcesGroup: "From MCP servers",
  defaultMcpMessage: "Please use the attached prompt.",
} as const;

// [0.6.5 C5] Saved prompts and MCP prompts/resources.
export const SAVED_PROMPT_WORDS = {
  tab: "Saved prompts",
  heading: "Saved prompts",
  lead: "Reusable starting messages you pick from / in any chat. Unlike pinned instructions — which stay in the background of every reply — a saved prompt puts text in the message box for you to edit and send.",
  add: "New prompt",
  restoreStarters: "Put the starters back",
  edit: "Edit",
  duplicate: "Duplicate",
  delete: "Delete",
  deleteConfirm: (name: string) => `Delete "${name}"?`,
  startsNewChat: "Starts a new chat",
  startsNewChatWith: (model: string) => `Starts a new chat with ${model}`,
  empty: "No saved prompts yet.",
  nameLabel: "Name",
  textLabel: "Prompt text",
  textHint: "Use {blank} for a word to fill in each time (up to 5). Write {{ or }} for literal braces.",
  personaHeading: "Start a new chat (optional)",
  personaHint: "Leave these blank to insert into your current chat. Pick a model or write instructions to start a new chat instead.",
  modelLabel: "Model",
  modelNone: "Current chat's model",
  instructionsLabel: "Instructions for the new chat",
  toolsLabel: "Tools for the new chat",
  toolsHint: "Optional. Does not change the tools other new chats start with.",
  save: "Save",
  cancel: "Cancel",
  fillSubmit: "Insert",
  fillStartChat: "Start chat",
  mcpFromOutside: (server: string) => `From ${server}, outside text`,
  mcpPreviewNote: "Exactly the text shown here will be attached as outside text.",
  mcpTruncated: "This text was cut at 64 KB.",
  mcpAttach: "Attach",
  mcpArgsPreview: "Preview",
  badBrace: "An opening brace { needs a matching } with 1 to 30 letters, digits or spaces. Write {{ for a literal brace.",
  tooManyBlanks: "A saved prompt can have at most 5 blanks.",
  tooLongForModel: "That attached item is too long for this model's memory.",
} as const;

// [1.1.0 V6] Deleting a saved prompt, and personas in the "+" menu and when they start.
export const PERSONA_WORDS = {
  /** Under the title of the question before a prompt is deleted (SAVED_PROMPT_WORDS.deleteConfirm). */
  deleteBody: "It is removed from your saved prompts. This cannot be undone.",
  /** The "+" menu's list of personas, and the line in it when there is none. */
  menu: "Start a persona",
  none: "No personas yet. Make one in Settings, Saved prompts.",
  /** A persona's chat starts also when its model is gone or cannot be opened; then it says so. With
   *  a gone one it names the `model` its chat has instead, null for none, and `where` that runs when
   *  not on this computer. Another chat may be on screen by then, so "its new chat". */
  modelGone: (name: string, model: string | null, where: "network" | "cloud" | null = null) => {
    const runs = { network: ", which runs on your network", cloud: ", which runs in the cloud" };
    const now = model === null ? "has no model yet" : `uses ${model}${where ? runs[where] : ""}`;
    return `The model of “${name}” is no longer available, so its new chat ${now}.`;
  },
  modelGoneNext: "Edit the saved prompt to pick another model.",
  modelNoneNext: "Pick a model in the new chat, or edit the saved prompt.",
  modelCantOpen: (name: string) => `This version can't open the model of “${name}” yet.`,
  modelCantOpenNext: "Pick another model for this chat, or edit the saved prompt.",
} as const;

// [0.6.5 C3] Projects.
export const PROJECT_WORDS = {
  newProject: "New project",
  projects: "Projects",
  editProject: "Edit project…",
  deleteProject: "Delete project…",
  moveToProject: "Move to project…",
  removeFromProject: "Remove from project",
  newChatIn: (name: string) => `New chat in ${name}`,
  showAll: (n: number) => `Show all (${n})`,
  showLess: "Show less",
  fromProject: "From the project",
  projectHeading: (name: string) => `From the project "${name}"`,
  projectTag: (name: string) => `Project: ${name}`,
  scopeChat: "This chat",
  scopeProject: "This project",
  scopeEveryChat: "Every chat",
  newChatsOnlyNote: "Changes to the default model or tools affect new chats in this project only.",
  deleteConfirmTitle: (name: string) => `Delete "${name}"?`,
  deleteConfirmBody: "Its chats stay in your chat list. Its project pins and folder approval are removed.",
  moveFolderConfirmTitle: (name: string) => `Move chat to "${name}"?`,
  moveFolderConfirmBody: (folder: string) =>
    `This chat will receive the project's pinned instructions and access to ${folder}.`,
  tooManyPins: "This chat would have more than 20 pinned instructions in that project. Remove some pins first.",
  nameLabel: "Name",
  folderLabel: "Folder",
  chooseFolder: "Choose folder…",
  removeFolder: "Remove folder",
  noFolder: "None",
  modelLabel: "Default model",
  modelNone: "No default model",
  toolsLabel: "Tools for new chats",
  pinsLabel: "Pinned instructions",
  libraryLabel: "Library",
  libraryShared: "Use Your library (shared across chats)",
  libraryOwn: "Own library for this project",
  libraryOwnHint: "Chats in this project search only the folders added here. Switching back removes the project's index; your files are never touched.",
  save: "Save",
  create: "Create project",
  cancel: "Cancel",
} as const;

// [0.5.0 C1] Settings → Library and Project library folder list.
export const LIBRARY_WORDS = {
  navName: "Library",
  intro:
    "Choose folders of your own documents. The model can then find the passages that answer your question by what they mean.",
  privacy:
    "Your files are read on this computer. A chat that uses a cloud model sends it the passages it finds.",
  kinds: "Reads PDFs with text, Word files (.docx), Markdown and plain text.",
  where:
    "The index lives in the app's database on this computer and holds passages from your files. Deleting it never changes your files.",
  addFolder: "Add a folder…",
  remove: "Remove",
  removeAsk: (name: string) =>
    `Stop using ${name} in the library? Its passages leave the index; the files stay where they are.`,
  ready: (n: number) => (n === 1 ? "1 file ready" : `${n} files ready`),
  folderMissing: "Not found right now. Its passages are kept until it is back.",
  noOffer: "Searching by meaning needs a library model, and none is offered yet.",
  needsModel: "Searching by meaning needs the library model.",
  getModel: (size: string) => `Get the library model (${size})`,
  gettingModel: (pct: number) => `Getting the library model… ${pct}%`,
  cannotStart: (waiting: number) =>
    `The library model could not start, so ${waiting === 1 ? "1 file is" : `${waiting} files are`} still waiting to be read. It is tried again at the next check.`,
  devModel: "Test library model (development build)",
  reading: (done: number, total: number) => `Reading your files: ${done} of ${total}`,
  waitingForReply: "Paused while a reply is being written",
  paused: "Paused",
  pause: "Pause",
  resume: "Resume",
  upToDate: (n: number, when: string) => `${n === 1 ? "1 file" : `${n} files`} ready · checked ${when}`,
  rescan: "Check for changes now",
  skipped: (n: number) => (n === 1 ? "1 file skipped" : `${n} files skipped`),
  showWhich: "Show which",
  hideSkipped: "Hide",
  reason: {
    scanned: "No text found: it may be a scan",
    too_big: "Too large to read",
    locked: "Protected by a password",
    unreadable: "Could not be read",
    full: "The library is full (100,000 passages)",
    online_only: "Kept online only. It is read once it is downloaded to this computer.",
    failed: "The library model could not read it; it is tried again at the next check",
  },
  deleteIndex: "Delete the index",
  deleteIndexAsk:
    "Delete the whole index? Your folders stay listed and are read again. Your files are not touched.",
  refused: {
    broad: "Choose a folder inside your home folder, not a whole drive or the home folder itself.",
    own: "That folder holds the app's own files or saved keys. Choose another one.",
    overlap: "That folder overlaps one already in the library.",
  },
  rerankOffer: (size: string) => `Rank the passages found with a second small model (${size})`,
  rerankReady: "Passages found are ranked by the second model.",
  removeModel: "Remove model",
  confirm: "Confirm",
  cancel: "Cancel",
  emptyFolders: "No folders added yet.",
} as const;

// [0.5.0 C1] Chat-side library citations, Sources tab, Tools panel, and approval card.
export const LIBRARY_SOURCE_WORDS = {
  openFile: "Open file",
  showInFolder: "Show in folder",
  page: (n: number) => `p. ${n}`,
  found: (n: number) =>
    n === 0 ? "No passage in your library matches" : n === 1 ? "Found 1 passage" : `Found ${n} passages`,
  cloudLine: "This chat uses a cloud model, so the passages found are sent to it.",
  toolsNote: "Finds passages in the folders you chose in Settings → Library.",
  folderLabel: "Folder",
  pageLabel: "Page",
  passageHeading: "Passage given to the model",
} as const;

// [0.5.0 D3.2] Idle unload of the local chat model.
export const IDLE_UNLOAD_WORDS = {
  label: "Unload when not in use",
  help: "Hands the graphics card back to Studio, Voice and games when you have not chatted for a while. When you next send a message, the model loads before it answers, a wait of a few seconds. An open Talk or settings window for this model counts as use.",
  never: "Never",
  afterMinutes: (n: number) => `After ${n} minutes`,
  headerIdle: (n: number) => `Unloaded: not used for ${n} minutes`,
  headerIdleShort: (n: number) => `Unloaded · ${n} min`,
  composerIdleHint: "Send loads the model again before it answers, which takes a few seconds.",
} as const;

// 0.5.0 (E3.6, E3.9): confined terminal commands
export const CONFINE = {
  switchLabel: "Run terminal commands unconfined",
  switchHelp:
    "When this is off, a command can change files only in this chat's folders and the temporary folders, and goes online only when you allow it for that command. When it is on, commands can change any of your files and use the internet. Turn it on only for a tool that does not work confined.",
  readsNote:
    "Confined commands can still read your files. Commands with internet can't read your SSH, GPG and cloud credential folders.",
  notOnThisSystem:
    "On this system terminal commands are not confined: they can change any of your files and use the internet.",
  badge: "Unconfined",
  badgeTitle: "Terminal commands can change any of your files and go online without asking.",
  cardNote: "This command wants to go online. The permission is for this one command.",
  allowWithInternet: "Allow once with internet",
  allowNoInternet: "Allow once (no internet)",
} as const;

// 0.5.0 (E5.5): the Run scripts note
export const RUN_SCRIPTS = {
  /** The proxy runs and this system's web views use it. */
  sealed:
    "The model wrote this page after reading files, web pages or tool results in this chat, so its scripts are off. Scripts in a preview stay inside the app: the window has no way to reach the internet, so they cannot send anything out. Run the scripts if you trust what the model read.",
  /** macOS 13, or a run where the app could not open its local port. */
  open:
    "The model wrote this page after reading files, web pages or tool results in this chat, so its scripts are off. A script in a preview cannot load anything or read your files, but it can connect to a server, and the server's name can carry a little data out. Run the scripts if you trust what the model read.",
} as const;

// 0.5.0 (E9.5): Settings → Computer use → Test the clicks
export const CLICK_TEST = {
  button: "Test the clicks",
  help: "Shows the model five pictures with a red ring and asks it to click the centre. Only the pictures go to the model: the mouse does not move and nothing is clicked.",
  askRemote: (service: string) =>
    `The five test pictures will be sent to ${service}. They show a red ring on a plain background, nothing from your screen.`,
  send: "Send",
  cancel: "Cancel",
  round: (n: number) => `Round ${n} of 5`,
  noAnswer: "The model did not answer with a click.",
  result: (hits: number, grid: string) => `${hits} of 5 rings hit using ${grid}.`,
  better: (grid: string) => `With ${grid} it would hit more.`,
  use: (model: string) => `Use this grid for ${model}`,
} as const;

const COMPARE_NUMBER_WORDS: Record<number, string> = {
  2: "two",
  3: "three",
  4: "four",
  5: "five",
  6: "six",
  7: "seven",
  8: "eight",
  9: "nine",
};

/** [0.5.0 B20.4] Models → Compare: what it is for. */
export const COMPARE_WORDS = {
  purpose: (limit: number) =>
    `Put up to ${COMPARE_NUMBER_WORDS[limit] ?? limit} models side by side to see which fits this computer best.`,
} as const;

/** [0.5.0 B7] Collapsed row for two or more consecutive tool calls. */
export const TOOL_GROUP = {
  used: (n: number) => `Used ${n} tools`,
  using: (n: number) => `Using ${n} tools…`,
  failed: (n: number) => `${n} failed`,
  waiting: (n: number) => `${n} waiting for you`,
  /** The row's accessible name: "Used 5 tools, 1 failed, 1 waiting for you". */
  name: (head: string, parts: string[]) => [head, ...parts].join(", "),
} as const;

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

/** [0.7.0 B10] Unified welcome / empty-chat page copy. */
export const EMPTY = {
  greeting: "What should harnessUI work on?",
  lead: "Start a new chat or pick one from the list. The model runs on this computer.",
  needsFolder: "Needs a folder",
  moreBelow: "More below",
  promiseAsks: "It asks before it changes anything, unless you choose Allow all or Full access.",
  promiseOffline: "Works offline, no account",
} as const;

/** [0.7.0 B10] Starter chips shown under the message box on the welcome / empty-chat page. */
export const STARTERS = [
  {
    id: "understand-project",
    title: "Understand a project",
    text: "Look through my project folder and explain what it does and how it is organised.",
    caption: EMPTY.needsFolder,
    needsFolder: true,
  },
  {
    id: "run-and-fix",
    title: "Run and fix",
    text: "Run the tests in my project folder and fix whatever fails.",
    caption: EMPTY.needsFolder,
    needsFolder: true,
  },
  {
    id: "research-web",
    title: "Research on the web",
    text: "Search the web for the latest on this topic and summarise it with sources: ",
    caption: "You add the topic",
    needsFolder: false,
  },
  {
    id: "summarise-doc",
    title: "Summarise a document",
    text: "Summarise the document I attach in ten short points.",
    caption: "You attach the file",
    needsFolder: false,
  },
] as const;

/** [0.7.0 C10] Compare answers side by side from two or three models. */
export const COMPARE_ANSWERS = {
  button: "Compare",
  buttonTip: "Ask two or three models the same question side by side.",
  title: "Compare answers",
  lead: "Pick two or three models to answer this message side by side. Tools stay off while comparing.",
  pickModels: "Models to compare (2 or 3)",
  blindLabel: "Hide model names until I pick",
  blindHint: "Answers are labelled Model A, Model B, Model C until you reveal or choose one.",
  blindName: (index: number) => `Model ${String.fromCharCode(65 + index)}`,
  run: "Compare answers",
  running: "Answering…",
  stop: "Stop",
  reveal: "Reveal model names",
  useThis: "Use this answer",
  using: "Using this answer",
  whatsDifferent: "What's different?",
  whatsDifferentLoading: "Comparing the answers…",
  whatsDifferentTitle: "What's different",
  noModels: "Add another local model or endpoint to compare two models side by side.",
  alreadyQueued: "Waiting its turn…",
  failed: "This model could not answer.",
  compareModelsTab: "Compare models",
} as const;

// [1.1.0 V7] A Compare answer's reasoning, folded above the answer. Its line says "Thinking…" while
// only the reasoning has come, and THINKING_HEADER.thinking ("Thinking") once the answer's words have.
export const COMPARE_REASONING = {
  thinkingNow: "Thinking…",
} as const;

/** [0.7.0 C14] Scheduled tasks (while harnessUI is open). */
export const SCHEDULES = {
  menuItem: "Repeat on a schedule…",
  title: "Scheduled tasks",
  dialogTitle: "Repeat on a schedule",
  dialogEditTitle: "Edit schedule",
  badge: "Scheduled",
  onlyWhileOpen: "Scheduled tasks run while harnessUI is open. If your computer was asleep or the app was closed, the run is marked missed instead of running late.",
  readOnlyNote: "Scheduled tasks can read local files and search without asking. Any action that changes files, runs a write command, or reaches the internet waits for your approval.",
  nameLabel: "Task name",
  namePlaceholder: "Morning repo check",
  promptLabel: "Prompt to send",
  whenLabel: "When",
  kinds: {
    daily: "Every day",
    weekdays: "Weekdays (Mon–Fri)",
    weekly: "Once a week",
  },
  weekdays: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] as const,
  timeLabel: "Time",
  save: "Save schedule",
  saving: "Saving…",
  cancel: "Cancel",
  empty: "No scheduled tasks yet. Open any chat's menu and choose Repeat on a schedule.",
  runNow: "Run now",
  pause: "Pause",
  resume: "Resume",
  paused: "Paused",
  edit: "Edit",
  delete: "Delete",
  deleteTitle: "Delete this scheduled task?",
  deleteBody: "Future runs will stop. Chats this task already created stay in your history.",
  deleteConfirm: "Delete task",
  openChat: "Open chat",
  lastRun: "Last run",
  missed: (dueAt: string) => `Missed (${dueAt.replace("T", " ")})`,
  runMissedNow: "Run missed task now",
  historyTitle: "Recent runs",
  noRuns: "Has not run yet.",
  states: {
    started: "Running",
    running: "Running",
    done: "Finished",
    missed: "Missed",
    skipped: "Skipped",
    interrupted: "Interrupted",
    stopped: "Stopped",
    failed: "Failed",
  },
  /** Why a run did not happen, by the code the backend stores with it. */
  reasons: {
    busy: "another reply was running",
    closed: "harnessUI was closed or the computer was asleep",
    model_missing: "the model file is missing",
    stepCap: "the model reached the step limit",
    mistakes: "the model made too many mistakes with its tools",
    loop: "the model kept repeating the same step",
  } as Record<string, string>,
  skippedOther: "it could not start",
  approvalReason: "Started by a scheduled task — actions outside read-only access wait for your approval.",
  noModelYet: "Choose a model in this chat first before repeating it on a schedule.",
} as const;

/** How a scheduled run ended, and why when there are words for it. A run that was stopped, cut off
 *  or failed is stored as "done" with a reason. */
export function scheduleRunWords(run: { state: string; reason: string | null }): { state: string; why: string | null } {
  const { states, reasons } = SCHEDULES;
  const known = run.reason !== null && Object.hasOwn(reasons, run.reason) ? reasons[run.reason]! : null;
  if (run.state === "done" && run.reason !== null) {
    if (run.reason === "interrupted") return { state: states.interrupted, why: null };
    if (run.reason === "stopped") return { state: states.stopped, why: null };
    return { state: states.failed, why: known };
  }
  const state = Object.hasOwn(states, run.state) ? states[run.state as keyof typeof states] : run.state;
  return { state, why: known ?? (run.state === "skipped" && run.reason !== null ? SCHEDULES.skippedOther : null) };
}

/** [0.7.0 C15] Quick ask floating box and Settings -> Quick ask. */
export const QUICK_ASK = {
  title: "Quick ask",
  badge: "Quick ask",
  placeholder: "Ask a quick question…",
  includeCopied: "Include what I copied",
  /** Only the first 20,000 characters are sent (MAX_COPIED_CHARS in quickask_cmd.rs). */
  copiedChip: (chars: number) =>
    chars > 20_000
      ? `Using the first ${(20_000).toLocaleString()} of ${chars.toLocaleString()} copied characters.`
      : `Using copied text (${chars.toLocaleString()} chars).`,
  startsWith: "Starts with:",
  noModel: "No local chat model is loaded right now.",
  openApp: "Open harnessUI",
  answering: "Thinking…",
  hint: "Press Enter to ask the loaded local model. Tools stay off.",
  noTools: "Local model · tools off",
  continueInChat: "Continue in chat",
  stop: "Stop",
  send: "Send",
  copy: "Copy answer",
  copied: "Copied",
  errorFallback: "Quick ask could not answer.",
  tooLong: "Keep quick questions under 20,000 characters.",
  settingsHeading: "Global shortcut",
  settingsHelp: "Open a small floating box over any app to ask your loaded local model a quick question. Off until you set a key.",
  shortcutLabel: "Open Quick ask",
  shortcutOff: "Off (no shortcut)",
  shortcutRecord: "Set shortcut",
  shortcutRecording: "Press keys…",
  shortcutClear: "Turn off",
  shortcutNotWorking: "This shortcut does not work right now. Another app may be using it. Choose a different one.",
  defaultCopiedLabel: "Include what I copied by default",
  defaultCopiedHelp: "When turned on, opening Quick ask previews what is on your clipboard so you can ask about it immediately.",
  tryIt: "Open Quick ask now",
  conflictWithStop: "That shortcut is already used as the Stop key.",
} as const;

/** Universal Mod+P command palette copy for instant model switching, chat jumping, and settings. */
export const COMMAND_PALETTE = {
  title: "Quick actions",
  description: "Jump to a model, chat, settings page, or action",
  placeholder: "Search models, chats, settings, or actions…",
  clear: "Clear search",
  empty: "Nothing matches that search.",
  /** [1.1.0 V4] In place of `empty` while the chats are still being searched. */
  searching: "Searching your chats…",
  searchFailed: "Your chats could not be searched. Only the titles of recent ones are matched.",
  groups: {
    actions: "Actions",
    models: "Switch model",
    personas: PERSONA_WORDS.menu,
    chats: "Recent chats",
    settings: "Settings",
  },
  sources: {
    local: "On this computer",
    computer: "My computer",
    network: "Local network",
    online: "Online",
  },
  /** [1.1.0 V4] The heading over the chats a search found, in place of the recent ones. */
  foundChats: "Chats",
  /** [1.1.0 V4] The actions on the open chat. Export, Repeat and Branch have the names they have in
   *  the chat; "Archive" alone would not say what. */
  chat: {
    exportDetail: "Save it as Markdown, a web page or a PDF",
    repeatDetail: "Send a prompt by itself at a time you choose",
    branchDetail: "Go on in a new chat from the last finished reply",
    archive: "Archive this chat",
    archiveDetail: "Take it out of the chat list and keep it under Archived",
    unarchive: "Unarchive this chat",
    unarchiveDetail: "Put it back in the chat list",
  },
  active: "Current",
  hint: "Use ↑ ↓ to move, Enter to run, Esc to close",
  link: "Quick actions",
  sidebarTip: (mac: boolean) => `Quick actions (${shortcut("Mod+P", mac)})`,
} as const;



