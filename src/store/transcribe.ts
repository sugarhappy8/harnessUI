// State for *Transcribe a recording* (0.7.0 C12): streams a recording up to 3 h / 2 GiB into
// timed segments, holds quit while an unsaved transcript is on screen, and saves to .txt/.srt/.vtt.
import { create } from "zustand";
import * as dictateApi from "../lib/dictate/api";
import type { TimedText, TranscriptFormat } from "../lib/dictate/types";
import * as ipc from "../lib/ipc";
import type { ErrorInfo } from "../lib/types";
import { TRANSCRIBE_WORDS } from "../lib/words";
import { toErrorInfo } from "./app";

export interface TranscribeState {
  /** Currently active or last transcribed file path (basename shown in UI). */
  filePath: string | null;
  /** Active transcription request ID, or null when idle. */
  requestId: string | null;
  /** Whether a recording is currently being transcribed. */
  working: boolean;
  /** Seconds transcribed so far while working. */
  doneSeconds: number;
  /** Total recording duration in seconds once finished. */
  totalSeconds: number;
  /** Timed segments produced so far (incremental while working, final once done). */
  segments: TimedText[];
  /** Plain-text view of the transcript. */
  text: string;
  /** True when part of the recording could not be read, so the transcript is not all of it. */
  partial: boolean;
  /** True when a transcript exists and has not been saved to disk yet. */
  unsaved: boolean;
  /** Error from the last transcription or save attempt. */
  error: ErrorInfo | null;
  /** Status note shown after saving. */
  notice: string | null;
  /** Starts transcribing `path` (replaces any previous transcript). */
  start(path: string): Promise<void>;
  /** Stops the running file transcription. */
  cancel(): Promise<void>;
  /** Saves the current transcript to `path` in `format` and clears the unsaved quit hold. */
  save(format: TranscriptFormat, path: string): Promise<void>;
  /** Clears the current transcript and releases the unsaved quit hold. */
  clear(): void;
  dismissError(): void;
}

let reqSeq = 0;

function syncQuitHold(unsaved: boolean): void {
  if (!ipc.isTauri()) return;
  void dictateApi.dictateHoldQuit(unsaved).catch(() => undefined);
}

export const useTranscribe = create<TranscribeState>()((set, get) => ({
  filePath: null,
  requestId: null,
  working: false,
  doneSeconds: 0,
  totalSeconds: 0,
  segments: [],
  text: "",
  partial: false,
  unsaved: false,
  error: null,
  notice: null,

  start: async (path: string) => {
    const prev = get().requestId;
    const requestId = `file-${Date.now()}-${++reqSeq}`;
    set({
      filePath: path,
      requestId,
      working: true,
      doneSeconds: 0,
      totalSeconds: 0,
      segments: [],
      text: "",
      partial: false,
      unsaved: false,
      error: null,
      notice: null,
    });
    syncQuitHold(false);
    if (prev !== null) {
      await dictateApi.dictateCancel(prev).catch(() => undefined);
      if (get().requestId !== requestId) return;
    }
    let unlisten: (() => void) | null = null;
    try {
      if (ipc.isTauri()) {
        unlisten = await dictateApi.onDictateFileProgress((p) => {
          if (p.requestId !== requestId || get().requestId !== requestId) return;
          set((s) => {
            const segments = [...s.segments, p.segment];
            const text = segments.map((seg) => seg.text).join("\n\n");
            return {
              segments,
              text,
              doneSeconds: p.doneSeconds,
              unsaved: segments.length > 0,
            };
          });
          syncQuitHold(true);
        });
        if (get().requestId !== requestId) return;
      }
      const res = await dictateApi.dictateTranscribeFile(requestId, path);
      if (get().requestId !== requestId) return;
      const hasWords = res.segments.length > 0;
      set({
        working: false,
        requestId: null,
        segments: res.segments,
        text: res.text,
        partial: res.whole === false,
        doneSeconds: res.seconds,
        totalSeconds: res.seconds,
        unsaved: hasWords,
        // Music or silence is no failure for the engine; said here, or it would end saying nothing.
        error: hasWords ? null : { code: "dictate_nothing_heard", ...TRANSCRIBE_WORDS.nothingHeard, details: "" },
      });
      syncQuitHold(hasWords);
    } catch (e) {
      if (get().requestId !== requestId) return;
      const err = toErrorInfo(e);
      const keepUnsaved = get().segments.length > 0;
      set({
        working: false,
        requestId: null,
        error: err.code === "dictate_cancelled" ? null : err,
        unsaved: keepUnsaved,
      });
      syncQuitHold(keepUnsaved);
    } finally {
      unlisten?.();
    }
  },

  cancel: async () => {
    const id = get().requestId;
    if (id === null) return;
    await dictateApi.dictateCancel(id).catch(() => undefined);
  },

  save: async (format, path) => {
    const savedSegments = get().segments;
    const savedPath = get().filePath;
    set({ error: null, notice: null });
    try {
      await dictateApi.dictateSaveTranscript(savedSegments, format, path);
      if (get().segments === savedSegments && get().filePath === savedPath) {
        set({ unsaved: false, notice: "saved" });
        syncQuitHold(false);
      }
    } catch (e) {
      set({ error: toErrorInfo(e) });
    }
  },

  clear: () => {
    const id = get().requestId;
    if (id !== null) void dictateApi.dictateCancel(id).catch(() => undefined);
    set({
      filePath: null,
      requestId: null,
      working: false,
      doneSeconds: 0,
      totalSeconds: 0,
      segments: [],
      text: "",
      partial: false,
      unsaved: false,
      error: null,
      notice: null,
    });
    syncQuitHold(false);
  },

  dismissError: () => set({ error: null }),
}));
