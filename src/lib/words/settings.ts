// Plain words for shared UI controls, crash/start notices, undo, search, and Settings copy.
import { APP_NAME } from "../app";
import type { UndoReport } from "../types";
import { VOICE_NAV } from "./models";

/** [0.6.0 B15] Settings' list of pages: headings, the search box and the small-window drop-down. */
export const SETTINGS_NAV_WORDS = {
  groups: { basics: "Basics", models: "Models and devices", agent: "Agent tools", advanced: "Advanced" },
  search: "Search settings",
  noMatch: (q: string) => `Nothing in Settings matches "${q}".`,
  sectionPicker: "Settings section",
} as const;


/** The shared controls in `src/components/ui`. */
export const UI = {
  close: "Close",
} as const;

/** What the app says when part of a screen could not be drawn (0.2.1: the error boundaries,
 *  `src/components/ErrorBoundary.tsx` and `CrashNotice.tsx`). The whole window's notice first,
 *  then a panel's smaller one, which keeps the rest of the app working. */
export const CRASH = {
  title: "Something went wrong drawing this screen",
  safe: "Your saved chats, models and downloads are safe.",
  next: `Try again, or reload ${APP_NAME} if this keeps happening.`,
  /** After a Try again that failed. */
  nextAgain: `It happened again. Reload ${APP_NAME} to start this window afresh.`,
  tryAgain: "Try again",
  reload: `Reload ${APP_NAME}`,
  details: "Details",
  /** A panel's notice: "This model's page couldn't be shown." */
  panel: (what: string) => `${what} couldn't be shown.`,
  panelNext: "Something went wrong drawing it. The rest of the app still works.",
  /** A panel's notice after a Try again that failed (it then offers Reload too). */
  panelAgain: "It went wrong again. The rest of the app still works.",
  /** Studio's own way out: leaves Get models and a model's page, back at the results. */
  backToStudio: "Back to Studio",
  /** Voice's own way out: leaves Get models, back at the clips. */
  backToVoice: "Back to Voice",
  /** What each panel with its own notice is called in it. */
  where: {
    studio: "Studio",
    chat: "This chat",
    workbench: "The side panel",
    detail: "This model's page",
    sheet: "The model list",
    settings: "This page of Settings",
    voice: VOICE_NAV.name,
  },
} as const;

// 0.5.0 (E10.1): Copy details, in the crash box's Details and in the error banner. "Copied" shows
// for 1.5 seconds after the text is on the clipboard.
export const COPY_DETAILS = {
  label: "Copy details",
  done: "Copied",
} as const;

// 0.4.0 (A5): Settings -> General -> Notifications. The system notices themselves are made in
// Rust (src-tauri/src/attention.rs) and never reach the page.
export const NOTIFY_WORDS = {
  heading: "Notifications",
  label: "Tell me when something finishes",
  help: "While harnessUI is behind other windows, a small notice says when a picture, a video or a download is ready, and when something is waiting for your approval. The notice never shows your chats, prompts or file names. Nothing is sent anywhere.",
} as const;

// 0.5.0 (E8.3): Settings -> Browser, when the browser downloaded for the agent is older than the one
// this app comes with (a Mac only: that is where the download is offered). The line gives both
// version numbers; one button downloads the new one, the old one is removed once that has finished
// and no browser is running.
export const OLD_BROWSER = {
  line: (installed: string, pinned: string) =>
    `The agent's browser is out of date (version ${installed}; this app comes with ${pinned}).`,
  download: "Download the new version",
  downloading: "Downloading…",
  done: "The new browser is ready.",
} as const;

/** The terminal card's button that ends one command (0.4.0 A6). */
export const COMMAND_WORDS = {
  kill: "Stop this command",
  stopping: "Stopping…",
  killTip: "Ends only this command. The reply goes on and is told you stopped it.",
  stoppedByYou: "Stopped by you",
} as const;

/** What the search services are called: as the app names them in a failed search's first line
 *  (`ProviderKind::label` in crates/search). */
export const SEARCH_SERVICE_NAME = {
  duckduckgo: "DuckDuckGo",
  brave: "Brave Search",
  tavily: "Tavily",
  searxng: "SearXNG",
} as const;

/** Under a search card whose service turned the search away (0.4.0 A6). */
export const SEARCH_FALLBACK = {
  lead: "Try another search service:",
  button: (name: string) => `Use ${name}`,
  done: (name: string) => `Searches now go to ${name}. Ask again to search with it.`,
  none: "No other search service is set up. Add a key or a SearXNG address in Settings.",
  openSettings: "Open search settings",
  failed: "The search service could not be changed. Try again, or change it in Settings.",
} as const;

/** [0.4.0 B1] Undoing what a reply changed in files ("Undo file changes" under the reply). */
export const UNDO = {
  summary: (n: number) => (n === 1 ? "This reply changed 1 file" : `This reply changed ${n} files`),
  button: "Undo file changes",
  title: "Undo this reply's file changes?",
  intro: "These files go back to how they were before this reply:",
  created: "Made by this reply. It goes to the Trash.",
  edited: "Changed by this reply. The earlier version comes back.",
  deleted: "Deleted by this reply. It comes back.",
  noCopy: "No copy was kept, so this one can't be undone.",
  commands: "Commands this reply ran can't be undone here.",
  confirm: "Undo changes",
  keep: "Keep changes",
  undone: "File changes undone",
  /** One line after an undo: "Put back 2 files. Moved 1 to the Trash. Left 1 alone: it changed after this reply." */
  report: (r: UndoReport): string => {
    const files = (n: number) => (n === 1 ? "1 file" : `${n} files`);
    const parts: string[] = [];
    if (r.restored.length > 0) parts.push(`Put back ${files(r.restored.length)}.`);
    if (r.removed.length > 0) parts.push(`Moved ${r.removed.length} to the Trash.`);
    const left = r.skipped.filter((s) => s.why !== "alreadyUndone");
    if (left.length > 0) {
      const why = [...new Set(left.map((s) => UNDO.skipped[s.why]))].join("; ");
      parts.push(`Left ${left.length} alone: ${why}.`);
    }
    return parts.join(" ");
  },
  skipped: {
    changedSince: "it changed after this reply",
    noCopy: "no copy was kept",
    copyMissing: "its saved copy is gone",
    alreadyUndone: "already undone",
    failed: "it could not be written",
  },
  othersOnly: (n: number) => (n === 1 ? "This reply moved or deleted 1 item" : `This reply moved or deleted ${n} items`),
  folderDeleted: "Folder moved to the Trash. Restore it from the Trash.",
  moved: "Moved. Move it back yourself.",
  // [0.5.0 B8.1]
  changed: (n: number) => (n === 1 ? "1 file changed" : `${n} files changed`),
  undoneShort: "Undone",
  redo: "Redo",
  changedSinceUndo: "it changed after the undo",
  redoReport: (r: UndoReport): string => {
    const files = (n: number) => (n === 1 ? "1 file" : `${n} files`);
    const parts: string[] = [];
    if (r.restored.length > 0) parts.push(`Put back ${files(r.restored.length)}.`);
    if (r.removed.length > 0) parts.push(`Moved ${r.removed.length} to the Trash.`);
    const left = r.skipped.filter((s) => s.why !== "alreadyUndone");
    if (left.length > 0) {
      const names = left.map((s) => s.path.split(/[/\\]/).pop() ?? s.path).join(", ");
      const why = [
        ...new Set(
          left.map((s) => (s.why === "changedSince" ? UNDO.changedSinceUndo : UNDO.skipped[s.why])),
        ),
      ].join("; ");
      parts.push(`Left ${names} alone: ${why}.`);
    }
    return parts.join(" ");
  },
  viewChanges: "View changes",
  notText: "This file is not text, so its changes can't be shown.",
  // [0.5.0 B8.4]
  diffTitle: "Changes in this reply",
  close: "Close",
  diffChanged: "This file changed after the reply, so its changes can't be shown.",
  diffNoCopy: "No copy of this file was kept, so its changes can't be shown.",
  diffTooLarge: "This file is too large to show its changes.",
  diffCut: "Only the start of the changes is shown.",
} as const;

/** [0.4.0 B1] The question before Regenerate or Edit and resend runs again over a reply that
 *  changed files. */
export const AGAIN = {
  titleRegenerate: "Run this reply again?",
  titleEdit: "Send the edited message?",
  bodyRegenerate:
    "The reply you are replacing changed files on this computer. Running again does not undo that.",
  bodyEdit:
    "The replies after this message changed files on this computer. Sending the edit does not undo that.",
  filesIntro: (n: number) => (n === 1 ? "1 file it changed:" : `${n} files it changed:`),
  othersIntro: "Folders it deleted or things it moved:",
  commands: (n: number) =>
    n === 1
      ? "It also ran 1 command, which can't be undone here."
      : `It also ran ${n} commands, which can't be undone here.`,
  tip: "To put the files back first, cancel and use Undo file changes under the reply.",
  runRegenerate: "Run again",
  runEdit: "Send edit",
  cancel: "Cancel",
} as const;


// 0.6.5 (A1.7): crash recovery and start-up notice bars in AppNotices.
export const CRASH_NOTICE = {
  title: "harnessUI quit unexpectedly last time.",
  body: "Nothing you typed was sent anywhere. Details are in the log folder.",
  openLogs: "Open logs folder",
} as const;

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export const START_NOTICE = {
  dismiss: "Dismiss",
  fromCopy: (date: string) =>
    `The file that held your chats was damaged, so harnessUI started from the copy made on ${date}. The damaged file is kept in the app's data folder.`,
  fresh:
    "The file that held your chats was damaged, so harnessUI started fresh, with no chats or settings. The damaged file is kept in the app's data folder.",
  setAside: "Files the chats no longer use were moved to set-aside folders, not deleted.",
  dbProblem:
    "harnessUI found damage in the file that holds your chats while copying it today. Your earlier copies were kept.",
  restored: (date: string) =>
    `Your data was restored from the backup made on ${date}. What you had before is kept in the app's data folder.`,
  newServices: (list: string) =>
    `Check these services before you use them. Their address is new on this computer: ${list}.`,
  serversOff: (list: string) =>
    `These tool servers came back turned off: ${list}. Turn them on in Settings if you trust them.`,
  serversKeys: (list: string) =>
    `These tool servers came back without their saved keys: ${list}. Add them again with their keys in Settings.`,
  keysCleared: (list: string) =>
    `Add the saved key again for ${list}: the address in the backup is different.`,
  foldersDropped: (n: number) =>
    `${plural(n, "approved folder", "approved folders")} from the backup ${n === 1 ? "was" : "were"} not kept. Approve ${n === 1 ? "it" : "them"} again if the model still needs ${n === 1 ? "it" : "them"}.`,
  pathsCleared: (n: number) =>
    `${plural(n, "Studio result or attached file", "Studio results or attached files")} ${n === 1 ? "is" : "are"} not on this computer and ${n === 1 ? "shows" : "show"} as missing.`,
  keptExisting: (n: number) =>
    `${plural(n, "file", "files")} ${n === 1 ? "was" : "were"} already here and ${n === 1 ? "was" : "were"} left as ${n === 1 ? "it is" : "they are"}.`,
  notPlaced: (n: number) =>
    `${plural(n, "file", "files")} could not be put back. They are in the app's data folder, in a folder named restore-leftover.`,
  andMore: (n: number) => `and ${n} more`,
  restoreFailed: "The restore could not finish, so nothing was changed.",
  restoreFailedKeychain:
    "harnessUI could not reach your system's keychain. Some saved keys may need to be added again.",
  restorePartial:
    "The restore was cut short. Your chats were restored, but some files may not have been put back. They are in the app's data folder, in a folder named restore-leftover.",
} as const;

// [0.6.5 C23] Choose a model's chat format by hand in More options.

/** [0.5.0 B16] Settings in plain words: one sentence under each page's title, and reworded controls. */
export const SETTINGS_PLAIN_WORDS = {
  advanced: "Advanced",
  leads: {
    general: "How the app looks, its limits for each reply, updates and your data.",
    prompts: "Reusable prompts and personas you can start from the message box.",
    schedules: "Tasks that run on a schedule while harnessUI is open.",
    quickAsk: "Open a small floating box over any app to ask your local model a quick question.",
    handsFree: "Voice and vision assistant that clicks, types, or highlights steps right on your screen.",
    runtime: "How models run on this computer: the engine, the graphics card and the first model.",
    endpoints: "Model servers, on this computer or online, that chats can use.",
    huggingface: "Your Hugging Face access, for gated models and quicker downloads.",
    studio: "Where pictures and videos are made, what they may cost, and where they are kept.",
    voice: "Voices, reading aloud, dictation and Talk.",
    disk: "What each model takes up on this computer, and when you last used it.",
    permissions: "What the model may do without asking, which folders it may use, and the stop key.",
    browser: "The browser the model uses to read web pages.",
    computer: "Whether the model may look at the screen and use the mouse and keyboard.",
    git: "What the model's git commands may use.",
    search: "The web search the model can use.",
    library: "Folders the model can search to answer questions from your own files.",
    mcp: "Extra tools from MCP servers you add.",
    skills: "Instructions the model can load when a task calls for them.",
    reverse: "Tools the model can use to look inside programs.",
    otherApps: "Coding apps on this computer that can use a model from this app.",
    myComputers: "Use a model on another computer you own, on your network or over a relay.",
    audit: "A record of every tool the model used.",
    network: "Every server this app has contacted, and why.",
    diagnostics: "Checks and logs for when something goes wrong, and how models are used.",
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

/** [0.7.0 E2.6] Audit log retention limit and manual Erase audit history. */
export const AUDIT_RETENTION = {
  keepLabel: "Keep the audit log for",
  forever: "Forever",
  days: (n: number) => `${n} days`,
  eraseButton: "Erase audit history",
  eraseTitle: "Erase the entire audit log?",
  eraseBody:
    "This permanently removes every recorded tool call from this computer. Your chats and files are not affected.",
  eraseConfirm: "Erase audit history",
  erased: (n: number) => (n === 1 ? "Erased 1 audit entry." : `Erased ${n} audit entries.`),
  scheduledDecision: "allowed by a scheduled task",
} as const;

/** [0.7.0 B19] Settings -> Models and disk. */
export const DISK_WORDS = {
  title: "Models and disk",
  lead: "What each model takes up on this computer, and when you last used it.",
  total: (size: string, folder: string, free: string | null) =>
    free === null ? `${size} in ${folder}` : `${size} in ${folder} · ${free} free`,
  groups: { chat: "Chat", pictures: "Pictures and video", voice: "Voice", speech: "Speech to text" },
  lora: (name: string) => `LoRA: ${name}`,
  upscaler: (name: string) => `Upscaler: ${name}`,
  shared: "shared",
  sharedTip: "Another model uses a file of this one too; the total counts that file once.",
  elsewhere: "in another folder",
  elsewhereTip: "Its files are outside the models folder, so they are not in the total.",
  inUse: "in use",
  other: "Other files: unfinished downloads and leftovers",
  lastUsedLabel: "Last used",
  lastUsed: {
    today: "Today",
    yesterday: "Yesterday",
    days: (n: number) => `${n} days ago`,
    weeks: (n: number) => `${n} weeks ago`,
    months: (n: number) => `${n} months ago`,
    overAYear: "Over a year ago",
    never: "Never",
    notRecorded: "Not recorded",
  },
  remove: "Remove",
  groupEmpty: "None",
  empty: "No models on this computer yet.",
  loading: "Adding up the models folder…",
  seeAll: "See everything on this computer",
} as const;

/** [1.1.0 V3] Settings -> Diagnostics: how much the models have written, and how fast. */
export const USAGE_WORDS = {
  title: "Usage and speed",
  intro: "What your models have written, counted on this computer from its chats. The numbers stay here.",
  range: "Time",
  ranges: { week: "7 days", month: "30 days", all: "All time" },
  loading: "Counting…",
  tryAgain: "Try again",
  /** Read out when the numbers have come. */
  counted: {
    week: (replies: number) => `Last 7 days: ${plural(replies, "reply", "replies")}`,
    month: (replies: number) => `Last 30 days: ${plural(replies, "reply", "replies")}`,
    all: (replies: number) => `All time: ${plural(replies, "reply", "replies")}`,
  },
  empty: {
    week: "No replies in the last 7 days.",
    month: "No replies in the last 30 days.",
    all: "No replies yet. Once a model has answered in a chat, its numbers are here.",
  },
  replies: "Replies",
  read: "Tokens read",
  written: "Tokens written",
  thinking: "Thinking time",
  model: "Model",
  speed: "Tokens per second",
  /** What the table is, for a screen reader. */
  table: {
    week: "Each model in the last 7 days, the one that wrote most first",
    month: "Each model in the last 30 days, the one that wrote most first",
    all: "Each model for all time, the one that wrote most first",
  },
  /** What a reply is here, and which chats count. */
  counts:
    "A reply that used tools counts one for each step. Archived chats count and deleted ones do not. Replies copied into a branched chat count again.",
  notRecorded: "Not recorded",
  noThinking: "None recorded",
  /** A thinking time: "45 s", "21 min 24 s", "2 h 5 min". */
  time: (ms: number): string => {
    if (ms < 1000) return "Under 1 s";
    const seconds = Math.round(ms / 1000);
    if (seconds < 60) return `${seconds} s`;
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return seconds % 60 === 0 ? `${minutes} min` : `${minutes} min ${seconds % 60} s`;
    const hours = Math.floor(minutes / 60);
    return minutes % 60 === 0 ? `${hours} h` : `${hours} h ${minutes % 60} min`;
  },
  tooSlow: "Under 0.1",
  /** The row of the replies that do not say which model wrote them. */
  noModel: "Model not recorded",
  /** A paired computer's row: its replies say which computer wrote them, not which model it had. */
  onComputer: (computer: string) => `Models on ${computer}`,
  /** The same for a computer that is not paired any more. */
  otherComputer: "Models on another computer",
  /** Two models of one name, told apart by their folder. */
  inFolder: (model: string, folder: string) => `${model} · ${folder}`,
  /** One model on two endpoints, told apart by the number the app gave each. */
  onEndpoint: (model: string, number: string) => `${model} · endpoint ${number}`,
  /** The same for the rows of two computers. */
  computerNumber: (models: string, number: string) => `${models} · no. ${number}`,
} as const;

/** Plain-words relative date for Settings -> Models and disk (0.7.0 B19). */
export function lastUsedWords(at: number | null, recorded: boolean, now: number = Date.now()): string {
  if (!recorded) return DISK_WORDS.lastUsed.notRecorded;
  if (at === null) return DISK_WORDS.lastUsed.never;
  const startOfDay = (ms: number) => {
    const d = new Date(ms);
    return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  };
  const diffDays = Math.max(0, Math.round((startOfDay(now) - startOfDay(at)) / 86_400_000));
  if (diffDays === 0) return DISK_WORDS.lastUsed.today;
  if (diffDays === 1) return DISK_WORDS.lastUsed.yesterday;
  if (diffDays <= 13) return DISK_WORDS.lastUsed.days(diffDays);
  if (diffDays <= 59) return DISK_WORDS.lastUsed.weeks(Math.floor(diffDays / 7));
  if (diffDays <= 364) return DISK_WORDS.lastUsed.months(Math.floor(diffDays / 30));
  return DISK_WORDS.lastUsed.overAYear;
}

/** [0.7.0 D3.5] Saved long-chat working memory on disk in Settings -> Local models. */
export const CHAT_MEMORY_WORDS = {
  label: "Keep long chats ready after a restart",
  help: "For your longest chats, stores what the model has already read, so after a restart such a chat opens without the model reading it all again. These copies contain your chats' words, live in this app's folder, go when the chat is deleted, and never take more than 4 GB.",
  used: (size: string) => `${size} used`,
  removeButton: "Remove all saved copies",
  confirmTitle: "Remove every saved copy?",
  confirmBody: "No chat is deleted, but a long chat takes longer to open the next time.",
  confirmAction: "Remove all saved copies",
  cancel: "Cancel",
} as const;

/** [0.7.0 C19] Settings -> MCP servers OAuth 2.1 sign-in copy. */
export const MCP_SIGN_IN = {
  running: "Running",
  starting: "Starting…",
  needsSignIn: "Needs sign-in",
  signedIn: "Signed in",
  failed: "Failed",
  stopped: "Stopped",
  off: "Off",
  signIn: "Sign in",
  signOut: "Sign out",
  cancel: "Cancel",
  signInAt: (host: string) => `You'll sign in at ${host} in your browser.`,
  waiting: "Finish signing in in your browser.",
  timedOut: "Sign-in took longer than 5 minutes and was stopped. Try again.",
  cancelled: "Sign-in was cancelled.",
} as const;







