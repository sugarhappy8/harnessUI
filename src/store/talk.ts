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
//   at a time, through store/dictate.ts's commands); nothing new is heard meanwhile. No words (or
//   only a "[BLANK_AUDIO]" kind of marker): back to listening, nothing sent.
// - thinking: the words are sent in the open chat (`useApp.send`); nothing is heard until the
//   reply speaks.
// - speaking: the reply is read aloud as it is written (store/readAloud.ts, `talkFollow`), with
//   the detector's higher bar to start (`setStrict`) from its first sound until 300 ms after the
//   reading ends, so its own sound from the speakers does not interrupt it. Someone speaking over
//   it anyway (`start`), or a tap on the circle, interrupts it: the reading and the reply stop,
//   and what they say is heard (a tap: listening).
// - waiting: an approval card for this chat is on screen. Nothing is heard until every card is
//   answered by click; then it goes back to where it was. Nothing heard ever answers a card.
// - paused: 60 s of listening with nothing said, or a failure (the microphone, the speech engine,
//   the send, the reply, the voice): the microphone is let go and `line` says why. A tap starts
//   again (checking the needs again). A failure never repeats by itself.
//
// Talk ends (the microphone let go, the transcription cancelled, the reading stopped; a reply on
// its way keeps being written on screen) on `end()` (End, Esc), another chat, leaving the chat
// view, or opening Models → Compare. Every async answer of an earlier Talk or of a Talk that
// paused since acts on nothing (`epoch`).
//
// The mic button and Talk exclude each other. Nothing heard or said is written or logged here:
// each utterance is dropped once it is turned into text, and the words go only into the chat.
import { create } from "zustand";
import { RecorderError } from "../lib/dictate/recorder";
import { makeListener, type Listener } from "../lib/talk/listener";
import type { VadEvent } from "../lib/talk/vad";
import type { ErrorInfo } from "../lib/types";
import { formatBytes } from "../lib/format";
import { DICTATE, TALK } from "../lib/words";
import { toErrorInfo, turnChatId, useApp, type Generation } from "./app";
import { dictateCommands, noticeText, setMicTaken, useDictate } from "./dictate";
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

export interface TalkState {
  phase: TalkPhase;
  /** The microphone's level, 0..1, as the detector gives it (not smoothed). */
  level: number;
  /** The panel's one line: what it is doing, or why it paused. */
  line: string;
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
   *  starts again. */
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

/** Counts Talks begun, paused and ended: an answer for an earlier count acts on nothing. */
let epoch = 0;
let ctrl: AbortController | null = null;
let listener: Listener | null = null;
/** The transcription on its way, for `cancel`. */
let request: string | null = null;
let lastId = 0;
let idleTimer: ReturnType<typeof setTimeout> | null = null;
let strictTimer: ReturnType<typeof setTimeout> | null = null;
/** The phase an approval card interrupted. */
let before: TalkPhase | null = null;
/** What ends Talk and what it follows, from `start()` (from off) to `end()`. */
let watching: (() => void)[] = [];
/** What re-checks the needs, while `phase` is "needs". */
let needWatch: (() => void)[] = [];
let chatBlock: string | null = null;
/** Whether the listener has the higher bar on now, and whether the utterance under way began
 *  with it on. */
let strictOn = false;
let strictStart = false;
/** Talk's send is on its way (`useApp.send` has not answered): a failure then is the send's. */
let sending = false;
/** The reply being written now is the one Talk's send started (not one it interrupted, still
 *  ending): only its end can pause Talk or bring it back to listening. */
let ownTurn = false;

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

/** Lowercase, with punctuation, brackets and extra spaces taken out: "[BLANK_AUDIO]" ->
 *  "blank audio", " Thank you. " -> "thank you". */
export function normaliseWords(text: string): string {
  return text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
}

/** Whether words `text` heard in an utterance of `ms` are not to be sent: none, made up from a
 *  short sound, or (`strictStart`: it began under the higher bar) a short one of under two words. */
export function dropWords(text: string, ms: number, strictStart: boolean): boolean {
  const words = cleanWords(text);
  if (words === "") return true;
  if (ms < SHORT_UTTERANCE_MS && HALLUCINATIONS.includes(normaliseWords(words))) return true;
  if (strictStart && ms < SHORT_BARGE_IN_MS && normaliseWords(words).split(" ").length < 2) return true;
  return false;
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

function clearIdle(): void {
  if (idleTimer !== null) clearTimeout(idleTimer);
  idleTimer = null;
}

function clearStrict(): void {
  if (strictTimer !== null) clearTimeout(strictTimer);
  strictTimer = null;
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

/** Lets the microphone go, cancels the transcription, clears the timers. */
function letGo(): void {
  clearIdle();
  clearStrict();
  ctrl?.abort();
  ctrl = null;
  listener?.close();
  listener = null;
  if (request !== null) void dictateCommands().cancel(request).catch(() => undefined);
  request = null;
  before = null;
  sending = false;
  ownTurn = false;
  strictOn = false;
  strictStart = false;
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

/** Resolves `true` once no reply is being written, `false` after `ms`. */
function quiet(ms: number): Promise<boolean> {
  if (turnChatId(useApp.getState()) === null) return Promise.resolve(true);
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      unsubscribe();
      resolve(false);
    }, ms);
    const unsubscribe = useApp.subscribe((s) => {
      if (turnChatId(s) !== null) return;
      clearTimeout(timer);
      unsubscribe();
      resolve(true);
    });
  });
}

export const useTalk = create<TalkState>()((set, get) => {
  /** Moves to `phase` with its line; listening (re)starts the 60 s without speech. */
  function go(phase: TalkPhase, line?: string): void {
    clearIdle();
    if (phase === "listening") {
      const mine = epoch;
      idleTimer = setTimeout(() => {
        idleTimer = null;
        if (epoch === mine && get().phase === "listening") pause(TALK.pausedIdle);
      }, IDLE_MS);
    }
    set({ phase, line: line ?? lineOf(phase) });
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

  /** Pauses with `line`: the microphone let go, nothing on its way acts, the reading stopped. */
  function pause(line: string): void {
    const phase = get().phase;
    if (phase === "off" || phase === "paused") return;
    epoch += 1;
    letGo();
    // Off first, so the reading stopped here is not taken for the turn's end.
    talkFollow(false);
    if (phase !== "needs" && phase !== "checking") useReadAloud.getState().stop();
    set({ phase: "paused", line, level: 0 });
  }

  /** Stops the reading and the reply, and hears what is said (`to`). */
  function interrupt(to: "hearing" | "listening"): void {
    const chatId = get().chatId;
    // The reply stopped here is not waited for any more: its end says nothing.
    ownTurn = false;
    // The phase first: the reading stopped below is not the turn's end for `onReadingEnded`.
    go(to);
    strict(false);
    hear(true);
    useReadAloud.getState().stop();
    const app = useApp.getState();
    if (chatId !== null && turnChatId(app) === chatId) void app.stop(chatId);
  }

  /** Opens the microphone and listens. */
  async function open(mine: number): Promise<void> {
    stopNeedWatch();
    set({ phase: "checking", line: TALK.checking, needs: [] });
    talkFollow(true);
    const c = new AbortController();
    ctrl = c;
    let l: Listener;
    try {
      l = await makeListener((e) => onEvent(mine, e), {
        signal: c.signal,
        onLost: (err) => {
          if (epoch === mine) pause(TALK.micFailed(micWords(err)));
        },
      });
    } catch (err) {
      // Ended (or paused) while it opened: its rejection is the abort's, not a failure.
      if (c.signal.aborted || epoch !== mine) return;
      pause(TALK.micFailed(micWords(err)));
      return;
    }
    if (c.signal.aborted || epoch !== mine) {
      l.close();
      return;
    }
    listener = l;
    go("listening");
    // A card already waiting for this chat.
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
        if (phase === "listening") go("hearing");
        else if (phase === "speaking") interrupt("hearing");
        return;
      case "cancel":
        if (phase === "hearing") go("listening");
        else if (phase === "waiting" && before === "hearing") before = "listening";
        return;
      case "end":
      case "limit":
        if (phase === "hearing" || phase === "listening") void transcribe(mine, e.audio);
        return;
    }
  }

  async function transcribe(mine: number, audio: Int16Array): Promise<void> {
    go("turning");
    hear(false);
    lastId += 1;
    const id = `talk-${Date.now().toString(36)}-${lastId}`;
    request = id;
    let text: string;
    try {
      const bytes = new Uint8Array(audio.buffer, audio.byteOffset, audio.byteLength);
      ({ text } = await dictateCommands().transcribe(bytes, "pcm16k", id));
    } catch (err) {
      if (epoch !== mine || request !== id) return;
      request = null;
      pause(TALK.heardFailed(noticeText(err) ?? ""));
      return;
    }
    if (epoch !== mine || request !== id) return;
    request = null;
    const ms = (audio.length / SAMPLE_RATE) * 1000;
    if (dropWords(text, ms, strictStart)) {
      hear(true);
      go("listening");
      return;
    }
    await sendWords(mine, cleanWords(text));
  }

  async function sendWords(mine: number, words: string): Promise<void> {
    go("thinking");
    // The reply just interrupted may still be ending.
    if (turnChatId(useApp.getState()) !== null) {
      const ok = await quiet(QUIET_WAIT_MS);
      if (epoch !== mine) return;
      if (!ok) return pause(TALK.busy);
    }
    sending = true;
    // `send` never rejects; a throw all the same counts as refused.
    const ok = await useApp
      .getState()
      .send(words)
      .catch(() => false);
    if (epoch === mine) sending = false;
    // Sent, or the person moved on meanwhile (a tap stopped it): nothing more to say.
    if (epoch !== mine || ok || get().phase !== "thinking") return;
    const error = useApp.getState().error;
    pause(error ? TALK.sendFailed(errorWords(error)) : TALK.busy);
  }

  /** The reply of Talk's chat ended (`g` was it): a failure pauses. Otherwise the reading's end
   *  says what comes next; with no reading at all (the chat not drawn), listening again. */
  function turnEnded(g: Generation): void {
    const s = useApp.getState();
    const phase = get().phase;
    if (phase !== "thinking" && phase !== "speaking" && phase !== "waiting") return;
    let failure: ErrorInfo | null = s.error;
    if (failure === null && s.detail?.chat.id === g.chatId) {
      const since = g.since ?? 0;
      const failed = s.detail.messages.find((m) => m.role === "assistant" && m.id > since && m.status === "error");
      if (failed) failure = failed.error ?? { code: "error", message: "", nextStep: "", details: "" };
    }
    if (failure !== null) {
      pause(sending ? TALK.sendFailed(errorWords(failure)) : TALK.replyFailed(errorWords(failure)));
      return;
    }
    const mine = epoch;
    setTimeout(() => {
      // Read aloud has heard the end too by now: with no reading on its way, nothing will say so.
      if (epoch === mine && get().phase === "thinking" && useReadAloud.getState().reading === null) {
        hear(true);
        go("listening");
      }
    }, 0);
  }

  function readingStarted(chatId: number): void {
    if (chatId !== get().chatId) return;
    const phase = get().phase;
    if (phase === "thinking") {
      strict(true);
      hear(true);
      go("speaking");
    } else if (phase === "waiting" && before === "thinking") {
      strict(true);
      before = "speaking";
    }
  }

  function readingEnded(e: ReadingEnd): void {
    if (e.chatId !== get().chatId) return;
    const phase = get().phase;
    if (phase !== "thinking" && phase !== "speaking" && phase !== "waiting") return;
    if (e.how === "failed") return pause(TALK.voiceFailed(errorWords(e.error)));
    // The higher bar stays a moment, for the tail of the reply's echo.
    clearStrict();
    strictTimer = setTimeout(() => {
      strictTimer = null;
      strictOn = false;
      listener?.setStrict(false);
    }, STRICT_TAIL_MS);
    if (phase === "waiting") {
      before = "listening";
      return;
    }
    hear(true);
    go("listening");
  }

  function approvalsChanged(): void {
    const chatId = get().chatId;
    const phase = get().phase;
    const asking = chatId !== null && useApp.getState().approvals.some((a) => a.chatId === chatId);
    if (asking && (phase === "listening" || phase === "hearing" || phase === "thinking" || phase === "speaking")) {
      before = phase;
      // The phase first: a `cancel` that pausing hearing gives lands in `before`.
      go("waiting");
      hear(false);
    } else if (!asking && phase === "waiting") {
      const back = before ?? "listening";
      before = null;
      if (back === "thinking") go("thinking");
      else if (back === "speaking") {
        hear(true);
        go("speaking");
      } else {
        hear(true);
        go("listening");
      }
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
    if (!sameNeeds(needs, get().needs)) set({ needs });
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
        if (now.approvals !== was.approvals) approvalsChanged();
        if (sending && was.generation === null && now.generation !== null && now.generation.chatId === get().chatId) ownTurn = true;
        const g = was.generation;
        if (g !== null && g.chatId === get().chatId && now.generation?.chatId !== g.chatId && ownTurn) {
          ownTurn = false;
          turnEnded(g);
        }
      }),
      useStudio.subscribe((now, was) => {
        if (now.view !== was.view && now.view !== "chat") get().end();
      }),
      onReadingStarted(readingStarted),
      onReadingEnded(readingEnded),
    ];
  }

  return {
    phase: "off",
    level: 0,
    line: "",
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
      set({ phase: "checking", line: TALK.checking, needs: [], level: 0, chatId: phase === "off" ? useApp.getState().activeChatId : get().chatId });
      const voice = useVoice.getState();
      await Promise.all([
        useDictate.getState().refresh(),
        voice.models === null || voice.models.installed.length === 0
          ? voice.refreshModels().catch((e: unknown) => console.warn("Talk: the voice models could not be read", e))
          : null,
      ]);
      if (epoch !== mine || get().phase !== "checking") return;
      const needs = currentNeeds();
      if (needs.length > 0) {
        set({ phase: "needs", line: TALK.needs, needs });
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
      set({ phase: "off", level: 0, line: "", needs: [], chatId: null });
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
