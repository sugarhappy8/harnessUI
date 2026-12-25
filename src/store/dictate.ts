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
// - `getModel(where)`: the line's *Get the speech model* (and *Resume*, *Try again*) downloads
//   the speech model in place and follows it in the line: the percent, "Checking...", paused,
//   failed with the reason, then ready. A dismiss hides the line for good; the download goes on.
//
// The sound and the words stay in memory: nothing here writes or logs them.
import { create } from "zustand";
import * as api from "../lib/dictate/api";
import { createRecorder, type Recorder, RecorderError, type RecorderFactory } from "../lib/dictate/recorder";
import type { DownloadGroup } from "../lib/types";
import type { DictateKind, DictateLiveDelta, DictateStatus, DictateText } from "../lib/dictate/types";
import { formatBytes } from "../lib/format";
import { isMac } from "../lib/shortcut";
import { DICTATE } from "../lib/words";
import { toErrorInfo } from "./app";
import { followDownloads, useDownloads } from "./downloads";

/** Which box a recording is for. */
export type DictateWhere = "chat" | "voice";

/** A line under a box: what happened, or why it did not work. */
export interface DictateNotice {
  where: DictateWhere;
  /** `needModel` lines offer *Get the speech model*; `downloading` lines follow its download;
   *  `paused` lines (its download paused) offer *Resume*, and `downloadFailed` lines (it failed)
   *  *Try again*: each of the three buttons calls `getModel`. */
  kind: "info" | "error" | "needModel" | "downloading" | "paused" | "downloadFailed";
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
  /** *Get the speech model* (and *Resume*, *Try again*): asks the app for the offered model's
   *  download (it joins one running, goes on with a paused one, starts a failed one afresh) and
   *  follows it in the line for `where`, then says it is ready, or why it failed. */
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
  /** [0.6.0 D7.3] Optional live streaming transcription methods (wired on `realApi`). */
  liveStart?(id: string): Promise<void>;
  liveAppend?(id: string, pcm: Uint8Array): Promise<void>;
  liveCommit?(id: string): Promise<DictateText>;
  liveCancel?(id: string): Promise<void>;
  onLiveDelta?(handler: (delta: DictateLiveDelta) => void): Promise<() => void>;
}

const realApi: DictateApi = {
  status: api.dictateStatus,
  transcribe: api.dictateTranscribe,
  cancel: api.dictateCancel,
  download: api.dictateDownload,
  liveStart: api.dictateLiveStart,
  liveAppend: api.dictateLiveAppend,
  liveCommit: api.dictateLiveCommit,
  liveCancel: api.dictateLiveCancel,
  onLiveDelta: api.onDictateLiveDelta,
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

/** The commands in use (the app's, unless a test handed in its own): Talk mode (store/talk.ts)
 *  turns its utterances into text through the same ones. */
export function dictateCommands(): DictateApi {
  return commands;
}

/** Whether something else holds the microphone (0.4.1: Talk mode is on): a press then starts no
 *  recording. Set by store/talk.ts, which imports this store (not the other way round). */
let micTaken: () => boolean = () => false;
export function setMicTaken(taken: (() => boolean) | null): void {
  micTaken = taken ?? (() => false);
}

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

/** The text a failed download says (the error's message and next step). */
function failureText(err: unknown): string {
  const info = toErrorInfo(err);
  return info.nextStep ? `${info.message} ${info.nextStep}` : info.message;
}

/** Whether the download group `g` has not ended (done, failed or cancelled). */
function unfinished(g: DownloadGroup): boolean {
  return g.status !== "done" && g.status !== "error" && g.status !== "cancelled";
}

/** The percent `g` got to, `null` while there is none or its size is not known. */
function percentOf(g: DownloadGroup | undefined): number | null {
  if (!g || g.bytesTotal <= 0) return null;
  return Math.min(100, Math.floor((g.bytesDone / g.bytesTotal) * 100));
}

/** The line while the speech model's download `g` (`undefined` while not heard of yet) goes on. */
function progressNotice(where: DictateWhere, g: DownloadGroup | undefined): DictateNotice {
  if (g?.status === "paused") return { where, kind: "paused", text: DICTATE.modelPaused(percentOf(g)) };
  if (g && (g.status === "verifying" || g.checking === true)) return { where, kind: "downloading", text: DICTATE.checkingModel };
  return { where, kind: "downloading", text: DICTATE.gettingModel(percentOf(g)) };
}

/** The line when the speech model's download failed with `err`. */
function failedNotice(where: DictateWhere, err: unknown): DictateNotice {
  return { where, kind: "downloadFailed", text: DICTATE.getModelFailed(err == null ? "" : failureText(err)) };
}

/** The group of the offered model's unfinished download `status` names, if the download store
 *  knows it. */
function groupOf(status: DictateStatus | null): DownloadGroup | undefined {
  const id = status?.downloadGroup;
  return id ? useDownloads.getState().groups.find((g) => g.id === id) : undefined;
}

/** The line a press says while no speech model is on this computer: its download failed (with
 *  *Try again*), paused (with *Resume*) or on its way, or *Get the speech model*. */
function needModelNotice(status: DictateStatus | null, where: DictateWhere): DictateNotice {
  if (!status?.offer) return { where, kind: "error", text: DICTATE.noOffer };
  if (status.downloadGroup) {
    const g = groupOf(status);
    if (g?.status === "error") return failedNotice(where, g.error);
    if (g?.status === "paused") return progressNotice(where, g);
    if (!g || unfinished(g)) return { where, kind: "info", text: DICTATE.downloading };
  }
  return { where, kind: "needModel", text: DICTATE.needModel(formatBytes(status.offer.sizeBytes)) };
}

/** How long after the download ends the status is asked once more, when the model was not
 *  counted as installed yet the first time. */
const READY_AGAIN_MS = 1500;

/** The line following the speech model's download: the box it is under (a press in another box
 *  moves it there), how to draw it now, and how to stop following. */
interface Follow {
  where: DictateWhere;
  show(): void;
  stop(): void;
}

/** How a follow ended: the download done, failed (with its error), or stopped (cancelled, or
 *  gone from the list). */
type FollowEnd = { how: "done" | "stopped" } | { how: "failed"; error: unknown };

/** Counts the follows begun: a follow whose count is not this one any more was replaced or
 *  dismissed, and changes nothing. */
let following = 0;
/** The follow under way, `null` while none is. */
let follow: Follow | null = null;

/** Ends the follow under way (a later press, a dismiss, or a recording that starts). */
function endFollow(): void {
  following += 1;
  const f = follow;
  follow = null;
  f?.stop();
}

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

  /** Gets the speech model, and follows its download in the line under `where` until it is
   *  ready, failed or stopped (cancelled, or gone from the list). `ask`: asks the app for the
   *  download first (*Get the speech model*, *Resume*, *Try again*); else follows the running
   *  download `known` (one started elsewhere, found by a press of the mic). Ends the follow
   *  under way; a later press, a dismiss or a recording that starts ends this one. */
  async function getIt(where: DictateWhere, ask: boolean, known: string | null) {
    endFollow();
    const mine = following;
    const live = () => following === mine;
    /** The download followed: by its id only once it is known (an older one of the same model
     *  may still be in the list, finished or cancelled); before, the model's unfinished one. */
    let id = known;
    let repo: string | null = null;
    const current = () => {
      const groups = useDownloads.getState().groups;
      return id !== null ? groups.find((g) => g.id === id) : groups.find((g) => g.repo === repo && unfinished(g));
    };
    const me: Follow = {
      where,
      show: () => {
        if (live()) set({ notice: progressNotice(me.where, current()) });
      },
      stop: () => undefined,
    };
    follow = me;
    const release = () => {
      if (follow === me) follow = null;
    };
    const say = (notice: DictateNotice) => {
      release();
      set({ notice });
    };

    if (!get().status?.offer) await get().refresh();
    if (!live()) return;
    let status = get().status;
    if (!status?.offer) return say({ where: me.where, kind: "error", text: DICTATE.noOffer });
    if (status.installed) return say({ where: me.where, kind: "info", text: DICTATE.ready });
    const offer = status.offer;
    repo = offer.repo;
    me.show();
    if (ask) {
      try {
        id = await commands.download(offer.catalogId);
      } catch (err) {
        // Not said once dismissed or replaced: a dismissed line stays hidden.
        if (!live()) return;
        // Refused, but one of the model's downloads is going: that one is followed instead.
        const going = useDownloads
          .getState()
          .groups.find((g) => g.repo === offer.repo && (g.status === "downloading" || g.status === "queued" || g.status === "verifying"));
        if (!going) {
          say(failedNotice(me.where, err));
          return;
        }
        id = going.id;
      }
      if (!live()) return;
    }

    // The app's downloads are heard while this follows, whatever view has been opened.
    const stopListening = followDownloads();
    const end = await new Promise<FollowEnd | null>((resolve) => {
      let over = false;
      let seen = false;
      let unsubscribe: () => void = () => undefined;
      const finish = (how: FollowEnd | null) => {
        if (over) return;
        over = true;
        unsubscribe();
        stopListening();
        resolve(how);
      };
      const check = () => {
        if (!live()) return finish(null);
        const g = current();
        if (g === undefined) {
          // Not heard of yet: still on its way. Heard of and gone: the list was read again
          // without it (cancelled), so it is over.
          if (seen) finish({ how: "stopped" });
          else me.show();
          return;
        }
        seen = true;
        if (g.status === "done") finish({ how: "done" });
        else if (g.status === "error") finish({ how: "failed", error: g.error });
        else if (g.status === "cancelled") finish({ how: "stopped" });
        else me.show();
      };
      unsubscribe = useDownloads.subscribe(check);
      me.stop = () => finish(null);
      check();
    });
    if (end === null || !live()) return;
    release();
    if (end.how === "failed") return void set({ notice: failedNotice(me.where, end.error) });
    await get().refresh();
    if (!live()) return;
    if (end.how === "done" && !get().status?.installed) {
      // The app may count it as installed a moment after its download says done.
      await new Promise((resolve) => setTimeout(resolve, READY_AGAIN_MS));
      if (!live()) return;
      await get().refresh();
      if (!live()) return;
    }
    status = get().status;
    if (status?.installed) set({ notice: { where: me.where, kind: "info", text: DICTATE.ready } });
    else set({ notice: needModelNotice(status, me.where) });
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
      // Talk mode and the mic button exclude each other.
      if (get().phase !== "idle" || micTaken()) return;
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
        // A download on its way stays in the line, now under this box: the one followed, or
        // one started elsewhere (Voice's card), followed from now on. One the download list
        // does not hold (not read since Voice stopped following it) is followed too: the
        // follow reads the list, and then shows it as it is (paused, failed or going on).
        const g = groupOf(status);
        if (follow !== null) {
          follow.where = where;
          follow.show();
        } else if (status?.downloadGroup && (g === undefined || (unfinished(g) && g.status !== "paused"))) {
          void getIt(where, false, status.downloadGroup);
        }
        return;
      }
      // Recording now: no follow's late line takes the place of this press's.
      endFollow();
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
      const mine = press;
      stopTicking();
      const rec = recorder;
      const onText = deliver;
      recorder = null;
      deliver = null;
      const audio = await rec.stop();
      if (press !== mine) return;
      await send(audio, where, onText);
    },

    cancel() {
      const { phase } = get();
      if (phase === "idle") return;
      press += 1;
      stopTicking();
      recorder?.cancel();
      recorder = null;
      deliver = null;
      if (request !== null) void commands.cancel(request).catch(() => undefined);
      request = null;
      set({ phase: "idle", where: null, seconds: 0 });
    },

    async getModel(where) {
      await getIt(where, true, null);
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
      // A download followed goes on, with its line hidden from now on.
      endFollow();
      if (get().notice !== null) set({ notice: null });
    },

    say(where, text) {
      set({ notice: { where, kind: "info", text } });
    },
  };
});
