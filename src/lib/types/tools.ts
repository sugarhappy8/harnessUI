// Tools, approvals, audit log, MCP servers, skills, browser, computer use, git, coding apps, reverse engineering, and confinement DTOs.

import type { ErrorInfo } from "./common";

// ---- Tools, approvals, audit (M3) ------------------------------------------

export type ApprovalDecision = "allowOnce" | "allowForChat" | "allowInternetOnce" | "deny";

export interface ApprovalRequest {
  /** Random id created in Rust; the decision is sent back with it. */
  id: string;
  chatId: number;
  callId: string;
  server: string;
  tool: string;
  summary: string;
  preview: string;
  card: "onceOnly" | "grantable";
  reason:
    | "normal"
    | "alwaysAsk"
    | "recoveredFromText"
    | "untrustedContentThenOutbound"
    | "stillAsksInAllowAll"
    | "needsInternet"
    | "scheduled";
  /** Why the action asks whatever the chat's approval mode; null when Allow all would let it through. */
  keepAsking?: KeepAsking | null;
}

/** The kinds of action that still ask while a chat is in Allow all. */
export type KeepAsking =
  | "delete"
  | "destroy"
  | "sensitive"
  | "publish"
  | "protectedApp"
  | "markedDestructive"
  | "hidden";

export interface ApprovedFolder {
  id: number;
  path: string;
  chatId: number | null;
  /** [0.6.5 C3] Set when this folder is approved for a project. */
  projectId?: number | null;
  /** [0.6.5 C3] Project name for Settings → Permissions display. */
  projectName?: string | null;
}

export interface AuditRow {
  id: number;
  ts: number;
  chat_id: number | null;
  server: string;
  tool: string;
  arguments: unknown;
  preview: string;
  risk: string;
  decision: string;
  decided_by: string;
  note: string | null;
  result_status: string | null;
  result_summary: string | null;
  duration_ms: number | null;
  /** [0.6.5 E2.2] True when the row's arguments, preview, note and summary were removed on chat delete. */
  redacted?: boolean;
}

export interface AuditFilter {
  chatId?: number | null;
  tool?: string | null;
  decision?: string | null;
  since?: number | null;
  limit?: number | null;
}

export interface HotkeyStatus {
  accelerator: string;
  registered: boolean;
  error: string | null;
}

// ---- Tools and MCP servers (M3) ----------------------------------------------

/** [0.4.0 A2] A server's own title for one of its tools, under the tool's exposed name. */
export interface ToolTitleDto {
  exposed: string;
  title: string;
}

export interface ToolDto {
  exposed: string;
  server: string;
  original: string;
  description: string;
  builtin: boolean;
  enabledInChat: boolean;
  /** External tools: switched on in the server's list, and this version reviewed. */
  available: boolean;
  /** External tools: changed since it was last reviewed. */
  changed: boolean;
  allowAnyArgs: boolean;
  alwaysAsk: boolean;
  destructive: boolean;
  ready: boolean;
  schemaError: string | null;
  tokenEstimate: number;
  /** Comes along with any other tool (find_tools, call_tool, read_output, update_task): not a switch. */
  companion: boolean;
  /** On, and in the list the model gets whatever the next message says. On but not shown: "on request". */
  shown: boolean;
  /** [0.0.7] Tokens the list of tools and the call guide take in the system message; the same on every tool. */
  guideTokens?: number;
}

/** The `toolSelection` setting: choose the tools for each task, and how many a turn shows at most. */
export interface ToolSelection {
  auto: boolean;
  max: number;
}

export type ServerState =
  | { type: "starting" }
  | { type: "ready" }
  | { type: "needsSignIn" }
  | { type: "failed"; reason: string }
  | { type: "stopped" };

export interface McpServerDto {
  id: number | null;
  name: string;
  kind: "builtin" | "stdio" | "http";
  state: ServerState;
  enabled: boolean;
  builtin: boolean;
  summary: string;
  protocolVersion: string | null;
  stderrTail: string[];
  toolCount: number;
  /** [0.7.0 C19] True when this server has OAuth credentials stored in the keychain. */
  signedIn?: boolean;
}

/** [0.7.0 C19] Live OAuth sign-in state event (never carries tokens or codes). */
export interface McpSignInEvent {
  serverId: number;
  state: "waiting" | "signedIn" | "failed" | "cancelled" | "timedOut";
  host: string | null;
  error: string | null;
}

export interface McpImportPreview {
  name: string;
  kind: string;
  summary: string;
  exists: boolean;
  findings: { what: string; name: string }[];
  envKeys: string[];
  headerKeys: string[];
}

// ---- Skills (M5) ---------------------------------------------------------------

export interface SkillDto {
  name: string;
  description: string;
  dir: string;
  enabled: boolean;
  /** Read from the shared ~/.agents/skills folder (not editable here). */
  shared: boolean;
  license: string | null;
  compatibility: string | null;
  allowedTools: string[];
  warnings: string[];
}

export interface SkillList {
  skills: SkillDto[];
  problems: { path: string; error: string }[];
  sharedEnabled: boolean;
  sharedPath: string | null;
  folder: string | null;
}


// ---- Browser tool (M6) -------------------------------------------------------------

export interface BrowserSettings {
  path: string | null;
  loopbackPort: boolean;
  allowPrivateNetworks: boolean;
  strictSites: string[];
}

export interface BrowserStatus {
  settings: BrowserSettings;
  found: string | null;
  /** The name of the browser in use, e.g. "Google Chrome". */
  kind: string | null;
  unavailable: string | null;
  running: boolean;
  /** The browser the app can download for the agent. */
  own: OwnBrowserStatus;
}

/** The agent's own browser (a pinned Chrome for Testing build). */
export interface OwnBrowserStatus {
  /** True where the download is offered (decided by the backend; macOS only). */
  offered: boolean;
  state: "notInstalled" | "partial" | "downloading" | "installed";
  /** The installed version, when installed. */
  version: string | null;
  /** The version a download would install. */
  pinnedVersion: string;
  downloadBytes: number;
  bytesDone: number;
  /** True when the browser in use is this one. */
  inUse: boolean;
}

export interface AgentBrowserProgress {
  done: number;
  total: number;
  unpacking: boolean;
  finished: boolean;
  error: ErrorInfo | null;
}

// ---- Computer use (M7) -------------------------------------------------------------

export type Convention = "pixels" | "grid1000" | "box1000" | "box1000Yx";

export interface ComputerStatus {
  available: boolean;
  screenRecording: boolean;
  accessibility: boolean;
  screenRecordingUrl: string;
  accessibilityUrl: string;
  /** How the asked-about model writes positions (null when no model was named). */
  profile: ComputerProfileStatus | null;
}

export interface ComputerProfileStatus {
  /** What computer use runs with for this model. */
  convention: Convention;
  /** It is the automatic pick; false when the user chose one in Settings. */
  automatic: boolean;
  /** What Automatic picks for this model. */
  autoConvention: Convention;
  /** The model's name was not recognised, so the automatic pick is a best guess. */
  autoGuess: boolean;
}

// ---- Git (M4) ----------------------------------------------------------------------

export interface GitIdentity {
  name: string;
  email: string;
}

export interface GitInfo {
  backend: "system" | "libgit2";
  notice: string | null;
  tokenHosts: string[];
  identity: GitIdentity;
}


export interface ShareStatus {
  enabled: boolean;
  /** Null until sharing is first switched on. */
  port: number | null;
  listening: boolean;
  error: string | null;
  refused: number;
  inUse: boolean;
  modelCtx: number | null;
}

export type ShareApp = "claudeCode" | "codex" | "claudeApp";
export type SetupSystem = "windows" | "mac" | "any";

export interface SetupStep {
  text: string;
  /** Text for a Copy button. */
  code: string | null;
  /** Full path of the file this step edits. */
  file: string | null;
}

export interface SetupWay {
  title: string;
  system: SetupSystem;
  steps: SetupStep[];
}

/** The setup card for one app (`share_setup`). */
export interface ShareSetup {
  app: ShareApp;
  title: string;
  notTried: boolean;
  ways: SetupWay[];
  notes: string[];
}

/** Coding apps (0.0.5, direction B, experimental): Claude Code and Codex on this computer. */
export type CodingApp = "claudeCode" | "codex";

/** One coding app as the Tools panel shows it (`coding_apps_status`, `find_coding_apps`). */
export interface CodingAppStatus {
  app: CodingApp;
  label: string;
  /** The tool that asks it: `ask_claude_code` or `ask_codex`. */
  tool: string;
  /** The absolute path of the program that runs, as found when the group was turned on. */
  path: string | null;
  version: string | null;
  usable: boolean;
  /** Why it cannot be used, in plain words. */
  problem: string | null;
}

export interface CodingAppsStatus {
  /** The programs were looked for at least once. */
  checked: boolean;
  apps: CodingAppStatus[];
  /** "Claude Code and Codex are not installed on this computer." when neither was found. */
  message: string | null;
}

/** 0.0.6 item 5: Settings → Reverse engineering (`reverse_status`; `src-tauri/src/reverse_cmd.rs`). */
export type ReverseComponent = "rea" | "kuna" | "ghidra";
export type ReverseDecompiler = "kuna" | "ghidra";
export type ReverseDownloadStage = "downloading" | "checking" | "unpacking";
export type ReverseUpdateWhy = { kind: "securityFix"; part: string } | { kind: "notAccepted"; need: string };
export type ReverseComponentState =
  | { kind: "notInstalled" }
  | { kind: "partial"; bytes: number }
  | { kind: "downloading"; done: number; total: number; stage: ReverseDownloadStage }
  | { kind: "installed" }
  | { kind: "broken"; why: "missing" | "blocked" }
  | { kind: "needsUpdate"; why: ReverseUpdateWhy };

export interface ReverseComponentStatus {
  component: ReverseComponent;
  /** Whether this computer can install it; `reason` says why not. */
  available: boolean;
  reason: string | null;
  state: ReverseComponentState;
  installedVersion: string | null;
  pinnedVersion: string;
  /** `rea`, `node`, `kuna`, `ghidra` or `java`, with the installed (else pinned) version. */
  parts: { name: string; version: string }[];
  /** This row's own parts (a decompiler's download adds rea's when rea is missing). */
  downloadBytes: number;
  diskBytes: number;
  update: { part: string; from: string; to: string; downloadBytes: number } | null;
  licenses: { part: string; name: string; url: string }[];
}

export type ReverseRunState =
  | { kind: "stopped" }
  | { kind: "starting" }
  | { kind: "ready" }
  | { kind: "busy"; chatId: number }
  | { kind: "failed"; reason: string };

export interface ReverseStatus {
  /** rea, Kuna and Ghidra, in that order. */
  components: ReverseComponentStatus[];
  /** The decompiler rea uses (installed and chosen). */
  decompiler: ReverseDecompiler | null;
  /** The owner's choice, also when it cannot be used right now. */
  chosen: ReverseDecompiler | null;
  appleTools: "notNeeded" | "present" | "missing";
  running: ReverseRunState;
  /** Kuna's saved analysis, in bytes. */
  cacheBytes: number;
  memoryGb: number | null;
  os: "windows" | "macos" | "linux" | "other";
  partSizes: { component: ReverseComponent; name: string; downloadBytes: number; unpackedBytes: number }[];
}

/** The `reverse-progress` event. */
export interface ReverseProgress {
  component: ReverseComponent;
  part: string;
  /** All parts of the download together while downloading; this step's bytes otherwise. */
  done: number;
  total: number;
  stage: ReverseDownloadStage;
  partDone: number;
  partTotal: number;
  finished: boolean;
  error: ErrorInfo | null;
}

/** 0.0.6 item 5 (WP9h): what the message box does with one file dropped on the window (`reverse_dropped`). */
export type DroppedProgram =
  | { kind: "insert"; path: string; fileName: string }
  | { kind: "addFolder"; fileName: string }
  | { kind: "notReachable"; fileName: string }
  | { kind: "rename"; fileName: string }
  | { kind: "ignore" };

/** The answer to one drop: whether rea is installed, and one entry per path, in order. */
export interface DropAnswer {
  installed: boolean;
  /** Whether the Reverse engineering group is on in this chat (only answered with paths). */
  groupOn: boolean;
  items: DroppedProgram[];
}


export interface TerminalConfinementStatus {
  available: boolean;
  unconfined: boolean;
}

/** [0.6.5 E5.5] Whether artifact preview webviews are sealed off from the network. */
export interface PreviewNetworkStatus {
  sealed: boolean;
}

/** [0.6.5 E9.3] Per-convention hit flags for one click-test round. */
export interface ClickTestHits {
  pixels: boolean;
  grid1000: boolean;
  box1000: boolean;
  box1000Yx: boolean;
}

/** [0.6.5 E9.3] Result of one synthetic click-test round. */
export interface ClickTestRound {
  answered: boolean;
  hits: ClickTestHits;
}

/** [0.6.5 B17.1] Shared hardware line for Models → Browse, Studio and Voice Get models. */
