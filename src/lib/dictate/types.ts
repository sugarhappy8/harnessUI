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
