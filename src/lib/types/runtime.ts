// Local runtime, backends, providers, model load settings, fine control, usage, updates, notices, and backup DTOs.

import type { ErrorInfo, ThinkingLimit } from "./common";
import type { CantOpenWhy, MeasuredSpeed, SpeedupOffer, Verdict } from "./models";

export type RuntimeState = "stopped" | "starting" | "ready" | "stopping" | "failed";

/** [0.6.5 D3.2] Why a local chat model was unloaded. */
export type UnloadReason = { kind: "user" } | { kind: "idle"; minutes: number };

/** Live state of splitting a local chat model across two paired computers. */
export type SplitState = "connecting" | "active" | "fallback";

/** Why a model load fell back to this computer instead of splitting with a peer. */
export type SplitFallbackReason =
  | "unreachable"
  | "modelLoaded"
  | "notAllowed"
  | "notSharing"
  | "engineMismatch"
  | "busy"
  | "failed";

/** Auto-balanced split allocation status reported alongside `RuntimeStatus`. */
export interface SplitStatus {
  state: SplitState;
  peerName: string;
  localPercent?: number | null;
  remotePercent?: number | null;
  localFreeBytes?: number | null;
  remoteFreeBytes?: number | null;
  fallbackReason?: SplitFallbackReason | null;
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
  /** Auto-balanced two-computer model split state while connecting, loading, ready, or after fallback. */
  split?: SplitStatus | null;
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

export interface DiagnosticsReport {
  text: string;
  savedTo: string | null;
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
  // `memory`: left out because there was not enough memory for it too (the file is fine).
  | { kind: "retryingWithoutSpeedUp"; memory?: boolean };

/** "Use the graphics card": All of it, As much as fits, Don't use it. */
export type GpuUse = "all" | "fit" | "off";
/** "How long it may think"; `noLimit` is shown as "Default". */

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

