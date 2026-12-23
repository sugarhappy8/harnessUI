// Voice's types (0.3.0): the Voice contract, word for word. The Rust DTOs in
// src-tauri/src/voice/dto.rs serialise to exactly these shapes (camelCase; a Rust `Option` is
// `null`). Both sides of the wire are built against the contract, so a name changed here must
// change there too. `ErrorInfo` and `Licence` are the app's existing types.
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import type { Licence } from "../studio/types";

// ---- models and their verdicts ------------------------------------------------------------

/** Why a model cannot run in Voice. */
export type CantRunReason = "noSpeechPart" | "newerEngine" | "songs" | "liveOnly" | "noBackbone" | "notRead";

/** What Voice can do with a model, read from its two files' headers, never from a name. */
export type VoiceVerdict =
  | { kind: "works"; family: string; familyName: string; clones: boolean; tried: boolean }
  | { kind: "cantRun"; reason: CantRunReason; projector: string | null };

/** An installed voice model. */
export interface VoiceModel {
  /** "catalog:<id>", "repo:<sha16>" or "local:<sha16>". */
  id: string;
  name: string;
  /** The projector type, e.g. "kokoro". */
  family: string;
  /** "Kokoro". */
  familyName: string;
  clones: boolean;
  tried: boolean;
  /** Built-in voices; `null` until the model has been loaded once. */
  voices: string[] | null;
  defaultVoice: string | null;
  /** Language codes; empty when unknown. */
  languages: string[];
  sizeBytes: number;
  source: "catalog" | "search" | "import";
}

/** One of the suggested models of the catalog. */
export interface SuggestedVoiceModel {
  catalogId: string;
  name: string;
  familyName: string;
  repo: string;
  clones: boolean;
  voicesNote: string;
  languagesNote: string;
  why: string;
  sizeBytes: number;
  licence: Licence;
  /** The `VoiceModel` id when it is installed. */
  installedId: string | null;
  /** The download group while it downloads. */
  downloadGroup: string | null;
  /** Marked as the quickest suggested voice for Talk (0.7.0 D8.2b). */
  talk: boolean;
}

export interface VoiceModels {
  installed: VoiceModel[];
  suggested: SuggestedVoiceModel[];
}

// ---- voices and clips ---------------------------------------------------------------------

/** A voice the person made. */
export interface Voice {
  id: string;
  name: string;
  language: string | null;
  transcript: string | null;
  seconds: number;
  createdAt: string;
}

/** The voice to speak with: one the person made, one of the model's own, or the model's default. */
export type VoiceChoice = { kind: "own"; voiceId: string } | { kind: "builtIn"; name: string } | { kind: "default" };

export interface VoiceClip {
  id: string;
  /** Keep only an update with a higher seq. */
  seq: number;
  text: string;
  firstLine: string;
  modelId: string | null;
  modelName: string;
  /** "Mira", "af_heart", "Mira, Tom", or "voice deleted". */
  voiceLabel: string;
  state: "working" | "done" | "stopped" | "failed";
  piecesDone: number;
  piecesTotal: number;
  seconds: number;
  error: ErrorInfo | null;
  notes: string[];
  createdAt: string;
}

export interface VoiceClipsPage {
  clips: VoiceClip[];
  next: string | null;
}

/** What deleting a clip did with its sound file (Task RW1): a clip made in an earlier Voice
 *  folder keeps its file there, so the delete finds none in the Voice folder (`notFound`). */
export interface VoiceClipDeleted {
  sound: "removed" | "noSound" | "notFound" | "notRemoved";
}

// ---- preferences and the engine -----------------------------------------------------------

/** *How long a pause ends my turn* in Talk (0.5.0 A8.2). The backend keeps the choice; the
 *  webview turns it into the voice-end detector's timings (`talkPauseVad`, src/lib/talk/vad.ts).
 *  Not `TalkPause`, which is the store's word for why Talk is paused (src/store/talk.ts). */
export type TalkPausePref = "short" | "normal" | "long";

export interface VoicePrefs {
  prefsVersion: number;
  defaultModelId: string | null;
  defaultVoice: VoiceChoice;
  readAloud: boolean;
  /** 0.75 to 1.5. */
  readSpeed: number;
  /** 0 to 60, 0 = until quit. */
  keepLoadedMinutes: number;
  runOn: "auto" | "processor";
  folder: string | null;
  /** Normal for settings saved before it existed. */
  talkPause: TalkPausePref;
  /** Dismissed the "Name:" multi-speaker tip in Voice composer (0.7.0 C11). */
  voiceNamesHintClosed: boolean;
  /** *Read aloud on* (0.7.0 CN3): a paired computer's id, or `null` for this computer. */
  readOn: string | null;
}

export type VoicePrefsPatch = Partial<Omit<VoicePrefs, "prefsVersion">>;

/** Why Voice runs on the processor although this computer has a graphics card. */
export type ProcessorNote = "chatFillsCard" | "studioWorking" | "cardFailed";

export interface VoiceEngineStatus {
  state: "stopped" | "starting" | "ready" | "failed";
  modelId: string | null;
  onProcessor: boolean;
  note: ProcessorNote | null;
  error: ErrorInfo | null;
  /** A read aloud for another voice model waits for the clip being made to have all its pieces
   *  (Task RW1). */
  behindClip: boolean;
}

// ---- making a voice -----------------------------------------------------------------------

export interface ReferenceFile {
  index: number;
  name: string;
  seconds: number;
  /** At most 1000 values from 0 to 1. */
  peaks: number[];
  error: string | null;
}

/** A stretch of one file, in seconds within that file. */
export interface ReferencePart {
  file: number;
  start: number;
  end: number;
}

export interface ReferenceAnalysis {
  files: ReferenceFile[];
  picked: ReferencePart[];
  speechSeconds: number;
  problem: string | null;
}

export interface NewVoice {
  name: string;
  language: string | null;
  transcript: string | null;
  paths: string[];
  parts: ReferencePart[];
  consentVersion: number;
}

export interface Consent {
  version: number;
  text: string;
  warning: string;
}

// ---- Get models ---------------------------------------------------------------------------

export interface VoiceSearchResult {
  repo: string;
  downloads: number;
  likes: number;
  updated: string | null;
  licence: string | null;
  gated: boolean;
  /** `null` = not read yet. */
  verdict: VoiceVerdict | null;
}

export interface VoicePair {
  backbone: string;
  mmproj: string;
  sizeBytes: number;
  label: string;
  fit: "comfortable" | "tight" | "tooBig" | "unknown";
  /** The installed model made from exactly this pair, when there is one (Task WW1): another
   *  pair of the repository installed leaves this one to download. */
  installedId: string | null;
}

export interface VoiceRepoDetail {
  repo: string;
  revision: string;
  verdict: VoiceVerdict;
  pairs: VoicePair[];
  chosen: number | null;
  licence: Licence | null;
  gated: boolean;
}

export interface VoiceFilesInspection {
  backbone: string | null;
  mmproj: string | null;
  verdict: VoiceVerdict;
  name: string;
  sizeBytes: number;
  insideModels: boolean;
}

// ---- downloads ----------------------------------------------------------------------------

/** A download group as the contract extends it: the existing `download-progress` event carries
 *  the app's `DownloadGroup`, which gains `voiceModelId`, the id of the voice model the group
 *  downloads, and the paths of its two files in their repository (Task X1: two searched voice
 *  models of one name read apart by them); each `null`, or left out by an older backend, for
 *  any other group. */
export type VoiceDownloadGroup = DownloadGroup & {
  voiceModelId?: string | null;
  voiceBackbone?: string | null;
  voiceMmproj?: string | null;
};

// ---- folder ownership (0.7.0 D8.3) --------------------------------------------------------

export interface VoiceFolderOwner {
  state: "ours" | "other" | "unclaimed";
  since?: string;
}

// ---- long documents / audiobooks (0.7.0 C21) ----------------------------------------------

export interface VoiceBookPronunciation {
  from: string;
  to: string;
}

export interface VoiceBookChapter {
  id: string;
  idx: number;
  title: string;
  chars: number;
  skipped: boolean;
  state: "pending" | "working" | "done" | "failed";
  partsDone: number;
  partsTotal: number;
  seconds: number;
}

export interface VoiceBook {
  id: string;
  title: string;
  sourceName: string;
  modelId: string | null;
  modelName: string;
  voiceLabel: string;
  state: "draft" | "working" | "paused" | "done" | "stopped" | "failed";
  pronunciations: VoiceBookPronunciation[];
  chapters: VoiceBookChapter[];
  partsDone: number;
  partsTotal: number;
  totalSeconds: number;
  error: ErrorInfo | null;
  createdAt: string;
  updatedAt: string;
}

export interface VoiceBookChapterPatch {
  id: string;
  title?: string;
  text?: string;
  skipped?: boolean;
}

export interface VoiceBookUpdatePatch {
  title?: string;
  modelId?: string;
  voice?: VoiceChoice;
  pronunciations?: VoiceBookPronunciation[];
  chapters?: VoiceBookChapterPatch[];
}
