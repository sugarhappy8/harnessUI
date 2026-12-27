// Model manager, Hugging Face search, downloads, installed models, and comparison DTOs.

import type { ErrorInfo } from "./common";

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
  /** The id of the upscaler this group downloads (`hf:<owner>/<repo>:<file>`), so two of one file
   *  name in a repository keep apart; `null` for any other group, left out by a backend that does
   *  not say. */
  upscalerId?: string | null;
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

/** [0.7.0 B19] Category in Settings -> Models and disk (`disk_overview`). */
export type DiskKind = "chat" | "pictures" | "voice" | "speech";

/** [0.7.0 B19] One model, LoRA, or upscaler row in `disk_overview`. */
export interface DiskItem {
  id: string;
  name: string;
  sizeBytes: number;
  shared: boolean;
  outside: boolean;
  lastUsedAt: number | null;
  lastUseRecorded: boolean;
  inUse: boolean;
  lora: boolean;
  upscaler: boolean;
}

/** [0.7.0 B19] One category group in `disk_overview`. */
export interface DiskGroup {
  kind: DiskKind;
  bytes: number;
  items: DiskItem[];
}

/** [0.7.0 B19] Complete disk usage overview returned by `disk_overview`. */
export interface DiskOverview {
  modelsDir: string;
  freeBytes: number | null;
  totalBytes: number;
  otherBytes: number;
  groups: DiskGroup[];
}


