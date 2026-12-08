// Speaking instead of typing (0.4.0, roadmap B2 step 1): one recording in the whole app, from
// the microphone button or the hold-to-talk keys of the chat box or Voice's box, and the words
// it turns into for that box.
//
// - Nothing asks for the microphone until a recording starts, and a press with no speech model
//   on this computer starts none: it says where to get the model (`notice` "needModel").
// - `start(where, onText)` opens the microphone (src/lib/dictate/recorder.ts); `finish()` lets
//   it go, sends the sound to the app's own engine (`dictate_transcribe`) and hands the words
//   to `onText`, once, for the box to put them at the caret. They are never sent anywhere else.
//   `cancel()` drops the recording, or stops the one being turned into text. The recording
//   stops by itself at five minutes and is turned into text then.
// - A second press while one is being turned into text does nothing.
// - `finish()` before the microphone has opened (the hold-to-talk keys let go while it asks for
//   permission) ends the press there: the microphone is let go as soon as it opens, and nothing
//   is sent, so it never keeps listening with no key held.
// - Why it did not work is one plain line under that box (`notice`): the microphone's own
//   errors in `DICTATE`'s words, the backend's in its own; a cancel says nothing.
// - `transcribeFile(file)`: an audio file attached in the chat box, turned into text the same
//   way, without the microphone.
//
// The sound and the words stay in memory: nothing here writes or logs them.
import { create } from "zustand";
import * as api from "../lib/dictate/api";
import { createRecorder, type Recorder, RecorderError, type RecorderFactory } from "../lib/dictate/recorder";
import type { DownloadGroup } from "../lib/types";
import type { DictateKind, DictateStatus, DictateText } from "../lib/dictate/types";
import { formatBytes } from "../lib/format";
import { DICTATE } from "../lib/words";
import { toErrorInfo } from "./app";
import { useDownloads } from "./downloads";

/** Which box a recording is for. */
export type DictateWhere = "chat" | "voice";

/** A line under a box: what happened, or why it did not work. */
export interface DictateNotice {
  where: DictateWhere;
  /** `needModel` lines offer *Get the speech model*; `downloading` lines follow its download. */
  kind: "info" | "error" | "needModel" | "downloading";
  text: string;
}

export interface DictateState {
  /** What `dictate_status` said last; `null` until it was asked. */
  status: DictateStatus | null;
  phase: "idle" | "recording" | "working";
  /** The box the recording is for; `null` while there is none. */
  where: DictateWhere | null;
  /** How long it has recorded, in seconds. */
  seconds: number;
  notice: DictateNotice | null;
  refresh(): Promise<void>;
  start(where: DictateWhere, onText: (text: string) => void): Promise<void>;
  finish(): Promise<void>;
  cancel(): void;
  /** *Get the speech model*: downloads the offered model here and follows it in the line for
   *  `where` (or follows the download already running), then says it is ready. */
  getModel(where: DictateWhere): Promise<void>;
  transcribeFile(file: File): Promise<string>;
  dismissNotice(): void;
  /** For the box: its words landed (`checkIt`). */
  say(where: DictateWhere, text: string): void;
}

/** The part of the commands the store uses (a test hands in its own). */
export interface DictateApi {
  status(): Promise<DictateStatus>;
  transcribe(audio: Uint8Array, kind: DictateKind, requestId: string): Promise<DictateText>;
  cancel(requestId: string): Promise<void>;
  download(catalogId: string): Promise<string>;
}

const realApi: DictateApi = {
  status: api.dictateStatus,
  transcribe: api.dictateTranscribe,
  cancel: api.dictateCancel,
  download: api.dictateDownload,
};

let commands: DictateApi = realApi;
let makeRecorder: RecorderFactory = createRecorder;

/** For tests: the commands and the recorder (jsdom has no microphone). `null` puts back the real one. */
export function setDictateApi(next: DictateApi | null): void {
  commands = next ?? realApi;
}
export function setRecorderFactory(next: RecorderFactory | null): void {
  makeRecorder = next ?? createRecorder;
}

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);

/** What a recording on its way holds. */
let recorder: Recorder | null = null;
let deliver: ((text: string) => void) | null = null;
let ticking: ReturnType<typeof setInterval> | null = null;
/** The id of the request being turned into text, for `cancel`. */
let request: string | null = null;
let lastId = 0;
/** Which press the microphone opening now is for: a later press (after a cancel) makes the
 *  earlier one's late microphone close at once instead of taking over. */
let press = 0;
/** `finish()` came while the microphone was still opening (the keys let go, or the window lost
 *  the keyboard to the permission prompt): the press ends as soon as it opens, sending nothing. */
let stopAsked = false;

function newRequestId(): string {
  lastId += 1;
  return `d${Date.now().toString(36)}-${lastId}`;
}

function stopTicking() {
  if (ticking !== null) clearInterval(ticking);
  ticking = null;
}

/** The backend's error code, if `err` is one. */
function codeOf(err: unknown): string | null {
  return typeof err === "object" && err !== null && "code" in err ? String(err.code) : null;
}

/** The plain line for `err`, or `null` for one that says nothing (a cancel). */
export function noticeText(err: unknown): string | null {
  if (err instanceof RecorderError) {
    switch (err.kind) {
      case "denied":
        return DICTATE.denied(isMac);
      case "none":
        return DICTATE.noMicrophone;
      case "busy":
        return DICTATE.micBusy;
      default:
        return DICTATE.micFailed;
    }
  }
  if (codeOf(err) === "dictate_cancelled") return null;
  if (typeof err === "object" && err !== null && "message" in err) {
    const { message, nextStep } = err as { message: unknown; nextStep?: unknown };
    const next = typeof nextStep === "string" ? nextStep : "";
    return next === "" ? String(message) : `${String(message)} ${next}`;
  }
  return DICTATE.micFailed;
}

/** The line a press says while no speech model is on this computer. */
function needModelNotice(status: DictateStatus | null, where: DictateWhere): DictateNotice {
  if (status?.downloadGroup) return { where, kind: "info", text: DICTATE.downloading };
  if (!status?.offer) return { where, kind: "error", text: DICTATE.noOffer };
  return { where, kind: "needModel", text: DICTATE.needModel(formatBytes(status.offer.sizeBytes)) };
}

/** The text a failed download says (the error's message and next step). */
function failureText(err: unknown): string {
  const info = toErrorInfo(err);
  return info.nextStep ? `${info.message} ${info.nextStep}` : info.message;
}

/** The percent of the speech model's download `groups` hold (by group id, else by repository),
 *  `null` while there is no such group or its size is not known. */
function percentOf(groups: readonly DownloadGroup[], group: string | null, repo: string): number | null {
  const g = groups.find((x) => x.id === group) ?? groups.find((x) => x.repo === repo && x.status !== "done" && x.status !== "cancelled");
  if (!g || g.bytesTotal <= 0) return null;
  return Math.min(100, Math.floor((g.bytesDone / g.bytesTotal) * 100));
}

/** Which *Get the speech model* press is followed now (a later press replaces it). */
let following = 0;

/** Whether the download store follows the speech model's download for `refresh`. */
let watching = false;

/** Asks for the status again when the offered model's download finishes. */
function watchDownloads() {
  if (watching) return;
  watching = true;
  useDownloads.subscribe((now, before) => {
    const repo = useDictate.getState().status?.offer?.repo;
    if (!repo) return;
    const done = (groups: typeof now.groups) => groups.filter((g) => g.repo === repo && g.status === "done").map((g) => g.id);
    const was = new Set(done(before.groups));
    if (done(now.groups).some((id) => !was.has(id))) void useDictate.getState().refresh();
  });
}

export const useDictate = create<DictateState>()((set, get) => {
  /** Hands `audio` to the engine; the words go to `onText`. */
  async function send(audio: Int16Array, where: DictateWhere, onText: ((text: string) => void) | null) {
    const id = newRequestId();
    request = id;
    set({ phase: "working", where });
    try {
      if (audio.length === 0) throw new RecorderError("failed");
      const bytes = new Uint8Array(audio.buffer, audio.byteOffset, audio.byteLength);
      const { text } = await commands.transcribe(bytes, "pcm16k", id);
      if (request !== id) return;
      onText?.(text);
    } catch (err) {
      if (request !== id) return;
      const text = codeOf(err) === "dictate_no_model" ? null : noticeText(err);
      if (codeOf(err) === "dictate_no_model") set({ notice: needModelNotice(get().status, where) });
      else if (text !== null) set({ notice: { where, kind: "error", text } });
    } finally {
      if (request === id) {
        request = null;
        set({ phase: "idle", where: null, seconds: 0 });
      }
    }
  }

  return {
    status: null,
    phase: "idle",
    where: null,
    seconds: 0,
    notice: null,

    async refresh() {
      watchDownloads();
      try {
        set({ status: await commands.status() });
      } catch {
        // Kept as it was: the next press asks again.
      }
    },

    async start(where, onText) {
      if (get().phase !== "idle") return;
      // Taken now: a second press before the microphone opens does nothing.
      const mine = ++press;
      stopAsked = false;
      set({ phase: "recording", where, seconds: 0, notice: null });
      /** Whether this press is still the one under way. */
      const current = () => press === mine && get().phase === "recording";
      /** Ends this press before it records, if it was stopped while getting ready. */
      const stoppedEarly = () => {
        if (!stopAsked) return false;
        stopAsked = false;
        set({ phase: "idle", where: null, seconds: 0 });
        return true;
      };
      if (!get().status?.installed) await get().refresh();
      // Cancelled, or stopped, before the microphone was asked for: it is never opened.
      if (!current() || stoppedEarly()) return;
      const status = get().status;
      if (!status?.installed) {
        set({ phase: "idle", where: null, notice: needModelNotice(status, where) });
        return;
      }
      let rec: Recorder;
      try {
        rec = await makeRecorder(() => {
          set({ notice: { where, kind: "info", text: DICTATE.limit } });
          void get().finish();
        });
      } catch (err) {
        if (!current()) return;
        stopAsked = false;
        set({ phase: "idle", where: null, notice: { where, kind: "error", text: noticeText(err) ?? DICTATE.micFailed } });
        return;
      }
      // Cancelled, or stopped, while the microphone was opening: let it go at once.
      if (!current() || stoppedEarly()) {
        rec.cancel();
        return;
      }
      recorder = rec;
      deliver = onText;
      stopTicking();
      ticking = setInterval(() => set({ seconds: recorder?.seconds() ?? 0 }), 250);
    },

    async finish() {
      const { phase, where } = get();
      if (phase !== "recording" || where === null) return;
      if (recorder === null) {
        // Still opening: `start` ends the press as soon as the microphone is open.
        stopAsked = true;
        return;
      }
      stopTicking();
      const rec = recorder;
      const onText = deliver;
      recorder = null;
      deliver = null;
      const audio = await rec.stop();
      await send(audio, where, onText);
    },

    cancel() {
      const { phase } = get();
      if (phase === "idle") return;
      stopTicking();
      recorder?.cancel();
      recorder = null;
      deliver = null;
      if (request !== null) void commands.cancel(request).catch(() => undefined);
      request = null;
      set({ phase: "idle", where: null, seconds: 0 });
    },

    async getModel(where) {
      const mine = ++following;
      if (!get().status?.offer) await get().refresh();
      let status = get().status;
      if (!status?.offer) {
        set({ notice: { where, kind: "error", text: DICTATE.noOffer } });
        return;
      }
      if (status.installed) {
        set({ notice: { where, kind: "info", text: DICTATE.ready } });
        return;
      }
      const offer = status.offer;
      const size = formatBytes(offer.sizeBytes);
      const running = () =>
        useDownloads.getState().groups.find((g) => g.repo === offer.repo && g.status !== "done" && g.status !== "cancelled")?.id ?? null;
      let group: string | null = status.downloadGroup ?? running();
      const show = () =>
        set({
          notice: {
            where,
            kind: "downloading",
            text: DICTATE.gettingModel(percentOf(useDownloads.getState().groups, group, offer.repo)),
          },
        });
      show();
      if (group === null) {
        try {
          group = await commands.download(offer.catalogId);
        } catch (err) {
          if (following === mine) set({ notice: { where, kind: "needModel", text: `${failureText(err)} ${DICTATE.needModel(size)}` } });
          return;
        }
      }
      // Follows the download: the line's percent moves with it; it ends done or cancelled.
      await new Promise<void>((resolve) => {
        const settled = (): "done" | "cancelled" | null => {
          const groups = useDownloads.getState().groups;
          const g = groups.find((x) => x.id === group) ?? groups.find((x) => x.repo === offer.repo);
          return g && (g.status === "done" || g.status === "cancelled") ? g.status : null;
        };
        const unsubscribe = useDownloads.subscribe(() => {
          if (following !== mine) {
            unsubscribe();
            resolve();
            return;
          }
          if (settled() !== null) {
            unsubscribe();
            resolve();
          } else if (get().notice?.kind === "downloading") show();
        });
        if (settled() !== null) {
          unsubscribe();
          resolve();
        }
      });
      if (following !== mine) return;
      await get().refresh();
      status = get().status;
      // Dismissed meanwhile: the download went on, the line stays hidden.
      if (get().notice?.kind !== "downloading") return;
      if (status?.installed) set({ notice: { where, kind: "info", text: DICTATE.ready } });
      else set({ notice: { where, kind: "needModel", text: DICTATE.needModel(size) } });
    },

    async transcribeFile(file) {
      if (!get().status?.installed) await get().refresh();
      const status = get().status;
      if (!status?.installed) throw new Error(needModelNotice(status, "chat").text);
      const bytes = new Uint8Array(await file.arrayBuffer());
      try {
        const { text } = await commands.transcribe(bytes, "file", newRequestId());
        return text;
      } catch (err) {
        throw new Error(noticeText(err) ?? DICTATE.micFailed, { cause: err });
      }
    },

    dismissNotice() {
      if (get().notice !== null) set({ notice: null });
    },

    say(where, text) {
      set({ notice: { where, kind: "info", text } });
    },
  };
});
