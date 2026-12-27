// Talk mode (0.4.1, design section 2): a spoken conversation in the open chat.
//
// One Talk is the time from `start()` to `end()`. It first checks what it needs (the speech
// model, a voice model, a chat model for the open chat) and, with something missing, says what
// (`needs`) and starts by itself once all of it is there. Then, one at a time:
//
//   listening -> hearing -> turning -> thinking -> speaking -> listening ...
//
// - listening / hearing: the microphone (src/lib/talk/listener.ts, opened once) hears the room;
//   `start` is someone speaking, `cancel` a sound too short to be words, `end` / `limit` an
//   utterance.
// - turning: the utterance goes to the app's own speech engine (`dictate_transcribe`, one request
//   at a time, through store/dictate.ts's commands); nothing new is heard meanwhile. No words (the
//   engine's `dictate_nothing_heard`, or only a "[BLANK_AUDIO]" kind of marker): back to
//   listening, nothing sent, no pause.
// - thinking: the words are sent in the open chat (`useApp.send`); nothing is heard until the
//   reply speaks.
// - speaking: the reply is read aloud as it is written (store/readAloud.ts, `talkFollow`), with
//   the detector's higher bar to start (`setStrict`) from its first sound until 300 ms after the
//   reading ends, so its own sound from the speakers does not interrupt it. Someone speaking over
//   it anyway (`start`), or a tap on the circle, interrupts it: the reading and the reply stop,
//   and what they say is heard (a tap: listening).
// - waiting: an approval card for this chat is on screen. Nothing is heard until every card is
//   answered by click; then it goes back to where it was. Nothing heard ever answers a card.
// - A reply started in Talk's chat some other way (Regenerate, Continue, one already running when
//   Talk starts) is taken on as Talk's own: thinking, then speaking. Whatever read aloud plays, the
//   higher bar is on while it plays and 300 ms after. What follows a reply (paused on a failure,
//   or listening) is decided in one place (`settle`), whichever is heard first: the reply's end
//   or its reading's. A reading stopped by the person lets the reply go on on screen and listens.
// - A tap while turning does nothing (the words on their way are kept); a transcription that does
//   not answer in 60 s pauses Talk.
// - paused: 60 s of listening with nothing said, or a failure (the microphone, the speech engine,
//   the send, the reply, the voice): the microphone is let go, `line` says why and `pausedBy`
//   names it for the panel. A tap starts again (checking the needs again). A failure never
//   repeats by itself.
//
// Talk ends (the microphone let go, the transcription cancelled, the reading stopped; a reply on
// its way keeps being written on screen) on `end()` (End, Esc), another chat, leaving the chat
// view, or opening Models → Compare. Every async answer of an earlier Talk or of a Talk that
// paused since acts on nothing (`epoch`).
//
// The mic button and Talk exclude each other. Nothing heard or said is written or logged here:
// each utterance is dropped once it is turned into text, and the words go only into the chat.
import { create } from "zustand";
import * as ipc from "../lib/ipc";
import { loadVoiceMicId } from "../lib/dictate/devices";
import { concat, RecorderError } from "../lib/dictate/recorder";
import { makeListener, type Listener } from "../lib/talk/listener";
import { talkPauseVad, type VadEvent } from "../lib/talk/vad";
import type { ErrorInfo } from "../lib/types";
import { formatBytes } from "../lib/format";
import { DICTATE, TALK } from "../lib/words";
import { toErrorInfo, turnChatId, useApp } from "./app";
import { dictateCommands, noticeText, setMicTaken, useDictate } from "./dictate";
import { editDraft } from "./drafts";
import { onReadingEnded, onReadingStarted, talkFollow, useReadAloud, type ReadingEnd } from "./readAloud";
import { useStudio } from "./studio";
import { useVoice } from "./voice";

export type TalkPhase =
  | "off"
  | "checking"
  | "needs"
  | "listening"
  | "hearing"
  | "turning"
  | "thinking"
  | "speaking"
  | "waiting"
  | "paused";

/** What Talk needs before it starts. */
export type TalkNeedKind = "speech" | "voice" | "chat";

export interface TalkNeed {
  need: TalkNeedKind;
  /** The download's size, when known: the offered speech model's, the first suggested voice
   *  model's. `null` for the chat model (the model picker chooses it). */
  sizeBytes: number | null;
  /** The catalog id `getNeed` downloads (`null`: none offered, and for the chat model). */
  catalogId: string | null;
  /** The panel's line for it (`TALK.needSpeech` / `needVoice`, or why the chat can't send). */
  line: string;
}

/** Why Talk paused: 60 s with nothing said, a reply it did not send still being written, the speech
 *  engine too slow to answer, or something that failed (the microphone, the speech engine, the
 *  send, the reply, the voice). */
export type TalkPause = "idle" | "busy" | "timeout" | "failure";

/** [0.5.0 B5.1] The button offered on the paused panel when a failure paused Talk, or `null`. */
export type TalkPauseFix = "load" | "choose" | "retry" | null;

/** [0.7.0 D8.1b] Memory-only timings of the most recent Talk turn for Settings → Diagnostics. */
export interface TalkTimings {
  heardMs: number;
  replyStartMs: number;
  firstAudioMs: number;
}

export interface TalkState {
  phase: TalkPhase;
  /** Why it paused while `phase` is "paused"; `null` otherwise. */
  pausedBy: TalkPause | null;
  /** [0.5.0 B5.1] Action offered on the paused panel (`load`, `choose`, `retry`), or `null`. */
  pauseFix: TalkPauseFix;
  /** The microphone's level, 0..1, as the detector gives it (not smoothed). */
  level: number;
  /** The panel's one line: what it is doing, or why it paused. */
  line: string;
  /** [0.6.0 D7.3] Partial words heard so far during a live speech session (memory only). */
  liveWords: string;
  /** [0.7.0 D8.1b] Memory-only timings from the last Talk turn (never saved or sent). */
  lastTimings: TalkTimings | null;
  /** Shown in place of `line` while set (A8.1): "I didn't catch that" for `NOTICE_MS` after words
   *  the engine made up from a short sound were dropped. Shown, never spoken; `null` otherwise. */
  notice: string | null;
  /** What is missing while `phase` is "needs" (`[]` otherwise). */
  needs: TalkNeed[];
  /** The chat Talk talks in; `null` while off (or until a first send makes the chat). */
  chatId: number | null;
  /** Starts Talk (or again, from paused or needs): checks the needs, then listens. Does nothing
   *  while the mic button records or turns speech into text. */
  start(): Promise<void>;
  /** Ends Talk: lets the microphone go, cancels a transcription, stops the reading. */
  end(): void;
  /** The circle: interrupts the reply (speaking, thinking) and listens; from paused or needs,
   *  starts again. Nothing otherwise: while turning, the words on their way are kept (T5 M2). */
  tap(): void;
  /** One need's button: the speech model downloads in place (`useDictate.getModel`), the first
   *  suggested voice model starts downloading (`useVoice.downloadSuggested`). The chat model is
   *  chosen in the model picker, which the panel opens itself: nothing here. */
  getNeed(need: TalkNeedKind): Promise<void>;
  /** The chat box's own reason it can't send now (ChatView's `disabledReason`, or the hold while a
   *  model loads), `null` when it can: Talk needs a chat model until it is `null`. */
  setChatBlock(reason: string | null): void;
}

/** Listening this long with nothing said pauses Talk and lets the microphone go. */
export const IDLE_MS = 60_000;
/** The higher bar to start stays this long after the reading ends (its echo's tail). */
export const STRICT_TAIL_MS = 300;
/** Words to send while a reply is still ending (the one just interrupted) wait this long for it. */
export const QUIET_WAIT_MS = 10_000;
/** A transcription that has not answered after this long pauses Talk. */
export const TURNING_TIMEOUT_MS = 60_000;
/** "I didn't catch that" stays this long after words are dropped as made up (A8.1). */
export const NOTICE_MS = 2_500;

/** [0.6.0 D7.3] An in-flight live WebSocket speech session for the utterance being heard. */
interface LiveUtterance {
  id: string;
  ready: Promise<boolean>;
  /** Chunks heard and not sent yet, oldest first. */
  waiting: Int16Array[];
  /** The sending of them, one append after the other: the next waits for it, the commit too. */
  tail: Promise<void>;
  /** The words heard so far (the engine sends them a piece at a time). */
  text: string;
  failed: boolean;
  ended: boolean;
  /** Let go without its words: nothing more is appended. */
  cancelled: boolean;
}

/** Counts Talks begun, paused and ended: an answer for an earlier count acts on nothing. */
let epoch = 0;
let ctrl: AbortController | null = null;
let listener: Listener | null = null;
/** The transcription on its way, for `cancel`. */
let request: string | null = null;
/** [0.6.0 D7.3] Active live session being fed chunks while hearing. */
let live: LiveUtterance | null = null;
/** [0.6.0 D7.3] Live session finishing and committing during `turning`, for cancel. */
let committing: LiveUtterance | null = null;
let lastId = 0;
let idleTimer: ReturnType<typeof setTimeout> | null = null;
let turningTimer: ReturnType<typeof setTimeout> | null = null;
let strictTimer: ReturnType<typeof setTimeout> | null = null;
let noticeTimer: ReturnType<typeof setTimeout> | null = null;
/** The phase an approval card interrupted. */
let before: TalkPhase | null = null;
/** What ends Talk and what it follows, from `start()` (from off) to `end()`. */
let watching: (() => void)[] = [];
/** Lets go of the wait for a reply to end (`quiet`), while one is on its way. */
let quietStop: (() => void) | null = null;
/** What re-checks the needs, while `phase` is "needs". */
let needWatch: (() => void)[] = [];
let chatBlock: string | null = null;
/** Whether the listener has the higher bar on now, and whether the utterance under way began
 *  with it on. */
let strictOn = false;
let strictStart = false;
/** Talk's send is on its way (`useApp.send` has not answered): a failure then is the send's. */
let sending = false;
/** Counts Talk's sends; `failedSend` is the one a failure paused Talk for while it was on its way
 *  (`settle`, as the app says the refusal), so its words are kept once the send answers. */
let sendCount = 0;
let failedSend: number | null = null;
/** Talk's reply: the one its send started, or one started in its chat some other way (Regenerate,
 *  Continue, or one already running when Talk started) that it took on, until what comes after
 *  it is decided (`settle`). Not one it interrupted, still ending: that one's end says nothing.
 *  `errorSeen`: the app's error line as it was while the reply ran (an error set then is not the
 *  reply's); `readingOver`: Read aloud said the reading of it is over. */
interface Turn {
  since: number | null;
  errorSeen: ErrorInfo | null;
  readingOver: boolean;
}
let turn: Turn | null = null;
/** [0.7.0 D8.1b] In-flight timestamps (ms from performance.now()) for the current Talk turn. */
let turnTimings: { speechEnd: number; transcriptAt?: number; firstReplyAt?: number; recorded?: boolean } | null = null;
/** Counts utterances and interrupts (tap, voice, a reply taken on): words heard for an earlier
 *  count are never sent. */
let utter = 0;

/** What a speech engine makes up from a short sound with no words in it (a cough, a door, the
 *  tail of the reply's own echo), normalised (`normaliseWords`). Dropped from an utterance under
 *  `SHORT_UTTERANCE_MS`; never from a longer one. */
export const HALLUCINATIONS: readonly string[] = [
  "thank you",
  "thanks",
  "thank you so much",
  "thanks for watching",
  "you",
  "bye",
  "okay",
  "music",
  "applause",
  "blank audio",
  "silence",
];
/** An utterance shorter than this whose words are one of `HALLUCINATIONS` is dropped. */
export const SHORT_UTTERANCE_MS = 1500;
/** An utterance that started under the higher bar (over the reply, or its echo's tail) shorter
 *  than this with fewer than two words is dropped: most likely the reply's own sound. */
export const SHORT_BARGE_IN_MS = 800;
const SAMPLE_RATE = 16_000;
/** The most one live append takes (`MAX_CHUNK_BYTES`, 64 KiB, in crates/runtime/src/llama/asr_live.rs). */
const APPEND_MAX_SAMPLES = 32 * 1024;

/** Lowercase, with punctuation, brackets and extra spaces taken out: "[BLANK_AUDIO]" ->
 *  "blank audio", " Thank you. " -> "thank you". */
export function normaliseWords(text: string): string {
  return text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
}

/** Why words are dropped: none heard, made up from a short sound (`HALLUCINATIONS`), or an echo
 *  (the barge-in rule: a short sound of under two words that began under the higher bar). */
export type DropReason = "none" | "made-up" | "echo";

/** Why the words `text` heard in an utterance of `ms` are not to be sent, or `null` when they are
 *  sent. `strictStart`: the utterance began under the higher bar. */
export function dropReason(text: string, ms: number, strictStart: boolean): DropReason | null {
  const words = cleanWords(text);
  if (words === "") return "none";
  if (ms < SHORT_UTTERANCE_MS && HALLUCINATIONS.includes(normaliseWords(words))) return "made-up";
  if (strictStart && ms < SHORT_BARGE_IN_MS && normaliseWords(words).split(" ").length < 2) return "echo";
  return null;
}

/** Whether words `text` heard in an utterance of `ms` are not to be sent (`dropReason`). */
export function dropWords(text: string, ms: number, strictStart: boolean): boolean {
  return dropReason(text, ms, strictStart) !== null;
}

/** The sounds the speech engine writes for no words, as the whole of its text. */
const MARKER = /\[\s*(blank[_ ]audio|silence|no speech|inaudible|music|noise|sound)\s*\]|\(\s*(blank[_ ]audio|silence|no speech|inaudible|music|noise|sound)\s*\)|\*\s*(silence|music|noise)\s*\*/gi;

/** The words of a transcription, without the engine's markers for no words; "" for none. */
export function cleanWords(text: string): string {
  const words = text.replace(MARKER, " ").replace(/\s+/g, " ").trim();
  // Punctuation alone ("." or "...") is no words either.
  return /[\p{L}\p{N}]/u.test(words) ? words : "";
}

/** The microphone's failure in DICTATE's words. */
function micWords(err: unknown): string {
  return err instanceof RecorderError ? (noticeText(err) ?? DICTATE.micFailed) : DICTATE.micFailed;
}

/** An error's message and next step. */
function errorWords(e: ErrorInfo | null | undefined): string {
  if (!e) return "";
  return e.nextStep ? `${e.message} ${e.nextStep}` : e.message;
}

/** [0.5.0 B5.1] Maps a failure to the button the paused Talk panel offers: `load` for an unloaded
 *  model, `choose` when no model is chosen, `retry` for any other failure, or `null` with no error. */
export function fixFor(e: ErrorInfo | null | undefined): TalkPauseFix {
  if (!e) return null;
  if (e.code === "model_not_loaded") return "load";
  if (e.code === "no_model") return "choose";
  return "retry";
}

/** [0.5.0 B5.1] Leaves out a "top of the chat" next step when the paused panel offers a button
 *  that performs that action directly. */
function pauseErrorWords(e: ErrorInfo | null | undefined, fix: TalkPauseFix): string {
  if (!e) return "";
  if ((fix === "load" || fix === "choose") && /at the top/i.test(e.nextStep)) return e.message;
  return errorWords(e);
}

function clearIdle(): void {
  if (idleTimer !== null) clearTimeout(idleTimer);
  idleTimer = null;
}

function clearStrict(): void {
  if (strictTimer !== null) clearTimeout(strictTimer);
  strictTimer = null;
}

/** Takes the timer of the notice down (the state is set by whoever calls this). */
function clearNotice(): void {
  if (noticeTimer !== null) clearTimeout(noticeTimer);
  noticeTimer = null;
}

/** [0.6.5 D3.2] Keeps the local chat model awake while Talk is actively running. */
let awakeTimer: ReturnType<typeof setInterval> | null = null;
function pingAwake(): void {
  try {
    const fn = ipc.keepChatModelAwake;
    if (typeof fn === "function") void fn().catch(() => undefined);
  } catch {
    // Partial ipc mock in unrelated tests.
  }
}
function clearAwake(): void {
  if (awakeTimer !== null) clearInterval(awakeTimer);
  awakeTimer = null;
}
function startAwake(): void {
  clearAwake();
  pingAwake();
  awakeTimer = setInterval(pingAwake, 60_000);
}

function strict(on: boolean): void {
  clearStrict();
  strictOn = on;
  listener?.setStrict(on);
}

/** Hearing on (start, end, cancel and limit passed on) or off (levels only). */
function hear(on: boolean): void {
  listener?.pauseHearing(!on);
}

/** [0.6.0 D7.3] Detaches and returns the active live utterance, if any. */
function detachLive(): LiveUtterance | null {
  const cur = live;
  live = null;
  if (cur) cur.ended = true;
  return cur;
}

/** [0.6.0 D7.3] Cancels the active live session, if any. */
function cancelLive(): void {
  dropLive(detachLive());
}

/** Cancels `session` (detached already), if any: its appends still waiting are dropped. */
function dropLive(session: LiveUtterance | null): void {
  if (!session) return;
  session.cancelled = true;
  if (!session.failed) void dictateCommands().liveCancel?.(session.id).catch(() => undefined);
}

/** Takes the oldest of the chunks waiting off their list, joined, as many as one append holds. */
function takeWaiting(waiting: Int16Array[]): Int16Array {
  let n = 0;
  let samples = 0;
  while (n < waiting.length && (n === 0 || samples + waiting[n]!.length <= APPEND_MAX_SAMPLES)) samples += waiting[n++]!.length;
  return concat(waiting.splice(0, n));
}

/** Lets the microphone go, cancels the transcription, clears the timers. */
function letGo(): void {
  clearIdle();
  clearStrict();
  clearNotice();
  clearAwake();
  ctrl?.abort();
  ctrl = null;
  listener?.close();
  listener = null;
  cancelLive();
  cancelTurning();
  quietStop?.();
  before = null;
  sending = false;
  turn = null;
  turnTimings = null;
  utter += 1;
  strictOn = false;
  strictStart = false;
}

/** Cancels the transcription on its way, if any. */
function cancelTurning(): void {
  if (turningTimer !== null) clearTimeout(turningTimer);
  turningTimer = null;
  if (request !== null) void dictateCommands().cancel(request).catch(() => undefined);
  request = null;
  dropLive(committing);
  committing = null;
}

/** The transcription on its way answered: nothing left to cancel or to time out. */
function turned(): void {
  if (turningTimer !== null) clearTimeout(turningTimer);
  turningTimer = null;
  request = null;
  committing = null;
}

/** The speech engine's answer for a sound with no words in it (src-tauri/src/dictate/errors.rs). */
const NOTHING_HEARD = "dictate_nothing_heard";

/** The newest message the open chat has stored (0 with none). */
function newestStored(): number {
  return Math.max(0, ...(useApp.getState().detail?.messages ?? []).map((m) => m.id));
}

function newTurn(since: number | null | undefined): Turn {
  return { since: since ?? newestStored(), errorSeen: useApp.getState().error, readingOver: false };
}

function stopNeedWatch(): void {
  for (const stop of needWatch) stop();
  needWatch = [];
}

function stopWatching(): void {
  for (const stop of watching) stop();
  watching = [];
}

/** The chat box's reason it can't send, as Talk sees it: the box's own when it said one, else
 *  no model for the open chat (or, with none open, no model loaded to start one with). */
function chatReason(): string | null {
  if (chatBlock !== null) return chatBlock;
  const { detail, runtime } = useApp.getState();
  if (detail) return detail.chat.modelRef ? null : TALK.needChat;
  return runtime?.state === "ready" || runtime?.state === "starting" ? null : TALK.needChat;
}

/** What is missing now, from what the stores know. */
function currentNeeds(): TalkNeed[] {
  const needs: TalkNeed[] = [];
  const status = useDictate.getState().status;
  if (!status?.installed) {
    const size = status?.offer?.sizeBytes ?? null;
    needs.push({
      need: "speech",
      sizeBytes: size,
      catalogId: status?.offer?.catalogId ?? null,
      line: status?.offer ? TALK.needSpeech(size === null ? null : formatBytes(size)) : TALK.noSpeechOffer,
    });
  }
  const models = useVoice.getState().models;
  if (!models || models.installed.length === 0) {
    const offer = models?.suggested.find((m) => m.installedId === null) ?? null;
    needs.push({
      need: "voice",
      sizeBytes: offer?.sizeBytes ?? null,
      catalogId: offer?.catalogId ?? null,
      line: offer ? TALK.needVoice(formatBytes(offer.sizeBytes)) : TALK.noVoiceOffer,
    });
  }
  const reason = chatReason();
  if (reason !== null) needs.push({ need: "chat", sizeBytes: null, catalogId: null, line: reason });
  return needs;
}

function sameNeeds(a: TalkNeed[], b: TalkNeed[]): boolean {
  return a.length === b.length && a.every((n, i) => n.need === b[i]!.need && n.line === b[i]!.line && n.sizeBytes === b[i]!.sizeBytes);
}

/** Resolves `true` once no reply is being written, `false` after `ms`, or at once when Talk
 *  pauses or ends (`letGo`: its subscription and timer are let go then, final review M-6). */
function quiet(ms: number): Promise<boolean> {
  if (turnChatId(useApp.getState()) === null) return Promise.resolve(true);
  quietStop?.();
  return new Promise((resolve) => {
    const done = (ok: boolean) => {
      clearTimeout(timer);
      unsubscribe();
      if (quietStop === stop) quietStop = null;
      resolve(ok);
    };
    const stop = () => done(false);
    const timer = setTimeout(stop, ms);
    const unsubscribe = useApp.subscribe((s) => {
      if (turnChatId(s) === null) done(true);
    });
    quietStop = stop;
  });
}

/** Words heard and not sent (the send refused, or waiting too long for a reply to end) go into
 *  the chat's draft, for the box to show when Talk ends (final review M-4): a draft already
 *  written is kept, the words added on a new line. Kept only there, in memory, as typed words. */
function keepWords(chatId: number | null, words: string): void {
  editDraft(chatId, (d) => ({ ...d, text: d.text === "" ? words : `${d.text}${d.text.endsWith("\n") ? "" : "\n"}${words}` }));
}

export const useTalk = create<TalkState>()((set, get) => {
  /** Moves to `phase` with its line; listening (re)starts the 60 s without speech. The notice
   *  belongs to the listening that follows a drop: any other phase takes it down (A8.1). */
  function go(phase: TalkPhase, line?: string): void {
    clearIdle();
    if (phase === "listening") {
      const mine = epoch;
      idleTimer = setTimeout(() => {
        idleTimer = null;
        if (epoch === mine && get().phase === "listening") pause(TALK.pausedIdle, "idle", null);
      }, IDLE_MS);
    }
    const notice = phase === "listening" ? get().notice : null;
    if (notice === null) clearNotice();
    const keepLive = phase === "hearing" || phase === "turning";
    set({
      phase,
      pausedBy: null,
      pauseFix: null,
      line: line ?? lineOf(phase),
      notice,
      ...(keepLive ? {} : { liveWords: "" }),
    });
  }

  /** Shows `text` in place of the line for `NOTICE_MS`, on screen only (A8.1). */
  function showNotice(text: string): void {
    clearNotice();
    set({ notice: text });
    noticeTimer = setTimeout(() => {
      noticeTimer = null;
      set({ notice: null });
    }, NOTICE_MS);
  }

  function lineOf(phase: TalkPhase): string {
    switch (phase) {
      case "checking":
        return TALK.checking;
      case "needs":
        return TALK.needs;
      case "listening":
        return TALK.listening;
      case "hearing":
        return TALK.hearing;
      case "turning":
        return TALK.turning;
      case "thinking":
        return TALK.thinking;
      case "speaking":
        return TALK.speaking;
      case "waiting":
        return TALK.waiting;
      case "paused":
        return TALK.paused;
      default:
        return "";
    }
  }

  /** Pauses with `line` (`by`: why, `fix`: panel action button): the microphone let go, nothing on
   *  its way acts, the reading stopped. */
  function pause(line: string, by: TalkPause = "failure", fix: TalkPauseFix = null): void {
    const phase = get().phase;
    if (phase === "off" || phase === "paused") return;
    epoch += 1;
    letGo();
    // Off first, so the reading stopped here is not taken for the turn's end.
    talkFollow(false);
    if (phase !== "needs" && phase !== "checking") useReadAloud.getState().stop();
    set({ phase: "paused", pausedBy: by, pauseFix: fix, line, liveWords: "", level: 0, notice: null });
  }

  /** Listening again (or, under an approval card, once it is answered). */
  function toListening(): void {
    if (get().phase === "waiting") {
      before = "listening";
      return;
    }
    hear(true);
    go("listening");
  }

  /** Whether a reply is being written in Talk's chat. */
  function running(): boolean {
    const chatId = get().chatId;
    return chatId !== null && turnChatId(useApp.getState()) === chatId;
  }

  /** Stops the reading and the reply, and hears what is said (`to`). */
  function interrupt(to: "hearing" | "listening"): void {
    const chatId = get().chatId;
    utter += 1;
    cancelLive();
    cancelTurning();
    // The reply stopped here is not waited for any more: its end says nothing.
    turn = null;
    // The phase first: the reading stopped below is not the turn's end for `onReadingEnded`.
    go(to);
    useReadAloud.getState().stop();
    // At once, not after the tail: the person is speaking over it.
    strict(false);
    hear(true);
    const app = useApp.getState();
    if (chatId !== null && turnChatId(app) === chatId) void app.stop(chatId);
  }

  /** A reply Talk did not send started in its chat (Regenerate, Continue, Edit and send, or one
   *  running when Talk started): Talk takes it on as its own, as if it had sent it. */
  function adopt(since: number | null | undefined): void {
    const phase = get().phase;
    if (phase !== "listening" && phase !== "hearing" && phase !== "turning") return;
    utter += 1;
    cancelLive();
    cancelTurning();
    turn = newTurn(since);
    go("thinking");
    // Pausing during an utterance cancels it (the phase is set first).
    hear(false);
  }

  /** [0.6.0 D7.3] Opens a live loopback WebSocket transcription session for the utterance starting now. */
  function beginLive(mine: number): void {
    cancelLive();
    set({ liveWords: "" });
    const cmds = dictateCommands();
    if (!cmds.liveStart || !cmds.liveAppend || !cmds.liveCommit) return;
    lastId += 1;
    const id = `talk-live-${Date.now().toString(36)}-${lastId}`;
    const session: LiveUtterance = {
      id,
      ready: Promise.resolve(false),
      waiting: [],
      tail: Promise.resolve(),
      text: "",
      failed: false,
      ended: false,
      cancelled: false,
    };
    live = session;
    session.ready = cmds
      .liveStart(id)
      .then(() => {
        if (epoch !== mine || session.ended || live !== session) {
          void cmds.liveCancel?.(id).catch(() => undefined);
          return false;
        }
        return true;
      })
      .catch(() => {
        session.failed = true;
        if (live === session) set({ liveWords: "" });
        return false;
      });
  }

  /** [0.6.0 D7.3] Streams one 16 kHz mono Int16 chunk to the active live session (memory only). */
  function pushLiveChunk(pcm: Int16Array): void {
    const session = live;
    const cmds = dictateCommands();
    if (!session || session.failed || session.ended || !cmds.liveAppend) return;
    session.waiting.push(pcm.slice());
    // One append at a time, in the order heard, and on past the utterance's end: the last chunk
    // comes just before it, and the commit waits for them all (`transcribe`). What waited behind
    // an append goes together in the next, so a slow one is caught up with.
    session.tail = session.tail.then(async () => {
      if (!(await session.ready) || session.failed || session.cancelled) return;
      const samples = takeWaiting(session.waiting);
      if (samples.length === 0) return;
      try {
        await cmds.liveAppend!(session.id, new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength));
      } catch {
        dropLive(session);
        session.failed = true;
        if (live === session) set({ liveWords: "" });
      }
    });
  }

  /** Decides what follows Talk's reply once it is no longer written: a failure pauses; else,
   *  once its reading is over (or with none on its way), listening again. The one place this is
   *  decided, whichever is heard first: the reply's end or its reading's. */
  function settle(): void {
    const t = turn;
    if (t === null) return;
    const phase = get().phase;
    if (phase !== "thinking" && phase !== "speaking" && phase !== "waiting") return;
    if (running()) return;
    const failure = turnFailure(t);
    if (failure !== null) {
      turn = null;
      // The send's failure: whether the words were stored is known once `send` answers.
      if (sending) failedSend = sendCount;
      const fix = fixFor(failure);
      const words = pauseErrorWords(failure, fix);
      pause(sending ? TALK.sendFailed(words) : TALK.replyFailed(words), "failure", fix);
      return;
    }
    if (!t.readingOver && useReadAloud.getState().reading !== null) return;
    turn = null;
    toListening();
  }

  /** Why Talk's reply failed, if it did: an error the app said as it ended (one set while it ran
   *  belongs to something else, such as a search), or a reply stored with an error. */
  function turnFailure(t: Turn): ErrorInfo | null {
    const s = useApp.getState();
    if (s.error !== null && s.error !== t.errorSeen) return s.error;
    const chatId = get().chatId;
    if (s.detail?.chat.id !== chatId || chatId === null) return null;
    const since = t.since ?? 0;
    const failed = s.detail.messages.find((m) => m.role === "assistant" && m.id > since && m.status === "error");
    return failed ? (failed.error ?? { code: "error", message: "", nextStep: "", details: "" }) : null;
  }

  /** Opens the microphone and listens. */
  async function open(mine: number): Promise<void> {
    stopNeedWatch();
    set({ phase: "checking", pausedBy: null, pauseFix: null, line: TALK.checking, liveWords: "", needs: [] });
    talkFollow(true);
    const c = new AbortController();
    ctrl = c;
    // [0.5.0 A8.2] Settings → Voice not read yet (the read made when the chat was drawn failed, or
    // is still on its way): once more here, so a saved Short or Long is not forgotten. If it
    // cannot be read, the pause is Normal and Talk listens all the same.
    const voice = useVoice.getState();
    if (voice.prefs === null) await voice.refreshPrefs().catch((e: unknown) => console.warn("Talk: Settings → Voice could not be read", e));
    if (c.signal.aborted || epoch !== mine) return;
    let l: Listener;
    try {
      l = await makeListener((e) => onEvent(mine, e), {
        // [0.5.0 A8.2] *How long a pause ends my turn*, as Settings → Voice has it now: read each
        // time Talk starts listening, so a change is used the next time and never mid-listening.
        vad: talkPauseVad(useVoice.getState().prefs?.talkPause ?? "normal"),
        avoidLoopback: true,
        deviceId: loadVoiceMicId(),
        signal: c.signal,
        onLost: (err) => {
          if (epoch === mine) pause(TALK.micFailed(micWords(err)), "failure", "retry");
        },
        onSpeechChunk: (pcm) => {
          if (epoch === mine) pushLiveChunk(pcm);
        },
      });
    } catch (err) {
      // Ended (or paused) while it opened: its rejection is the abort's, not a failure.
      if (c.signal.aborted || epoch !== mine) return;
      pause(TALK.micFailed(micWords(err)), "failure", "retry");
      return;
    }
    if (c.signal.aborted || epoch !== mine) {
      l.close();
      return;
    }
    listener = l;
    startAwake();
    // A reading already playing (not Talk's): the higher bar while it plays.
    if (useReadAloud.getState().playing) strict(true);
    go("listening");
    // A reply already being written in this chat is taken on; a card already waiting is waited for.
    if (running()) adopt(useApp.getState().generation?.since);
    approvalsChanged();
  }

  function onEvent(mine: number, e: VadEvent): void {
    if (epoch !== mine) return;
    const phase = get().phase;
    switch (e.type) {
      case "level":
        set({ level: e.level });
        return;
      case "start":
        strictStart = strictOn;
        if (phase === "listening") {
          go("hearing");
          beginLive(mine);
        } else if (phase === "speaking") {
          interrupt("hearing");
          beginLive(mine);
        }
        return;
      case "cancel":
        cancelLive();
        set({ liveWords: "" });
        if (phase === "hearing") go("listening");
        else if (phase === "waiting" && before === "hearing") before = "listening";
        return;
      case "end":
      case "limit": {
        const liveSession = detachLive();
        if (phase === "hearing" || phase === "listening") void transcribe(mine, e.audio, liveSession);
        else dropLive(liveSession);
        return;
      }
    }
  }

  async function transcribe(mine: number, audio: Int16Array, liveSession: LiveUtterance | null): Promise<void> {
    turnTimings = { speechEnd: performance.now() };
    go("turning");
    hear(false);
    utter += 1;
    const u = utter;
    lastId += 1;
    const id = `talk-${Date.now().toString(36)}-${lastId}`;
    request = id;
    const current = () => epoch === mine && request === id && utter === u;
    turningTimer = setTimeout(() => {
      turningTimer = null;
      if (current()) pause(TALK.turningTimeout, "timeout", "retry");
    }, TURNING_TIMEOUT_MS);
    let text: string | null = null;
    // [0.6.0 D7.3] Prefer committing the live session; on any live error fall back cleanly to
    // one-shot `transcribe` using the audio VAD already holds in memory.
    const cmds = dictateCommands();
    if (liveSession && !liveSession.failed && cmds.liveCommit) {
      try {
        committing = liveSession;
        const ok = await liveSession.ready;
        await liveSession.tail;
        if (!current()) return;
        if (ok && !liveSession.failed) {
          const res = await cmds.liveCommit(liveSession.id);
          if (!current()) return;
          if (res.text.trim() !== "") text = res.text;
        }
      } catch {
        dropLive(liveSession);
        liveSession.failed = true;
      }
      if (committing === liveSession) committing = null;
    }
    if (text === null) {
      try {
        const bytes = new Uint8Array(audio.buffer, audio.byteOffset, audio.byteLength);
        ({ text } = await cmds.transcribe(bytes, "pcm16k", id));
      } catch (err) {
        if (!current()) return;
        // A sound with no words in it (a cough, a laugh, a door): the engine answers that it heard
        // none, as `dictate_nothing_heard`. That is no failure: as for no words, back to listening.
        if (toErrorInfo(err).code === NOTHING_HEARD) {
          turned();
          toListening();
          approvalsChanged();
          return;
        }
        cancelTurning();
        pause(TALK.heardFailed(noticeText(err) ?? ""), "failure", "retry");
        return;
      }
    }
    if (!current()) return;
    if (turnTimings !== null) turnTimings.transcriptAt = performance.now();
    turned();
    set({ liveWords: "" });
    const ms = (audio.length / SAMPLE_RATE) * 1000;
    const drop = dropReason(text, ms, strictStart);
    if (drop !== null) {
      turnTimings = null;
      toListening();
      // A card that came meanwhile is waited for.
      approvalsChanged();
      // Words the engine made up from a short sound are said on screen, not sent (A8.1). An echo
      // drop shows nothing: the app heard its own reply, and nobody said anything to answer.
      // The phase check: a card that came meanwhile has just taken Talk to waiting (above), and
      // the notice must not take the card's line.
      if (drop === "made-up" && get().phase === "listening") showNotice(TALK.notCaught);
      return;
    }
    // A card came while the words were turned into text: nothing is sent while it is open.
    const chatId = get().chatId;
    if (chatId !== null && useApp.getState().approvals.some((a) => a.chatId === chatId)) {
      before = "listening";
      go("waiting");
      return;
    }
    await sendWords(mine, u, cleanWords(text));
  }

  async function sendWords(mine: number, u: number, words: string): Promise<void> {
    go("thinking");
    /** The words are still to be sent: Talk not ended or paused, and no tap, barge-in or reply
     *  taken on since they were heard. */
    const current = () => epoch === mine && utter === u && get().phase === "thinking";
    // The reply just interrupted may still be ending.
    if (turnChatId(useApp.getState()) !== null) {
      const ok = await quiet(QUIET_WAIT_MS);
      if (!current()) return;
      if (!ok) {
        keepWords(get().chatId, words);
        return pause(`${TALK.busy} ${TALK.wordsKept}`, "busy", null);
      }
    }
    sending = true;
    const sent = ++sendCount;
    turn = newTurn(null);
    // `send` never rejects; a throw all the same counts as refused.
    const ok = await useApp
      .getState()
      .send(words)
      .catch(() => false);
    if (epoch === mine) sending = false;
    // The app said the refusal before `send` answered, and that paused Talk (`settle`): the send
    // stored nothing, so the words go to the chat box, and the pause line says so (N-2).
    if (failedSend === sent) {
      failedSend = null;
      if (!ok && get().phase === "paused" && get().pausedBy === "failure") {
        keepWords(get().chatId, words);
        set({ line: `${get().line} ${TALK.wordsKept}` });
      }
      return;
    }
    // Sent, or the person moved on meanwhile (a tap stopped it): nothing more to say.
    if (ok || !current()) return;
    keepWords(get().chatId, words);
    const t = turn;
    turn = null;
    const failure = t ? turnFailure(t) : null;
    // The pause line says where the words went (re-review N-2).
    if (failure) {
      const fix = fixFor(failure);
      pause(`${TALK.sendFailed(pauseErrorWords(failure, fix))} ${TALK.wordsKept}`, "failure", fix);
    } else pause(`${TALK.busy} ${TALK.wordsKept}`, "busy", null);
  }

  function readingStarted(chatId: number): void {
    if (chatId !== get().chatId || turn === null) return;
    if (turnTimings !== null && !turnTimings.recorded) {
      const now = performance.now();
      const heardMs = Math.max(0, Math.round((turnTimings.transcriptAt ?? now) - turnTimings.speechEnd));
      const replyStartMs = Math.max(0, Math.round((turnTimings.firstReplyAt ?? now) - turnTimings.speechEnd));
      const firstAudioMs = Math.max(0, Math.round(now - turnTimings.speechEnd));
      turnTimings.recorded = true;
      set({ lastTimings: { heardMs, replyStartMs, firstAudioMs } });
    }
    const phase = get().phase;
    // The higher bar is already on: the sound is playing (`soundChanged`).
    if (phase === "thinking") {
      hear(true);
      go("speaking");
    } else if (phase === "waiting" && before === "thinking") {
      before = "speaking";
    }
  }

  function readingEnded(e: ReadingEnd): void {
    if (e.chatId !== get().chatId) return;
    const phase = get().phase;
    if (phase !== "thinking" && phase !== "speaking" && phase !== "waiting") return;
    if (e.how === "failed") return pause(TALK.voiceFailed(errorWords(e.error)), "failure", "retry");
    if (e.how === "stopped") {
      // Stopped by the person (Stop reading, another reply's speaker button, Stop) or by another
      // sound: Talk stops waiting on this reply and listens; the reply goes on on screen.
      if (turn === null && phase === "waiting") return;
      turn = null;
      toListening();
      return;
    }
    if (turn === null) {
      if (phase !== "waiting") toListening();
      return;
    }
    turn.readingOver = true;
    settle();
  }

  /** A reading started or stopped playing: whatever it reads, the higher bar is on while it
   *  plays and 300 ms after (its echo's tail), so Talk never listens at the normal bar under it. */
  function soundChanged(playing: boolean): void {
    if (playing) {
      strict(true);
      return;
    }
    clearStrict();
    strictTimer = setTimeout(() => {
      strictTimer = null;
      strictOn = false;
      listener?.setStrict(false);
    }, STRICT_TAIL_MS);
  }

  function approvalsChanged(): void {
    const chatId = get().chatId;
    const phase = get().phase;
    const asking = chatId !== null && useApp.getState().approvals.some((a) => a.chatId === chatId);
    // While turning, the words are held back when they come (`transcribe`).
    if (asking && (phase === "listening" || phase === "hearing" || phase === "thinking" || phase === "speaking")) {
      before = phase;
      // The phase first: a `cancel` that pausing hearing gives lands in `before`.
      go("waiting");
      hear(false);
    } else if (!asking && phase === "waiting") {
      let back = before ?? "listening";
      before = null;
      // The reply was let go meanwhile: nothing to go back to.
      if ((back === "thinking" || back === "speaking") && turn === null) back = "listening";
      if (back === "thinking") go("thinking");
      else if (back === "speaking") {
        hear(true);
        go("speaking");
      } else {
        hear(true);
        go("listening");
      }
      // The reply may have ended while the card waited.
      settle();
    }
  }

  /** While in "needs": what changed may have brought what was missing. */
  function recheck(): void {
    if (get().phase !== "needs") return;
    const needs = currentNeeds();
    if (needs.length === 0) {
      void open(epoch);
      return;
    }
    // The voice model's failure (`getNeed`) goes with its need.
    if (!sameNeeds(needs, get().needs)) set({ needs, ...(needs.some((n) => n.need === "voice") ? {} : { line: TALK.needs }) });
  }

  function watchNeeds(): void {
    stopNeedWatch();
    needWatch = [
      useDictate.subscribe((now, was) => {
        if (now.status !== was.status) recheck();
      }),
      useVoice.subscribe((now, was) => {
        if (now.models !== was.models) recheck();
      }),
      useApp.subscribe((now, was) => {
        if (now.detail?.chat.modelRef !== was.detail?.chat.modelRef || now.runtime?.state !== was.runtime?.state) recheck();
      }),
    ];
  }

  /** What ends Talk, and what it follows, for the whole Talk. */
  function watch(): void {
    stopWatching();
    const onModels = (e: Event) => {
      if ((e as CustomEvent<unknown>).detail === "compare") get().end();
    };
    window.addEventListener("app:open-models", onModels);
    watching = [
      () => window.removeEventListener("app:open-models", onModels),
      useApp.subscribe((now, was) => {
        if (get().phase === "off") return;
        if (now.activeChatId !== was.activeChatId) {
          // Talk's first send, with no chat open, made the chat: Talk goes on in it.
          if (sending && get().chatId === null && now.activeChatId !== null) set({ chatId: now.activeChatId });
          else get().end();
          return;
        }
        const chatId = get().chatId;
        const runs = (x: typeof now) => chatId !== null && turnChatId(x) === chatId;
        // An error set while the reply runs, or after it ended while its reading plays, is not the
        // reply's: only one set in the very update that ends it is, or one set while Talk's own
        // send is on its way (a refusal).
        if (turn !== null && !sending && now.error !== was.error && !(runs(was) && !runs(now))) turn.errorSeen = now.error;
        if (now.approvals !== was.approvals) approvalsChanged();
        const g = now.generation;
        if (g !== null && g.chatId === chatId && g.text.trim() !== "" && turnTimings !== null && turnTimings.firstReplyAt === undefined) {
          turnTimings.firstReplyAt = performance.now();
        }
        if (g !== null && was.generation === null && g.chatId === chatId) {
          if (sending && turn !== null) turn.since = g.since ?? turn.since;
          else if (!sending) adopt(g.since);
        }
        if (runs(was) && !runs(now)) settle();
      }),
      useStudio.subscribe((now, was) => {
        if (now.view !== was.view && now.view !== "chat") get().end();
      }),
      useReadAloud.subscribe((now, was) => {
        if (get().phase === "off") return;
        if (now.playing !== was.playing) soundChanged(now.playing);
        // A reading that ends saying nothing (not Talk's own) may be what the reply waited on.
        if (was.reading !== null && now.reading === null) settle();
      }),
      // The speech model Talk got from its needs is ready: Talk goes on by itself, and the box's
      // "ready, press the mic" line, hidden under Talk, would be left out of place for when it
      // ends (final review M-1). The mic button is off while Talk is on: the line is Talk's.
      useDictate.subscribe((now, was) => {
        const n = now.notice;
        if (n !== was.notice && n?.where === "chat" && n.kind === "info" && n.text === DICTATE.ready) now.dismissNotice();
      }),
      onReadingStarted(readingStarted),
      onReadingEnded(readingEnded),
    ];
    // [0.6.0 D7.3] Subscribe to partial live speech words for the whole Talk session.
    const cmds = dictateCommands();
    if (cmds.onLiveDelta) {
      let alive = true;
      let stopDelta: (() => void) | null = null;
      void cmds
        .onLiveDelta((delta) => {
          if (!alive || !live || live.failed || live.id !== delta.id) return;
          live.text += delta.text;
          const next = live.text.trim();
          if (next) set({ liveWords: next });
        })
        .then((unlisten) => {
          if (alive) stopDelta = unlisten;
          else unlisten();
        })
        .catch(() => undefined);
      watching.push(() => {
        alive = false;
        stopDelta?.();
      });
    }
  }

  return {
    phase: "off",
    pausedBy: null,
    pauseFix: null,
    level: 0,
    line: "",
    liveWords: "",
    lastTimings: null,
    notice: null,
    needs: [],
    chatId: null,

    async start() {
      const phase = get().phase;
      if (phase !== "off" && phase !== "paused" && phase !== "needs") return;
      // The mic button is recording or turning its speech into text.
      if (useDictate.getState().phase !== "idle") return;
      if (phase === "off") watch();
      epoch += 1;
      const mine = epoch;
      letGo();
      stopNeedWatch();
      set({
        phase: "checking",
        pausedBy: null,
        pauseFix: null,
        line: TALK.checking,
        liveWords: "",
        needs: [],
        level: 0,
        notice: null,
        chatId: phase === "off" ? useApp.getState().activeChatId : get().chatId,
      });
      const voice = useVoice.getState();
      /** The voice models, read after Settings → Voice when Voice has not read it yet, so the
       *  model the store chooses as it reads them is the saved default (and a model that arrives
       *  later is saved as the default while there is none: re-review N-1). */
      const readVoice = async () => {
        if (voice.prefs === null) await voice.refreshPrefs().catch((e: unknown) => console.warn("Talk: Settings → Voice could not be read", e));
        await voice.refreshModels().catch((e: unknown) => console.warn("Talk: the voice models could not be read", e));
      };
      await Promise.all([
        useDictate.getState().refresh(),
        voice.models === null || voice.models.installed.length === 0 ? readVoice() : null,
      ]);
      if (epoch !== mine || get().phase !== "checking") return;
      const needs = currentNeeds();
      if (needs.length > 0) {
        set({ phase: "needs", line: TALK.needs, liveWords: "", needs });
        watchNeeds();
        return;
      }
      await open(mine);
    },

    end() {
      const phase = get().phase;
      if (phase === "off") return;
      epoch += 1;
      letGo();
      stopNeedWatch();
      stopWatching();
      talkFollow(false);
      if (phase !== "needs" && phase !== "checking" && phase !== "paused") useReadAloud.getState().stop();
      set({ phase: "off", pausedBy: null, pauseFix: null, level: 0, line: "", liveWords: "", notice: null, needs: [], chatId: null });
    },

    tap() {
      const phase = get().phase;
      if (phase === "speaking" || phase === "thinking") interrupt("listening");
      else if (phase === "paused" || phase === "needs") void get().start();
    },

    async getNeed(need) {
      const item = get().needs.find((n) => n.need === need);
      if (!item) return;
      if (need === "speech") {
        await useDictate.getState().getModel("chat");
      } else if (need === "voice" && item.catalogId !== null) {
        // Asked for again: the last try's failure is no longer the line.
        if (get().phase === "needs") set({ line: TALK.needs });
        try {
          await useVoice.getState().downloadSuggested(item.catalogId);
        } catch (err) {
          if (get().phase === "needs") set({ line: errorWords(toErrorInfo(err)) });
        }
      }
    },

    setChatBlock(reason) {
      if (reason === chatBlock) return;
      chatBlock = reason;
      recheck();
    },
  };
});

// The mic button starts nothing while Talk is on.
setMicTaken(() => useTalk.getState().phase !== "off");
