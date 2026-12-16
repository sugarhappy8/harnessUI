// Speaking instead of typing (0.4.0): one wrapper per dictation command
// (src-tauri/src/dictate/commands.rs). This is the only file that calls `invoke` for them. None
// sends anything over the network except `dictateDownload`, which fetches the speech model from
// Hugging Face on a click; the audio goes to the app's own engine on this computer.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { DictateKind, DictateLiveDelta, DictateStatus, DictateText } from "./types";

/** The header that says what the body is (`KIND_HEADER` in commands.rs). */
export const KIND_HEADER = "x-dictate-kind";
/** The header with the request's id, for `dictateCancel` (`REQUEST_HEADER` in commands.rs). */
export const REQUEST_HEADER = "x-dictate-request";
/** [0.6.0 D7.2] Event emitted with partial words while a live speech session runs. */
export const LIVE_DELTA_EVENT = "dictate-live-delta";

/** The speech model offered, the one on this computer and its download. Sends nothing. */
export const dictateStatus = () => invoke<DictateStatus>("dictate_status");
/** Downloads the offered speech model (both files, as one download group); answers the group. */
export const dictateDownload = (catalogId: string) => invoke<string>("dictate_download", { catalogId });
/** Removes the speech model from this computer. */
export const dictateRemove = () => invoke<void>("dictate_remove");
/** Turns `audio` into text. The bytes go as the request's raw body, never as JSON. */
export const dictateTranscribe = (audio: Uint8Array, kind: DictateKind, requestId: string) =>
  invoke<DictateText>("dictate_transcribe", audio, {
    headers: { [KIND_HEADER]: kind, [REQUEST_HEADER]: requestId },
  });
/** Stops the transcription `requestId`; it ends as `dictate_cancelled`. */
export const dictateCancel = (requestId: string) => invoke<void>("dictate_cancel", { requestId });

/** [0.6.0 D7.2] Opens a live loopback WebSocket transcription session. */
export const dictateLiveStart = (id: string) => invoke<void>("dictate_live_start", { id });
/** [0.6.0 D7.2] Appends a 16 kHz mono 16-bit PCM chunk (at most 64 KiB) to a live session. */
export const dictateLiveAppend = (id: string, pcm: Uint8Array) =>
  invoke<void>("dictate_live_append", { id, pcm: Array.from(pcm) });
/** [0.6.0 D7.2] Commits a live session and returns the final transcript. */
export const dictateLiveCommit = (id: string) => invoke<DictateText>("dictate_live_commit", { id });
/** [0.6.0 D7.2] Cancels an active live session without waiting. */
export const dictateLiveCancel = (id: string) => invoke<void>("dictate_live_cancel", { id });
/** [0.6.0 D7.2] Subscribes to partial words from live transcription. */
export function onDictateLiveDelta(handler: (delta: DictateLiveDelta) => void): Promise<UnlistenFn> {
  return listen<DictateLiveDelta>(LIVE_DELTA_EVENT, (e) => handler(e.payload));
}
