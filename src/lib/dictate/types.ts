// Speaking instead of typing (0.4.0): the shapes the dictation commands answer, as
// src-tauri/src/dictate/dto.rs writes them.
import type { Licence } from "../../components/studio/types";

/** What `dictate_status` answers. */
export interface DictateStatus {
  /** The speech model the catalog offers; `null` when it offers none this build can use. */
  offer: DictateOffer | null;
  /** The speech model on this computer; `null` until one is. */
  installed: DictateInstalled | null;
  /** The offered model's download, not finished yet (a paused or failed one too). */
  downloadGroup: string | null;
}

/** The catalog's speech model, as Voice → Get models shows it. */
export interface DictateOffer {
  catalogId: string;
  name: string;
  why: string;
  languagesNote: string;
  /** Both files together. */
  sizeBytes: number;
  /** `owner/name` on Hugging Face. */
  repo: string;
  licence: Licence;
}

/** The speech model on this computer. */
export interface DictateInstalled {
  catalogId: string;
  name: string;
}

/** What `dictate_transcribe` answers: the words heard. */
export interface DictateText {
  text: string;
}

/** What the audio sent is: a recording (16-bit mono at 16 kHz) or an audio file's bytes. */
export type DictateKind = "pcm16k" | "file";

/** [0.6.0 D7.2] Partial transcript chunk emitted on `dictate-live-delta`. */
export interface DictateLiveDelta {
  id: string;
  text: string;
}

/** [0.7.0 C12] One timed segment of a transcribed recording. */
export interface TimedText {
  startS: number;
  endS: number;
  text: string;
}

/** [0.7.0 C12] Supported export formats for a recording transcript. */
export type TranscriptFormat = "txt" | "srt" | "vtt";

/** [0.7.0 C12] Incremental progress payload emitted on `dictate-file-progress`. */
export interface DictateFileProgress {
  requestId: string;
  doneSeconds: number;
  totalSeconds: number | null;
  segment: TimedText;
}

/** [0.7.0 C12] Final answer from `dictate_transcribe_file`. */
export interface DictateFileResult {
  segments: TimedText[];
  text: string;
  seconds: number;
  /** False when part of the recording could not be read, so the transcript is not all of it. */
  whole?: boolean;
}
