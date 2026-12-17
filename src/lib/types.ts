// Types shared with the Rust side (src-tauri/src/dto.rs). Field names are camelCase
// on both sides. Keep the two files in step.

export interface ErrorInfo {
  code: string;
  message: string;
  nextStep: string;
  details: string;
}

export interface ChatSummary {
  id: number;
  title: string;
  updatedAt: number;
  snippet: string | null;
  /** [0.6.5 B13] Unix ms when the chat was pinned; null/absent when not pinned. */
  pinnedAt?: number | null;
  /** [0.6.5 C3] The project this chat belongs to; null/absent for standalone chats. */
  projectId?: number | null;
}

/** [0.6.0 C18] Per-chat thinking menu value sent to `set_chat_thinking_level`. */
export type ChatThinkingLevel = "off" | "short" | "medium" | "long" | null;

export interface Chat {
  id: number;
  title: string;
  modelRef: string | null;
  systemPrompt: string | null;
  leafMessageId: number | null;
  createdAt: number;
  updatedAt: number;
  /** Thinking is on for this chat (when the model can think). */
  thinking: boolean;
  /** [0.6.0 C18] Per-chat thinking level (`short`, `medium`, `long`); null/absent means Model's setting (or Off when `thinking` is false). */
  thinkingLevel?: Exclude<ThinkingLimit, "noLimit"> | null;
  /** The folder relative file paths start from. Null: the first approved folder. */
  workingFolder: string | null;
  /** [0.0.7 P5] The host the chat's messages go to when its model is on an endpoint on the
   *  internet (the header's "Cloud" mark); null or absent on this computer or the local network. */
  cloudHost?: string | null;
  /** [0.0.7 P5] The model is on an endpoint whose thinking the app switches (Claude). */
  endpointThinking?: boolean;
  /** [0.0.7 P5] ...but its thinking cannot stop: "off" asks it to think little ("Low"). */
  endpointThinkingLow?: boolean;
  /** [0.6.0 E4.2] Whether this chat uses the saved browser profile instead of its own memory-only browser context. */
  browserKeepSignins?: boolean;
  /** [0.6.0 CN1.8b] Paired computer mark when this chat's model runs on another of the owner's computers. */
  computer?: ChatComputerMark | null;
  /** [0.6.5 C3] The project this chat belongs to; null/absent for standalone chats. */
  projectId?: number | null;
}

export type Role = "system" | "user" | "assistant" | "tool";
export type MessageStatus = "streaming" | "complete" | "stopped" | "error";

export interface MessageDto {
  id: number;
  parentId: number | null;
  role: Role;
  text: string;
  reasoning: string | null;
  /** [0.6.0 C18] How long the model thought before answering, in ms (null/absent for older replies). */
  thinkingMs?: number | null;
  status: MessageStatus;
  modelRef: string | null;
  promptTokens: number | null;
  completionTokens: number | null;
  tokensPerSecond: number | null;
  error: ErrorInfo | null;
  createdAt: number;
  /** All messages that share this message's parent, including itself, oldest first. */
  siblingIds: number[];
  /** Attached images (load with getAttachment). */
  imageIds: number[];
  /** Attached text and PDF files. */
  documents: { id: number; name: string }[];
  /** Tool calls the model made in this message. */
  toolCalls: ToolCallDto[];
  /** For a tool message: the result. */
  toolResult: ToolResultDto | null;
  /** For a user message: the files and definitions it mentioned. */
  mentions?: MentionRef[];
  /** [0.4.0 A3] The first line of a chat made by "Summarise and continue in a new chat": the
   *  title of the chat it carries on from. Shown as a note of the app, not as a message. */
  carriedFrom?: string | null;
  /** For the first message of a reply that changed files: what it changed. */
  changes?: ReplyChanges;
}

/** What a reply did to files on this computer. */
export interface ReplyChanges {
  files: ChangedFile[];
  /** Things the reply did that "Undo file changes" does not undo. */
  others: OtherChange[];
  undone: boolean;
}

export interface ChangedFile {
  path: string;
  /** The file's own name, without the folders. */
  name: string;
  change: "created" | "edited" | "deleted";
  /** A copy was kept, so it can be put back. */
  copy: boolean;
  trashed: boolean;
  undone: boolean;
}

export interface OtherChange {
  kind: "folderDeleted" | "moved";
  path: string;
  to: string | null;
}

/** What "Undo file changes" did. */
export interface UndoReport {
  restored: string[];
  removed: string[];
  skipped: {
    path: string;
    why: "changedSince" | "noCopy" | "copyMissing" | "alreadyUndone" | "failed";
    detail: string | null;
  }[];
}

export interface ToolCallDto {
  id: string;
  name: string;
  arguments: Record<string, unknown>;
  /** Recovered from the model's text rather than a native tool call. */
  recovered: boolean;
}

export interface ToolResultDto {
  callId: string;
  name: string;
  /** ok, error, denied, cancelled, refused, ... */
  status: string;
  text: string;
  imageCount: number;
}

/** A text or PDF file picked or dropped into the composer. */
export interface DocumentInput {
  fileName: string;
  /** Base64 of the bytes. */
  data: string;
}

/** A mention chosen in the picker, as sent with a message (`@path` or `@path#name`). */
export interface MentionInput {
  /** The file, absolute. */
  path: string;
  symbol?: string;
  container?: string;
  kind?: string;
  /** Where the definition was when it was picked. */
  line?: number;
}

/** One entry of the mention picker. */
export interface MentionHit {
  /** "file", or the kind of the definition ("function", "class", ...). */
  kind: string;
  /** The text of the mention: "src/lib.rs" or "src/lib.rs#parse_args". */
  label: string;
  path: string;
  symbol?: string;
  container?: string;
  line?: number;
  endLine?: number;
}

export interface MentionSearch {
  hits: MentionHit[];
  /** Still indexing: asking again may find more. */
  indexing: boolean;
  files: number;
  folders: number;
}

/** A mention stored with a sent message. */
export interface MentionRef {
  attachmentId: number;
  label: string;
  kind: string;
  path: string;
  symbol?: string;
  container?: string;
  startLine: number;
  endLine: number;
  truncated: boolean;
}

/** What the app would send for one mention, or why it cannot. */
export interface MentionCheck {
  label: string;
  kind: string;
  startLine: number;
  endLine: number;
  totalLines: number;
  truncated: boolean;
  error?: string;
}

/** An image picked, pasted or dropped into the composer. */
export interface ImageInput {
  mime: string;
  fileName: string;
  /** Base64 of the bytes, without a data: prefix. */
  data: string;
}

export interface ChatDetail {
  chat: Chat;
  messages: MessageDto[];
  /** [0.0.5 memory] The summary the model gets instead of the earlier messages of the
   *  shown branch (null when there is none; absent in older test fixtures). */
  summary?: EarlierSummary | null;
}

/** [0.0.5 memory] A summary of earlier messages. Model output: shown as plain text only. */
export interface EarlierSummary {
  /** The newest message it stands for; every message above it on the branch is covered. */
  lastMessageId: number;
  text: string;
}

export type RuntimeState = "stopped" | "starting" | "ready" | "stopping" | "failed";

/** [0.6.5 D3.2] Why a local chat model was unloaded. */
export type UnloadReason = { kind: "user" } | { kind: "idle"; minutes: number };

/** [0.6.5 D6.2] Incremental tail of messages after `afterId` on the current branch. */
export interface MessagesAfter {
  messages: MessageDto[];
  parentSiblingIds: number[];
}

export interface RuntimeStatus {
  state: RuntimeState;
  backend: string | null;
  device: string | null;
  modelPath: string | null;
  modelName: string | null;
  progress: number | null;
  stage: string | null;
  nCtx: number | null;
  supportsTools: boolean;
  preserveReasoning: boolean;
  /** The model's chat template can think. */
  thinking: boolean;
  /** Tokens/s of the short generation timed after the load. */
  speedTps: number | null;
  /** A GPU backend generated far below expectation ("loaded but slow"). */
  slow: boolean;
  vision: boolean;
  offloadedLayers: number | null;
  totalLayers: number | null;
  error: ErrorInfo | null;
  /** [0.3.0 F7] After a failed load: why it failed, typed (`error` has the words), so the header
   *  knows whether trying again can work. Null or left out when nothing failed. */
  loadFailure?: LoadFailure | null;
  /** 0.0.5: where the load is, typed (plain words in words.ts). `stage` keeps the old text. */
  loadStage: LoadStage | null;
  /** 0.0.5: what this load had to change to start (step-downs, retries), in order. */
  adjustments: LoadStage[];
  /** 0.0.5: why the loaded context is its size, for the ready line. Null until WP1b fills it. */
  ctxSource: ContextSource | null;
  /** 0.0.5: the loaded copy uses older settings than the saved ones. */
  settingsChanged: boolean;
  /**
   * 0.0.5: a reload, a load of another model or an unload waits for the model to be free
   * (called with `whenIdle`; "Restarts when the reply ends · Cancel"). The other fields
   * still describe the model loaded now.
   */
  reloadWaiting: boolean;
  /**
   * 0.1.0: a load waits while a local Studio job holds the graphics card ("Studio is using the
   * graphics card. The chat model loads when it finishes · Stop Studio job"). The other fields
   * still describe the model loaded now. Left out, it is false.
   */
  waitingForStudio?: boolean;
  /** 0.0.5: the model the user unloaded ("Unloaded to free memory · Load"); null after any load. */
  unloadedPath: string | null;
  /** [0.6.5 D3.2] Why `unloadedPath` was unloaded (`user` or `idle`). */
  unloadReason?: UnloadReason | null;
  /** 0.0.6 item 6: where the loaded model went (the ready line's memory report); null until ready. */
  placement: Placement | null;
}

export interface DeviceInfo {
  name: string;
  description: string;
  totalMib: number;
  freeMib: number;
}

export interface BackendInfo {
  kind: string;
  source: string;
  build: string;
  available: boolean;
  devices: DeviceInfo[];
  error: string | null;
}

/** [0.0.7 P5] With the cloud AI companies: "anthropic" speaks Claude's own Messages API, the
 *  others the OpenAI-compatible Chat Completions API. */
export type ProviderKind =
  | "ollama"
  | "lmstudio"
  | "vllm"
  | "generic"
  | "anthropic"
  | "openai"
  | "openrouter"
  | "abliteration"
  | "computer";

export interface Provider {
  id: number;
  name: string;
  kind: ProviderKind;
  baseUrl: string;
  hasApiKey: boolean;
  enabled: boolean;
  /** [0.0.7 P5] The server is on the internet, not this computer or the local network. */
  cloud?: boolean;
  /** [0.0.7 P5] The context size chosen for this endpoint; null or absent is Automatic. */
  contextLength?: number | null;
  /** [0.6.0 CN1.8b] Managed by Settings → My computers; read-only in Settings → Endpoints. */
  computer?: boolean;
}

export interface ModelOption {
  ref: string;
  label: string;
  source: "local" | "provider" | "computer";
  contextLength: number | null;
  /** [0.0.6 item 8] The end of a local file's folder ("Downloads\models"), only when another
   *  file in the list has the same name. */
  hint?: string;
  /** [0.4.0] The catalog's name for a file that is exactly a catalog model. `label` stays the
   *  file name. */
  friendlyName?: string;
  /** [0.0.6 item 8] A local file used recently; installed models never used are left without
   *  it. The list starts with these, then the endpoints' models, then the other installed ones. */
  recent?: boolean;
  /** A local file this version's model runner cannot open: dimmed, not picked. [0.3.0 F7] Judged
   *  from the kind saved with an installed model and from the file's own first bytes, so a file
   *  opened from disk, or a row saved without its kind, is dimmed too. */
  cantOpen?: boolean;
  /** [0.3.0 F7] With `cantOpen`: why no update would change it (a speech or picture model, an
   *  early layout). Left out for a kind the runner has not learned yet. */
  cantOpenWhy?: CantOpenWhy;
  /** [0.6.0 B11] Installed file size in bytes, shown on the model menu's second line. */
  sizeBytes?: number;
  /** [0.6.0 B11] Quantisation label from the installed file's GGUF summary. */
  quant?: string;
  /** [0.6.0 B11] Where an endpoint sits, by its address alone: near or internet. */
  place?: "thisComputer" | "localNetwork" | "internet";
  /** [0.6.0 D5.2a] Measured reply and prompt speeds per engine on this computer. */
  measuredSpeed?: MeasuredSpeed | null;
  /** [0.6.0 CN1.8b] For `source === "computer"`: paired device ID (64 hex). */
  deviceId?: string;
  /** [0.6.0 CN1.8b] For `source === "computer"`: paired computer display name. */
  computerName?: string;
  /** [0.6.0 CN1.8b] For `source === "computer"`: disabled reason code when unreachable / not sharing / no model. */
  disabledReason?: string | null;
}

/** [0.6.0 D1.4b] An offered `mtp-*.gguf` speed-up file from a model's repository or catalog. */
export interface SpeedupOffer {
  repoPath: string;
  fileName: string;
  size: number;
  sha256?: string;
}

/** [0.6.0 D5.2a] One engine's measured reply and prompt-reading speed for a local model. */
export interface MeasuredBackendSpeed {
  backend: string;
  replyTps: number;
  promptTps?: number;
  stale: boolean;
}

/** [0.6.0 D5.2a & D1.5] Saved per-engine speed measurements for a local model. */
export interface MeasuredSpeed {
  entries: MeasuredBackendSpeed[];
  stale: boolean;
  fasterRepliesWith?: number;
  fasterRepliesWithout?: number;
}

/** [0.6.0 D5.3a] Progress payload emitted by `engine-speed-progress`. */
export interface EngineSpeedProgress {
  backend: string;
  step: number;
  total: number;
}

/** [0.6.0 D5.3a] One graphics engine's outcome in an `EngineSpeedReport`. */
export interface EngineSpeedEntry {
  backend: string;
  replyTps?: number;
  promptTps?: number;
  error?: string;
}

/** [0.6.0 D5.3a] Verdict comparing the fastest two measured graphics engines. */
export type SpeedVerdict =
  | { kind: "faster"; engine: string; percent: number }
  | { kind: "same" }
  | { kind: "none" };

/** [0.6.0 D5.3a] Final report returned by `test_engine_speeds`. */
export interface EngineSpeedReport {
  path: string;
  results: EngineSpeedEntry[];
  repliesVerdict: SpeedVerdict;
  readingVerdict: SpeedVerdict;
  stopped: boolean;
}

/**
 * The defaults for all models (src-tauri/src/dto.rs). The 0.0.5 fields are always sent by
 * the backend; a value without them (the 0.0.4 shape) is still accepted by the commands.
 */
export interface LocalModelSettings {
  ctx: number;
  backend: string | null;
  device: string | null;
  /** 0.0.5: "How much it can remember" is Automatic. */
  contextAuto: boolean;
  gpu: GpuUse;
  saveMemory: boolean;
  keepInMemory: boolean;
  thinkingLimit: ThinkingLimit;
  /** 0.5.0 D1: Faster replies for the models that follow these defaults. Off, and no row on
   *  the defaults screen: the choice is made per model (Settings for this model). */
  fasterReplies: boolean;
  /** [0.6.5 D3.2] Unload local chat model after this many quiet minutes (0 = Never). */
  unloadAfterMinutes?: number;
  /** Response only: show the one-time upgrade note with this size (D2). Never stored. */
  upgradeNote?: number;
}

/** Events streamed while an agent turn runs (src-tauri/src/turns.rs). */
export type TurnStreamEvent =
  | { type: "started"; userMessageId: number | null }
  | { type: "step"; step: number }
  | { type: "content"; text: string }
  | { type: "reasoning"; text: string }
  | { type: "discarded" }
  | { type: "messageSaved"; messageId: number; role: Role }
  | { type: "toolStarted"; callId: string; name: string; arguments: Record<string, unknown>; recovered: boolean }
  | { type: "toolProgress"; callId: string; text: string }
  | {
      type: "toolFinished";
      callId: string;
      name: string;
      status: string;
      text: string;
      decision: string;
      durationMs: number;
      ui: unknown;
    }
  | {
      type: "usage";
      promptTokens: number;
      completionTokens: number;
      tokensPerSecond: number | null;
      contextUsed: number | null;
      nCtx: number | null;
    }
  | { type: "note"; text: string }
  | { type: "compacted"; stage: number }
  | { type: "finished"; status: string; message: string | null };

export interface DiagnosticsReport {
  text: string;
  savedTo: string | null;
}

// ---- Model manager (M2) -----------------------------------------------------

export type Gated = "no" | "auto" | "manual";
export type HubSort = "downloads" | "trendingScore" | "lastModified" | "likes";

export interface RepoSummary {
  id: string;
  downloads: number;
  likes: number;
  gated: Gated;
  license: string | null;
  lastModified: string | null;
  pipelineTag: string | null;
  /** The kind Hugging Face's listing names for the repository, only when this version's model
   *  runner does not know it. A hint from the repository's first file, not a verdict: the
   *  page reads the files. Null or left out: nothing to say. */
  unknownArchitecture?: string | null;
  /** [0.4.0] The parameter count from the listing, when it gives one (the chat search only). */
  parameters?: number | null;
}

/** [0.4.0] What a search row can say without reading a file: the size of the common 4-bit file
 *  for the listing's parameter count, and the fit verdict for that. An estimate, never exact. */
export interface SearchEstimate {
  sizeBytes: number;
  verdict: Verdict;
}

/** A row of the chat's Browse: the listing's summary and, where the listing gives a parameter
 *  count, an estimate. */
export interface SearchResult extends RepoSummary {
  estimate?: SearchEstimate | null;
}

export interface SearchPage {
  items: SearchResult[];
  next: string | null;
}

export interface RepoFile {
  path: string;
  size: number;
  sha256: string | null;
}

export type Verdict = "green" | "yellow" | "red";

/** Where a fit estimate puts the model (0.0.6, compare-fit-words). */
export type FitDevice = "graphicsCard" | "appleGraphics" | "processor";

export interface FitResult {
  verdict: Verdict;
  /** What the model needs in the memory that holds it (on a graphics card, the card's share). */
  neededBytes: number;
  /** Free memory there: the graphics card's, what Apple graphics may use, or the computer's. */
  availableBytes: number;
  suggestedCtx: number | null;
  partialOffload: boolean;
  device: FitDevice;
  /**
   * On a graphics card, the part it needs in the computer's memory besides (compare-fit-minors);
   * 0 otherwise: on Apple graphics and the processor `neededBytes` counts all of it.
   */
  computerBytes: number;
  /**
   * With `computerBytes` known, the computer's free memory as the system reports it (Settings
   * for this model's second bar); 0 otherwise.
   */
  computerFreeBytes: number;
  /**
   * Too large on a graphics card because the part in the computer's memory does not fit there
   * (its free memory less what is kept for other programs), not only the whole.
   */
  computerShort: boolean;
  /**
   * What the saved copies of a long chat take at most in the computer's memory (0.0.7), not in
   * `neededBytes`: they build up during a chat. Absent from older answers: 0.
   */
  copiesBytes?: number;
  /** Not even one saved copy fits what the computer has left: yellow at most, never red. */
  copiesShort?: boolean;
  /** The computer's free memory could not be read (a graphics card's computer). */
  computerUnknown?: boolean;
  /** The backend's 0.0.4 sentence; the screens word the figures with `fitLine` (words.ts). */
  sentence: string;
}

export interface VariantView {
  label: string;
  files: RepoFile[];
  totalSize: number;
  bits: number | null;
  fit: FitResult | null;
  installed: boolean;
  hasChecksum: boolean;
  /** [0.3.0 F7] What this file's own first bytes say: what the click on Download would find.
   *  The page comes with it only where it was known without a request; null or left out
   *  otherwise, and the page asks for the rest once it shows (`hubFileChecks`): the row says
   *  "Checking…", then the verdict or "Not checked yet". The click reads the file first. */
  check?: FileCheck | null;
}

/** [0.3.0 F7] What `hub_file_checks` found, by the path of each row's first file: null where it
 *  has no verdict (not read in time, not asked for, or the first bytes do not say). */
export type FileChecks = Record<string, FileCheck | null>;

/** Why a model cannot be opened and no update would change it: a picture or video model, a
 *  speech or sound model (neither is for chat), or a file in an early layout of its kind.
 *  0.3.0: `voice` is a speech model of a family Voice runs (`models::arch::speech_why`), which
 *  Voice gets; `speech` is every other speech or sound model. */
export type CantOpenWhy = "picture" | "speech" | "voice" | "layout";

/** [0.3.0 F7] What the chat's model runner makes of one file, from the file's own header
 *  (src-tauri/src/hub/file_check.rs): it opens, its kind is one the runner has not learned
 *  yet, or it cannot be opened and no update would change that. */
export type FileCheck = "opens" | "unknownKind" | CantOpenWhy;

export interface RepoView {
  id: string;
  commit: string;
  gated: Gated;
  license: string | null;
  architecture: string | null;
  /** False when the model runner in this version cannot open this model; null if unknown. */
  architectureSupported: boolean | null;
  /** With `architectureSupported` false: why no update will change it. A picture or video model,
   *  or a speech or sound one, is not for chat (by its kind, or by what its author says it
   *  does); a file in an early layout of its kind cannot be read. Absent: a newer version may
   *  open it. */
  cantOpenWhy?: CantOpenWhy | null;
  contextLength: number | null;
  parameters: number | null;
  templateTools: boolean;
  templateThinking: boolean;
  projector: RepoFile | null;
  variants: VariantView[];
  incomplete: string[];
  /** Model card as plain text (untrusted; never rendered as HTML). */
  card: string | null;
  fitContext: number;
}

export type DownloadStatus =
  | "queued"
  | "downloading"
  | "paused"
  | "verifying"
  | "done"
  | "error"
  | "cancelled"
  /** [0.0.7 P6b] Cancel is stopping it and deleting its files. */
  | "cancelling";

export interface DownloadGroup {
  id: string;
  repo: string;
  label: string;
  fileCount: number;
  bytesDone: number;
  bytesTotal: number;
  status: DownloadStatus;
  error: ErrorInfo | null;
  bytesPerSecond: number | null;
  /** A file without a published checksum is part of this download. */
  unverified: boolean;
  /** [0.0.7 P6b] A file is being checked (minutes for a large one): the row says so. */
  checking?: boolean;
  /** 0.1.0 Studio: what the picture or video model this group downloads makes; `null` (or
   *  left out) for a chat model's. */
  generatorKind?: "image" | "image-edit" | "video" | null;
  /** 0.1.0 Studio: the installed id of the picture or video model this group downloads (its
   *  catalog id, or a searched file's `hf:<owner>/<repo>:<file>`); `null` (or left out) for a
   *  chat model's. */
  genModelId?: string | null;
  /** 0.2.0 Studio: the id of the LoRA this group downloads, so a finished one can be offered
   *  for use; `null` (or left out) for any other group. */
  loraId?: string | null;
  /** 0.3.0 Voice: the id of the voice model this group downloads (`catalog:<id>` for a
   *  suggested one), so Voice shows its progress and Downloads names it; `null` (or left out)
   *  for any other group. */
  voiceModelId?: string | null;
  /** 0.3.0 Voice (Task X1): the paths in its repository of the two files of the voice model
   *  this group downloads, so two searched voice models of one name read apart; `null` (or left
   *  out) for any other group. */
  voiceBackbone?: string | null;
  voiceMmproj?: string | null;
  savedFile?: { commit: string; path: string };
}

export interface ModelSummaryView {
  architecture: string;
  quantization: string | null;
  sizeLabel: string | null;
  contextLength: number | null;
  templateTools: boolean;
  templateThinking: boolean;
  isMoe: boolean;
}

export interface InstalledModel {
  id: number;
  path: string;
  repo: string | null;
  fileName: string;
  sizeBytes: number;
  source: "download" | "import";
  projectorPath: string | null;
  summary: ModelSummaryView | null;
  architectureSupported: boolean | null;
  /** [0.3.0 F7] With `architectureSupported` false: why no update would change it (a speech or
   *  picture model, a file in an early layout), so the row says what the model's page says. */
  cantOpenWhy?: CantOpenWhy | null;
  /** [0.0.6 item 8] The path the model loaded now was loaded with, when it is this row's file
   *  under any spelling (a link, a mapped drive). Sent only then. */
  loadedAs?: string;
  /** [0.0.7 P2] Its image file could not be read and no other usable one is there, so it loads
   *  without image input. */
  imageFileUnreadable?: boolean;
  /** [0.0.7 P2 review M2] What its repository offers as its image file, saved when it was
   *  downloaded; null when not known (no repository, or downloaded before 0.0.7: "Look for an
   *  image file" asks then). Never asked for by itself. */
  imageFileOffer?: ImageFileOffer | null;
  /** [0.0.7 P6b] For a download: what Delete would remove from disk (its parts and the image
   *  file the app downloaded, inside the models folder), and how many of its files would
   *  stay because they are outside the models folder. */
  deleteBytes?: number;
  keptOutside?: number;
  /** [0.0.7 P6b] The one file Delete would leave outside the models folder is the image file. */
  onlyImageOutside?: boolean;
  /** [0.0.7 P6b] How many of its files Delete would leave because another model on the list uses them. */
  keptInUse?: number;
  /** [0.6.0 D1.4b] Usable speed-up file on disk beside this model, if any. */
  speedupPath?: string | null;
  /** [0.6.0 D1.4b] Offered `mtp-*.gguf` speed-up file from saved listing or catalog. */
  speedupOffer?: SpeedupOffer | null;
  /** [0.6.0 D1.4c] True when a speed-up file on disk is remembered as unreadable. */
  speedupUnreadable?: boolean;
  /** [0.6.0 D5.2a] Measured reply and prompt speeds per engine on this computer. */
  measuredSpeed?: MeasuredSpeed | null;
}

/** [0.0.7 P2] What an installed model's Hugging Face repository offers as its image file.
 *  `again`: the one that couldn't be read is all it has, but the copy here may differ from it. */
export type ImageFileOffer =
  | { kind: "available"; file: string; sizeBytes: number }
  | { kind: "again"; file: string; sizeBytes: number }
  | { kind: "noOther" }
  | { kind: "none" };

export interface HardwareInfo {
  target: "gpu" | "apple" | "cpu";
  gpuName: string | null;
  gpuFreeBytes: number | null;
  ramTotalBytes: number | null;
  ramAvailableBytes: number | null;
  /** Memory the fit check compares against. */
  usableBytes: number;
  backend: string | null;
  /** A Mac with an Intel processor, where models run on the CPU. */
  intelMac: boolean;
}

export interface CatalogSuggestion {
  id: string;
  name: string;
  repo: string;
  quant: string;
  capabilities: string[];
  license: string;
  /** The publisher's own words from the model card; null when the catalog has none. */
  summary: string | null;
  /** Catalog `goodAt` keys (see abilities.ts for their words). */
  goodAt: string[];
  totalBytes: number;
  memoryNeeded: number;
  recommendedCtx: number;
  tierGb: number;
  fits: boolean;
  tested: boolean;
  installed: boolean;
}

export interface FirstRunInfo {
  done: boolean;
  hardware: HardwareInfo;
  pick: string | null;
  suggestions: CatalogSuggestion[];
  catalogSequence: number;
  refreshDisabledReason: string | null;
}

export interface DiskUsage {
  modelsDir: string;
  totalBytes: number;
}

export interface PackInfo {
  id: string;
  title: string;
  backend: string;
  requirements: string;
  licenseName: string;
  licenseUrl: string;
  downloadBytes: number;
  state: "notInstalled" | "partial" | "downloading" | "installed";
  bytesDone: number;
  /** Bytes an older build of this pack still takes (0: none): an update leaves them unused. */
  olderBytes: number;
  available: boolean;
  reason: string | null;
}

export interface PackProgress {
  id: string;
  done: number;
  total: number;
  unpacking: boolean;
  finished: boolean;
  error: ErrorInfo | null;
}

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
    | "needsInternet";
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

// ---- Updates (M8) ----------------------------------------------------------------

/** What the updater is doing (sent as `update-state`; also part of `update_status`). */
export interface UpdateState {
  /** A check is running. */
  checking: boolean;
  /** A check finished since the app started, whether it found a newer version or not. */
  checked: boolean;
  /** The version being downloaded and verified. */
  downloading: string | null;
  /** An update found by the automatic or manual check since the app started. */
  available: UpdateInfo | null;
  /** Downloaded and verified: "Restart and update" installs it. */
  ready: UpdateInfo | null;
  /** Why the last check or download did not work. The next one tries again. */
  error: string | null;
}

export interface UpdateStatus extends UpdateState {
  configured: boolean;
  /** The automatic check (on unless the user turned it off). */
  autoCheck: boolean;
  currentVersion: string;
}

export interface UpdateInfo {
  version: string;
  date: string | null;
  notes: string | null;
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

// ---- 0.0.5 shared contracts (WP0). Rust: src-tauri/src/load_settings.rs, dto.rs,
// share/mod.rs, crates/runtime/src/llama/stage.rs. -------------------------------------

/** A llama.cpp backend, as the runtime names it. */
export type BackendKind = "cpu" | "vulkan" | "cuda" | "rocm" | "metal";

/** Why a load failed (crates/runtime/src/llama/failure.rs). */
export type LoadFailure =
  | { code: "out_of_memory" }
  | { code: "invalid_device"; device: string }
  | { code: "missing_runtime_dll" }
  | { code: "port_in_use" }
  | { code: "model_file_invalid" }
  // The file names a kind of model this version's runner has not learned: an update may help.
  | { code: "unknown_architecture" }
  | { code: "context_too_large" }
  // [0.0.7 P2] The model loaded, its image file could not be read.
  | { code: "image_file_invalid" }
  | { code: "speedup_file_invalid" }
  | { code: "unknown" };

/** One step of loading a model, or a transition between attempts. */
export type LoadStage =
  | { kind: "starting" }
  | { kind: "readingModel" }
  | { kind: "readingImageReader" }
  | { kind: "readingSpeedUp" }
  | { kind: "loading" }
  | { kind: "restarting"; attempt: number; max: number }
  | { kind: "retryingWithoutSaveMemory"; backend: BackendKind }
  | { kind: "retryingWithLessGpu"; backend: BackendKind; custom?: boolean; chosenLayers?: number }
  | { kind: "steppingDown"; from: BackendKind; to: BackendKind; reason: LoadFailure }
  | { kind: "retryingWithoutFastAttention"; backend: BackendKind }
  // [0.0.7 P2] Loaded again without its image file, which could not be read (also listed when a
  // load leaves out one remembered as unreadable).
  // [0.0.7 P2] `memory`: left out because there was not enough memory for it too (the file is fine).
  | { kind: "retryingWithoutImageFile"; memory?: boolean }
  // [0.6.0 D1.4c] Loaded again with n-gram speculation after its speed-up file could not be read.
  | { kind: "retryingWithoutSpeedUp" };

/** "Use the graphics card": All of it, As much as fits, Don't use it. */
export type GpuUse = "all" | "fit" | "off";
/** "How long it may think"; `noLimit` is shown as "Default". */
export type ThinkingLimit = "noLimit" | "short" | "medium" | "long";

/** One model's "How much it can remember": same as default, Automatic, or a size. */
export type ContextChoice = "default" | "auto" | { fixed: number };
/** A context choice after the defaults: Automatic or a size. */
export type ContextSize = "auto" | { fixed: number };
export type GpuChoice = "default" | GpuUse;
/** An on/off setting of one model (Save memory, Keep the model in memory, Faster replies). */
export type Toggle = "default" | "on" | "off";
/** "Which graphics card": `named` holds the probe's device name (never shown). */
export type DeviceChoice = "default" | "auto" | { named: string };
export type ThinkingChoice = "default" | ThinkingLimit;

/** [0.6.0 C17] "How it answers" overrides for one local model. Absent when unset. */
export interface SamplingChoice {
  temperature?: number;
  avoidRepeating?: boolean;
}

/** [0.6.0 C17] Recommended temperature shown as advice (never sent automatically). */
export interface RecommendedTemp {
  temperature: number;
  from: "maker" | "model";
}

/** [0.6.0 C17] Temperature in effect when nothing is chosen in "How it answers". */
export interface InEffectTemp {
  temperature: number;
  from: "profile" | "model";
}

/** [0.6.5 C23] Model chat format override: Automatic (the file's own template) or a checked built-in name. */
export type ChatFormat = "automatic" | { builtin: string };

/** One model's overrides; every field "default" means "Same as default (…)". */
export interface ModelLoadSettings {
  context: ContextChoice;
  gpu: GpuChoice;
  saveMemory: Toggle;
  keepInMemory: Toggle;
  device: DeviceChoice;
  thinkingLimit: ThinkingChoice;
  /** 0.5.0 D1: Faster replies, a launch setting like Save memory (changing it reloads the model). */
  fasterReplies: Toggle;
  /** 0.0.6 item 6: Fine control; absent means every field "auto". */
  fine?: FineControl;
  /** 0.6.0 C17: "How it answers" (temperature and Avoid repeating); absent means unset. */
  sampling?: SamplingChoice;
  /** 0.6.5 C23: Model chat format override; absent means "automatic". */
  chatFormat?: ChatFormat;
}

/** Why the loaded context is the size it is (the ready line's reason). */
export type ContextSource = "automatic" | "modelSetting" | "defaultSetting" | "trainedLimit";

/** What a load uses after overrides, defaults, projector, trained-length cap and Automatic. */
export interface ResolvedLoad {
  /** Tokens to launch with (Automatic's number when `ctxChoice` is "auto"). */
  ctx: number;
  ctxChoice: ContextSize;
  ctxSource: ContextSource;
  gpu: GpuUse;
  saveMemory: boolean;
  keepInMemory: boolean;
  thinkingLimit: ThinkingLimit;
  backend: string | null;
  device: string | null;
  mmproj: string | null;
  /** 0.0.6 item 6: the Fine control values that reach the command line. */
  fine: FineLaunch;
  /** 0.5.0 D1: what Faster replies comes to. `ngram` guesses from text already in the chat;
   *  `mtp` (a model's own guessing head, with or without a separate file) is for a later step. */
  speculation: Speculation;
  /** 0.6.5 C23: checked built-in chat template name to pass via --chat-template, or null for automatic. */
  chatTemplate?: string | null;
}

/** How the engine guesses ahead (src-tauri: `runtime::Speculation`, tagged by `kind`). */
export type Speculation = { kind: "none" } | { kind: "ngram" } | { kind: "mtp"; file: string | null };

export interface ContextOption {
  choice: ContextSize;
  /** Tokens it means now (Automatic's number for "auto"; 0 when nothing fits). */
  tokens: number;
  fit: Verdict;
}

export interface GpuOption {
  gpu: GpuUse;
  fit: Verdict;
}

/** A device for "Which graphics card"; label it from description and memory, never `name`. */
export interface DeviceOption {
  name: string;
  description: string;
  totalMib: number;
  freeMib: number;
  recommended: boolean;
}

/** Everything the model settings panel shows about one model file (`model_load_info`). */
export interface ModelLoadInfo {
  /** The kind the file's own header names; absent when it could not be read. */
  architecture?: string | null;
  /** False when this version's model runner cannot open the file: the panel then gives no
   *  memory verdict. Null or left out: not known (or a development engine that may know more). */
  architectureSupported?: boolean | null;
  /** With `architectureSupported` false: why no update would change it. */
  cantOpenWhy?: CantOpenWhy | null;
  path: string;
  fileName: string;
  sizeBytes: number;
  trainedCtx: number | null;
  thinking: boolean;
  vision: boolean;
  overrides: ModelLoadSettings;
  defaults: LocalModelSettings;
  resolved: ResolvedLoad;
  fit: Verdict | null;
  /** Not even the shortest memory fits ("Too large for this computer…"). */
  tooLarge: boolean;
  /** Automatic first, then sizes up to the trained length. */
  contextOptions: ContextOption[];
  /** In the order all, fit, off. */
  gpuOptions: GpuOption[];
  devices: DeviceOption[];
  loaded: boolean;
  olderSettingsLoaded: boolean;
  /** Automatic's number for the current load, when loaded with Automatic. */
  autoCtx: number | null;
  /** 0.0.6 item 6: what Fine control may offer for this file on this computer. */
  fineFacts: FineFacts;
  /** 0.0.6 item 6: the instant estimate of where the model goes with these choices. */
  picture: OffloadPreview;
  /** 0.6.0 C17: maker's recommended temperature (from catalog) or loaded model's default. */
  recommended?: RecommendedTemp | null;
  /** 0.6.0 C17: temperature in effect when nothing is chosen (Model check profile, else loaded model's default). */
  inEffect?: InEffectTemp | null;
  /** 0.6.0 D1.4b: Installed model row id (for speed-up file commands). */
  modelId?: number | null;
  /** 0.6.0 D1.4b: Offered `mtp-*.gguf` speed-up file from saved listing or catalog. */
  speedupOffer?: SpeedupOffer | null;
  /** 0.6.0 D1.4b: Usable speed-up file on disk beside this model, if any. */
  speedupPath?: string | null;
  /** 0.6.0 D1.4b: Size in bytes of the usable speed-up file on disk (0 when none). */
  speedupBytes?: number;
  /** 0.6.0 D1.4c: True when a speed-up file on disk failed last time. */
  speedupUnreadable?: boolean;
  /** 0.6.0 D5.2a: Measured reply and prompt speeds per engine. */
  measuredSpeed?: MeasuredSpeed | null;
  /** 0.6.5 C23: Checked built-in chat format names offered in More options. */
  chatFormats?: string[];
}

/** What is using the local model now (D3). */
export interface ModelBusy {
  chatTurns: number;
  modelChecks: number;
  otherApps: number;
  pairedComputers?: number;
}

/** One model to compare: exactly one of these shapes. */
export type CompareItem = { catalogId: string } | { repo: string; file: string } | { installedPath: string };

export interface LicenseFacts {
  name: string;
  url: string | null;
}

/** From the signed catalog ("From the publisher's model card"); exact matches only. */
export interface CatalogFacts {
  id: string;
  name: string;
  /** Verbatim quote, at most two sentences. */
  summary: string | null;
  /** The publisher's model card URL. */
  source: string | null;
  /** Keys: chat, writing, coding, reasoning, math, tools, images, long-documents, languages, speed. */
  goodAt: string[];
  publisher: string | null;
  parameters: number | null;
  activeParameters: number | null;
  languages: string[];
  released: string | null;
  capabilities: string[];
  license: LicenseFacts | null;
}

/** Shown only under "The uploader says this is made from <base model>. That model's publisher says:". */
export interface BaseModelFacts {
  baseModel: string;
  catalog: CatalogFacts;
}

/** What the Hugging Face uploader lists (sanitised, capped). */
export interface HubFacts {
  repo: string;
  author: string | null;
  pipelineTag: string | null;
  baseModel: string | null;
  languages: string[];
  license: LicenseFacts | null;
  tags: string[];
  downloads: number | null;
  likes: number | null;
  lastModified: string | null;
  gated: boolean;
  cardUrl: string;
}

/** From the GGUF header. */
export interface FileFacts {
  architecture: string | null;
  /** Whether this version's model runner knows the file's kind; false: it cannot open the
   *  file yet, so no "will it fit" verdict is given. Null or left out: not known. */
  engineKnows?: boolean | null;
  /** With `engineKnows` false: why no newer version would change it (not for chat, or an
   *  early layout of the file). */
  cantOpenWhy?: CantOpenWhy | null;
  /** Task RW3: a repository's file whose own first bytes could not be read now, or named no
   *  kind: no "will it fit" verdict yet, as its row on the page says "Not checked yet". */
  fileUnread?: boolean;
  parameters: number | null;
  contextLength: number | null;
  tools: boolean;
  thinking: boolean;
  vision: boolean;
  moe: boolean;
  quantization: string | null;
  /** Mixture of experts only: experts in the file, and experts used per token. */
  expertCount: number | null;
  expertUsedCount: number | null;
  /** Mixture of experts only: parameters used at a time, when known. */
  activeParameters: number | null;
}

export type YourResultKind = "modelCheck" | "benchmark";

/** One of the user's own results with this file ("Your results"). */
export interface YourResult {
  kind: YourResultKind;
  /** Profile key or benchmark run id. */
  id: string;
  /** Milliseconds since 1970. */
  at: number;
  backend: string | null;
  passed: number;
  total: number;
}

export type CompareProblem = "offline" | "rateLimited" | "gated" | "notFound" | "failed";

/** Everything known about one model to compare (`compare_facts`). */
export interface CompareFacts {
  item: CompareItem;
  title: string;
  file: string | null;
  quant: string | null;
  sizeBytes: number | null;
  installedPath: string | null;
  /** The context the fit was checked at. */
  ctx: number;
  fit: FitResult | null;
  catalog: CatalogFacts | null;
  baseCatalog: BaseModelFacts | null;
  hub: HubFacts | null;
  fileFacts: FileFacts | null;
  results: YourResult[];
  problem: CompareProblem | null;
}

/** One catalog entry for Suggested models (`catalog_list`). */
export interface CatalogListEntry {
  catalog: CatalogFacts;
  repo: string;
  file: string;
  quant: string;
  sizeBytes: number;
  fit: FitResult | null;
  installedPath: string | null;
  results: YourResult[];
  /** [0.4.0] The catalog's own estimate says it fits this computer. */
  fits: boolean;
  /** [0.4.0] Exactly one entry (the first that fits) is the top pick; none when nothing fits. */
  topPick: boolean;
  /** [0.4.0] The licence's SPDX id; words.ts puts it in plain words. */
  licenceId: string;
}

/** The Other apps page (`share_status`). */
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

// ---- 0.0.6 item 6 (WP10e; Rust: src-tauri/src/load_settings.rs, offload.rs, usage_cmd.rs,
// dto.rs, crates/runtime launch.rs). Usage view and Fine control. -------------------------

/** "Layers on the graphics card": Automatic or a number of llama.cpp's units. */
export type LayersChoice = "auto" | { count: number };
/** "Expert parts on the processor". */
export type ExpertsChoice = "auto" | "all" | { firstLayers: number };
/** "Conversation memory on the graphics card": Automatic (yes) or computer memory. */
export type KvPlace = "auto" | "computerMemory";
export type ThreadsChoice = "auto" | { count: number };
export type FastAttention = "auto" | "on" | "off";
/** "Leave free on the graphics card"; Automatic is 1 GB. */
export type LeaveFree = "auto" | { mib: 512 | 2048 | 4096 };

/** One model's Fine control (every field "auto" means "what the app does without it"). */
export interface FineControl {
  layers: LayersChoice;
  experts: ExpertsChoice;
  kv: KvPlace;
  threads: ThreadsChoice;
  fastAttention: FastAttention;
  leaveFree: LeaveFree;
}

/** Fine control as launch arguments (only what reaches the command line). */
export interface FineLaunch {
  gpuLayers: number | null;
  expertsOnCpu: "none" | "all" | { firstLayers: number };
  kvInComputerMemory: boolean;
  threads: number | null;
  flashAttn: "auto" | "on" | "off";
  fitMarginMib: number | null;
}

/** What Fine control may offer for one model file on this computer. */
export interface FineFacts {
  /** Block count + 1 ("of 41 layers"); null without a readable header. */
  units: number | null;
  /** Block count when the model is a mixture of experts, else null. */
  expertLayers: number | null;
  /** Logical processors of this computer. */
  threads: number;
  /** A graphics device is known for this load. */
  graphics: boolean;
  /** Apple graphics (one memory shared with the processor). */
  apple: boolean;
  /** Apple: the most Apple graphics may use. */
  graphicsLimitBytes: number | null;
}

/** Memory a model needs, in bytes, by part. */
export interface Parts {
  model: number;
  context: number;
  compute: number;
  imageReader: number;
}

/** One memory bar of the picture (bytes). */
export interface MemoryBar {
  name: string;
  totalBytes: number;
  freeBytes: number;
  /** The free figure counts the loaded model as unloaded. */
  freeAfterUnload: boolean;
  otherBytes: number;
  need: Parts;
  /**
   * What the saved copies of a long chat may take besides, later (computer memory only;
   * 0.0.7). Not in `need`: they build up during a chat. Absent from older answers: 0.
   */
  copiesBytes?: number;
}

export type PictureSource =
  | { kind: "measured" }
  | {
      kind: "estimate";
      why: "quick" | "noTool" | "failed" | "timedOut" | "notReadable";
      /** Set with "noTool". */
      backend?: BackendKind;
    };

/** The picture's detail of "will it fit?" (placement::judge). */
export type Fits = "fits" | "tight" | "partial" | "wontFitGraphics" | "wontFitAtAll";

/** "Where the model goes" before loading, for one set of choices. */
export interface OffloadPreview {
  /** The choices it answers (the webview drops stale answers). */
  key: string;
  source: PictureSource;
  unified: boolean;
  units: number | null;
  layersOnGraphics: number;
  layersAbout: boolean;
  /** Expert layers whose expert parts run on the processor (the effective count). */
  expertLayersOnProcessor: number | null;
  /** Null on the processor only, and on a Mac. */
  graphics: MemoryBar | null;
  computer: MemoryBar;
  /** Apple: the marker on the single bar. */
  graphicsLimitBytes: number | null;
  mark: Verdict;
  fits: Fits;
  custom: boolean;
  /**
   * Not even one saved copy of a long chat fits what the computer has left (0.0.7): the mark
   * is yellow at most for that; the computer bar's `copiesBytes` says how much.
   */
  copiesShort?: boolean;
  /** The computer's free memory could not be read: its bar has no free figure. */
  computerUnknown?: boolean;
}

/** Where the loaded model went (the ready line's memory report). */
export interface Placement {
  graphics: { name: string; use: Parts } | null;
  computer: Parts;
  units: number | null;
  /** Null: only amounts are known. */
  layersOnGraphics: number | null;
  expertLayersOnProcessor: number | null;
  layersAbout: boolean;
  custom: boolean;
}

/** Why a usage figure is not shown. */
export type UsageGap = "noGraphicsCard" | "systemGivesNone" | "notReadHere" | "readFailed";
export type Reading<T> = { kind: "value"; value: T } | { kind: "measuring" } | { kind: "notAvailable"; why: UsageGap };

/** This computer's usage now (`usage_now`), read on this computer only. */
export interface UsageNow {
  graphics: Reading<{
    name: string;
    busyPercent: Reading<number>;
    memoryUsedBytes: Reading<number>;
    memoryTotalBytes: number | null;
  }>;
  processorPercent: Reading<number>;
  /** Logical processors. */
  threads: number;
  memory: Reading<{ usedBytes: number; totalBytes: number }>;
  /** Apple silicon: graphics memory is computer memory. */
  unified: boolean;
}

// ---- Chat export (0.5.0 C2.1) ------------------------------------------------

export interface ExportOptions {
  attachments: boolean;
  reasoning: boolean;
  tools: boolean;
}

export type ExportFormat = "markdown" | "html";

export interface ExportWords {
  you: string;
  assistant: string;
  thinking: string;
  tool: string;
  sources: string;
  artifacts: string;
  model: string;
  started: string;
  attached: string;
  notKept: string;
  pictureTooBig: string;
  appFolder: string;
  untitled: string;
  allFolder: string;
  toolNames: Record<string, string>;
}

export interface FailedChat {
  chatId: number;
  title: string;
}

export interface ExportAllReport {
  folder: string;
  saved: number;
  failed: FailedChat[];
}

export interface ExportProgress {
  done: number;
  total: number;
}

// ---- Network contact list (0.6.0 E6.4) --------------------------------------

export interface NetworkContactDto {
  atMs: number;
  reason: string;
  scheme: string;
  host: string;
  port: number;
  count: number;
}

// ---- Connect Parts 1 & 2: My computers (0.6.0 CN1.9, 0.6.5 CN2.1–CN2.2) ----

export type ConnectRelayKind = "off" | "n0" | "own";
export type ConnectRelayRegion = "use1" | "usw1" | "euc1" | "aps1";
export type ConnectRelayState = "off" | "connecting" | "ready" | "failed";
export type ConnectRelayFailure =
  | "relay_unreachable"
  | "relay_refused"
  | "relay_certificate"
  | "relay_bad_address";

export interface ConnectRelayDto {
  kind: ConnectRelayKind;
  region?: ConnectRelayRegion | null;
  url?: string | null;
  state: ConnectRelayState;
  failure?: ConnectRelayFailure | null;
}

export type ConnectRoute = "lan" | "direct" | "relay";

export interface ChatComputerMark {
  name: string;
  route: ConnectRoute;
}

export type ConnectStateKind = "off" | "ready" | "blocked";
export type ConnectBlockedReason = "localNetwork" | "publicProfile" | "firewall";
export type ConnectLinkState =
  | "off"
  | "connecting"
  | "connected"
  | "unreachable"
  | "notSharing"
  | "notAllowed"
  | "removed"
  | "newer"
  | "older";
export type ConnectPairReason =
  | "expired"
  | "wrong"
  | "used"
  | "declined"
  | "timedOut"
  | "tooManyTries"
  | "tooManyCodes"
  | "notGenuine"
  | "unreachable"
  | "newerCode"
  | "tooManyComputers"
  | "keychain"
  | "relay_needed";

export interface QrMatrixDto {
  size: number;
  cells: string;
}

export interface PairWindowDto {
  qr: QrMatrixDto;
  text: string;
  code: string;
  expiresAt: number;
}

export interface ConnectLoadedModelDto {
  name: string;
  ctx: number;
}

export interface ConnectLoadableModelDto {
  key: string;
  name: string;
  sizeGb: number;
}

export interface DeviceLinkDto {
  state: ConnectLinkState;
  route?: ConnectRoute | null;
  model?: ConnectLoadedModelDto | null;
  loading: boolean;
  busyHere: boolean;
  queue: number;
  canLoad?: ConnectLoadableModelDto[] | null;
}

export interface DeviceDto {
  id: string;
  name: string;
  pairedAt: string;
  canUseMine: boolean;
  iUseTheirs: boolean;
  relay?: string | null;
  link: DeviceLinkDto;
}

export interface UsingNowDto {
  name: string;
}

export interface ConnectStatus {
  sharing: boolean;
  name: string;
  allowRemoteLoad: boolean;
  autoStopMinutes: number;
  keepAwake: boolean;
  state: ConnectStateKind;
  blockedReason?: ConnectBlockedReason | null;
  relay: ConnectRelayDto;
  thisId?: string | null;
  devices: DeviceDto[];
  window?: PairWindowDto | null;
  usingNow: UsingNowDto[];
  firstNoticeSeen?: boolean;
  relayNoticeSeen?: boolean;
}

export interface NearbyPairComputerDto {
  id: string;
  name: string;
}

export interface PairResultDto {
  ok: boolean;
  name?: string | null;
  check?: string | null;
  reason?: ConnectPairReason | null;
  relay?: string | null;
}

export interface PairRequestEvent {
  name: string;
  check: string;
}

export interface ScanFrameResult {
  text: string | null;
  newer?: boolean;
}

export interface LoadOnResult {
  ok: boolean;
  reason?: string | null;
}

export interface ConnectOptionsPatch {
  allowRemoteLoad?: boolean;
  autoStopMinutes?: number;
  keepAwake?: boolean;
}

export interface ConnectRelayArgs {
  kind: ConnectRelayKind;
  region?: ConnectRelayRegion;
  url?: string;
}

// ---- Start notices (0.6.5 A1.7) ----------------------------------------------

export interface CrashMarker {
  at: number;
  version: string;
}

export interface Shortlist {
  names: string[];
  more: number;
}

export interface ServiceLine {
  name: string;
  address: string;
}

export type RestoreFailedWhy = "keychain" | "incomplete" | "unreadable" | "partial";

export type StartNotice =
  | { kind: "fromCopy"; copyDate: string; damagedName: string }
  | { kind: "fresh"; damagedName: string }
  | {
      kind: "fromBackup";
      backupDate: string;
      newServices: ServiceLine[];
      newServicesMore: number;
      serversOff: Shortlist;
      serversKeys: Shortlist;
      keysCleared: Shortlist;
      foldersDropped: number;
      pathsCleared: number;
      keptExisting: number;
      notPlaced: number;
    }
  | { kind: "restoreFailed"; why: RestoreFailedWhy };

export interface StartNoticesDto {
  crashed: CrashMarker | null;
  notices: StartNotice[];
  dbProblem: boolean;
}

// ---- Full backup & restore (0.6.5 C2 step 2) ---------------------------------

export interface BackupInfo {
  createdAt: string;
  appVersion: string;
  chats: number;
  voices: number;
  bytes: number;
  includesGallery: boolean;
  tooNew: boolean;
}

export interface BackupInspectResult {
  token: string;
  info: BackupInfo;
}

export interface BackupOverview {
  galleryBytes: number | null;
  galleryFiles: number;
}

export interface BackupResult {
  path: string;
  bytes: number;
  files: number;
  missing: number;
}

export interface BackupProgress {
  done: number;
  total: number;
}

// ---- Saved prompts & MCP prompts/resources (0.6.5 C5) ------------------------

export interface SavedPrompt {
  id: string;
  name: string;
  text: string;
  modelRef?: string | null;
  systemPrompt?: string | null;
  tools?: string[] | null;
  starterKey?: string | null;
}

export interface McpPromptArgument {
  name: string;
  description?: string | null;
  required: boolean;
}

export interface McpPromptInfo {
  server: string;
  name: string;
  title?: string | null;
  description?: string | null;
  arguments: McpPromptArgument[];
}

export interface McpPromptPreview {
  previewId: string;
  server: string;
  name: string;
  title?: string | null;
  text: string;
  truncated: boolean;
}

export interface McpResourceInfo {
  server: string;
  uri: string;
  name: string;
  title?: string | null;
  description?: string | null;
  mimeType?: string | null;
}

export interface McpResourcePreview {
  previewId: string;
  server: string;
  uri: string;
  name: string;
  text: string;
  truncated: boolean;
}

export interface McpSendItem {
  previewId: string;
}

// ---- Projects (0.6.5 C3) -----------------------------------------------------

export interface Project {
  id: number;
  name: string;
  folder: string | null;
  defaultModelRef: string | null;
  folded: boolean;
  chats: number;
  /** [0.6.5 C3.9] Library id when the project has its own library (C1). */
  libraryId?: number | null;
}

export interface ProjectPatch {
  name?: string;
  defaultModelRef?: string | null;
  folded?: boolean;
  ownLibrary?: boolean;
}

// ---- Ask my folder / Library (0.6.5 C1) --------------------------------------

export type LibraryState = "idle" | "reading" | "waitingForReply" | "paused" | "needsModel";

export type LibraryModel =
  | { state: "notOffered" }
  | { state: "offered"; name: string; size: number }
  | { state: "downloading"; pct: number }
  | { state: "ready"; name: string; size: number; dev: boolean };

export interface FolderRow {
  id: number;
  name: string;
  path: string;
  ready: number;
  skipped: number;
  failed: number;
  missing: boolean;
}

export interface LibraryStatus {
  libraryId: number;
  model: LibraryModel;
  reranker: LibraryModel;
  folders: FolderRow[];
  state: LibraryState;
  done: number;
  total: number;
  passages: number;
  lastCheckedAt: number | null;
}

export interface LibraryFile {
  docId: number;
  folderName: string;
  relPath: string;
  kind: string;
  state: "skipped" | "failed";
  reason: string | null;
}

export interface AddFolderResult {
  added: boolean;
  refused: "broad" | "own" | "overlap" | null;
}

export interface LibraryChangedEvent {
  state: LibraryState;
  done: number;
  total: number;
}

export interface CreatedLibrary {
  id: number;
}

/** [0.6.5 E3.6] Global OS terminal confinement state. */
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
export type { HardwareLine } from "../components/studio/types";






