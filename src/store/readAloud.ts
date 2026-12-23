// Reading a reply aloud in the chat (0.3.0 Task W4, design 6.6). The speaker button after Copy
// reads a finished reply as its plain words (lib/speech.ts) with Settings → Voice's model, voice
// and speed. The words are cut into sentences and asked of `voice_speak` a piece at a time (never
// more than one request takes: Task V7's 2,000 characters), the next piece while the current one
// plays, through one `<audio>`; each sound's `blob:` address is let go once it has played, and
// nothing is kept. One reply is read at a time, and one sound plays in the whole app: reading
// pauses a Voice clip (store/voice.ts `stopAllPlayback`), and a clip that starts stops the
// reading. Stopping cancels the piece on its way (`voice_speak_cancel`). A failure is said under
// the reply in the engine's words; with no voice model the button opens Voice, which says why.
//
// With *Read replies aloud* on (Settings → Voice), the reply being written in the open chat is
// read as its sentences arrive (`followReplies`, which the chat starts): only whole ones, the
// rest once the reply ends, under the key `LIVE` until the reply is stored, then under the stored
// reply's id, whose own button stops it (Task FW1: a reply that ends with nothing stored stays
// under `LIVE`, whose row the chat keeps with its Stop reading, until what was queued is read). A
// new send, Stop, another chat, or leaving the chat stops the reading; an attempt the app throws
// away is not read on.
//
// Talk mode (0.4.1): while Talk is on (`talkFollow(true)`) the reply being written in the open
// chat is read whatever *Read replies aloud* says, and Talk hears when its sound starts
// (`onReadingStarted`) and when the reading of that reply is over (`onReadingEnded`): read to
// its end, nothing to read, failed, or stopped. Once per reply that starts while Talk is on.
import { create } from "zustand";
import * as ipc from "../lib/ipc";
import { envelopeAt, wavEnvelope, type Envelope } from "../lib/talk/envelope";
import { followReply, MAX_SPEAK_CHARS, readySentenceList, sentenceList, speechText, type Sentence } from "../lib/speech";
import type { ErrorInfo } from "../lib/types";
import { READ_ALOUD } from "../lib/words";
import { REPLY_DISCARDED, REPLY_STOP, toErrorInfo, useApp, type Generation } from "./app";
import { useStudio } from "./studio";
import { playbackEnded, playbackStarted, stopAllPlayback, useVoice } from "./voice";

/** The key of the reply being written in the open chat, until it is stored. */
export const LIVE = "live";
/** What is read: a stored reply, by its message id, or the reply being written (`LIVE`). */
export type ReadKey = number | typeof LIVE;
/** A reply's speaker button: Read aloud, Getting the voice ready…, Stop reading, or its failure. */
export type ReadState = "idle" | "loading" | "playing" | "error";

export interface ReadAloudState {
  /** The reply being read; `null` while none is. */
  reading: ReadKey | null;
  /** Whether its sound has started (until then the voice is getting ready). */
  playing: boolean;
  /** Why a reply could not be read, by its key (`String(key)`), until it is read again or the
   *  failure is dismissed. */
  failed: Record<string, ErrorInfo>;
  /** [0.7.0 C11] The piece currently being spoken, for live sentence highlighting in Chat. */
  current: { key: ReadKey; text: string } | null;
  /** Reads stored reply `messageId`, whose markdown is `text`; whatever was read stops. */
  play(messageId: number, text: string): void;
  /** Stops reading, also the reply being written (until the next one). */
  stop(): void;
  dismiss(key: ReadKey): void;
}

/** What reply `key`'s button shows. */
export function readState(s: Pick<ReadAloudState, "reading" | "playing" | "failed">, key: ReadKey): ReadState {
  if (s.reading === key) return s.playing ? "playing" : "loading";
  return s.failed[String(key)] ? "error" : "idle";
}

/** The first piece is one sentence, so the voice starts soon; the second may be this long, and
 *  each next one twice as long, up to what one request takes. */
const SECOND_PIECE = 400;

/** One reading: the sentences still to ask for, and what is on its way. */
interface Session {
  /** What it reads. */
  key: ReadKey;
  /** Task FW1: the reply being written ended with nothing stored for it: what was queued is read
   *  to its end under the reply being written's row (its Stop reading), and a failure, under no
   *  reply on screen, only leaves its code in the log. */
  unstored: boolean;
  queue: Sentence[];
  /** More sentences may come (the reply is still being written). */
  open: boolean;
  pieces: number;
  /** The request on its way, to cancel. */
  asking: string | null;
  over: boolean;
  /** Wakes the reading waiting for sentences. */
  wake: (() => void) | null;
  /** Ends the sound playing now, as if it had played out. */
  cutSound: (() => void) | null;
  /** What pauses this reading when another sound starts. */
  interrupt: () => void;
  /** Talk mode: begun as the reply being written's (`LIVE`), whatever key it moved to since. */
  live: boolean;
  /** Its sound has started. */
  sounding: boolean;
  /** Everything queued was read (it was not stopped). */
  done: boolean;
}

let session: Session | null = null;
let asked = 0;
let element: HTMLAudioElement | null = null;

/** Following the reply being written, while it is read (`followReplies`). */
interface Following {
  chatId: number;
  /** The newest message stored when the reply began: its stored reply comes after it. */
  after: number;
  /** Its text as last seen. */
  text: string;
  /** How many of its sentences were queued. */
  queued: number;
  /** Its sentences that can be read now, as it grows: parsed from its last open block on, not
   *  whole each time (Task WW3, R3-11). */
  ready: (text: string) => Sentence[];
}
let following: Following | null = null;
/** The reply being written that is read aloud, kept once a failure stopped following it, so the
 *  failure moves to its stored reply when it ends (Task WW1). */
let liveTurn: { chatId: number; after: number } | null = null;

// ---- Talk mode (0.4.1) ----------------------------------------------------------------------

/** How the reading of a reply Talk follows ended: read to its end, nothing in it to read (or not
 *  followed: the chat not on screen), failed (`error`, as said under the reply), or stopped (Stop
 *  reading, Stop, a new send, another chat, another sound, `stop()`). */
export interface ReadingEnd {
  chatId: number;
  how: "read" | "nothing" | "failed" | "stopped";
  error: ErrorInfo | null;
}

/** Whether Talk is on: the reply being written is read whatever *Read replies aloud* says. */
let talkOn = false;
/** The reply that started while Talk was on, until its reading is over. `unfollowed`: it was not
 *  read (not the open chat, or the chat not on screen), so it ends with nothing read when the
 *  reply ends. `last`: how the reading of it that ended last ended. */
let talkTurn: { chatId: number; unfollowed: boolean; last: Omit<ReadingEnd, "chatId"> | null } | null = null;
const startedListeners = new Set<(chatId: number) => void>();
const endedListeners = new Set<(e: ReadingEnd) => void>();

/** Talk mode: while on, the reply being written in the open chat (on screen) is read aloud as if
 *  *Read replies aloud* were on, and `onReadingStarted` / `onReadingEnded` say how its reading
 *  goes. Turning it off stops nothing (Talk stops the reading itself) and says nothing more. */
export function talkFollow(on: boolean): void {
  talkOn = on;
  if (!on) talkTurn = null;
}

/** Talk mode: `cb` hears the chat whose reply's sound has started (once per reading of it).
 *  Returns what stops hearing. */
export function onReadingStarted(cb: (chatId: number) => void): () => void {
  startedListeners.add(cb);
  return () => void startedListeners.delete(cb);
}

/** Talk mode: `cb` hears, once per reply that started while Talk was on, that its reading is
 *  over and how. Returns what stops hearing. */
export function onReadingEnded(cb: (e: ReadingEnd) => void): () => void {
  endedListeners.add(cb);
  return () => void endedListeners.delete(cb);
}

function tell<T>(listeners: Set<(e: T) => void>, e: T): void {
  for (const cb of [...listeners]) {
    try {
      cb(e);
    } catch (err) {
      console.warn("Read aloud: a listener failed", err);
    }
  }
}

/** The reading of the reply Talk follows stopped: said so unless a reading of it says more. */
function talkStopped(): void {
  if (talkTurn !== null && !talkTurn.unfollowed && (following !== null || session?.live)) {
    talkTurn.last = { how: "stopped", error: null };
  }
}

/** Says the reading of the reply Talk follows is over, once nothing of it is followed or read. */
function settleTalk(): void {
  const t = talkTurn;
  if (t === null || t.unfollowed || following !== null || session?.live) return;
  talkTurn = null;
  tell(endedListeners, { chatId: t.chatId, how: t.last?.how ?? "nothing", error: t.last?.error ?? null });
}

/** The one `<audio>` reading aloud plays through; `null` until something was played. */
export function readAloudAudio(): HTMLAudioElement | null {
  return element;
}

/** The piece playing, with its loudness envelope (`null`: its sound is not plain 16-bit PCM, so
 *  it is not known); `null` while none plays. */
let playingPiece: { envelope: Envelope | null } | null = null;

/** The piece's loudness, or null (the circle pulses) for anything it cannot read: its level
 *  never stops a sound that can play. */
function envelopeOf(sound: ArrayBuffer): Envelope | null {
  try {
    return wavEnvelope(sound);
  } catch {
    return null;
  }
}

/** How loud the reading is now (0.4.1 T5: Talk's circle grows with it): the RMS of the piece
 *  playing at the element's time, from its WAV bytes; 0 when nothing plays; `null` when the
 *  piece's sound is not plain 16-bit PCM. Nothing in how the sound plays is touched. */
export function readAloudLevel(): number | null {
  if (playingPiece === null || element === null || element.paused) return 0;
  if (playingPiece.envelope === null) return null;
  return envelopeAt(playingPiece.envelope, element.currentTime);
}

function speed(): number {
  return useVoice.getState().prefs?.readSpeed ?? 1;
}

function without(failed: Record<string, ErrorInfo>, key: ReadKey): Record<string, ErrorInfo> {
  if (!(String(key) in failed)) return failed;
  const rest = { ...failed };
  delete rest[String(key)];
  return rest;
}

function failure(message: string, code: string): ErrorInfo {
  return { code, message, nextStep: "", details: "" };
}

export const useReadAloud = create<ReadAloudState>()((set) => ({
  reading: null,
  playing: false,
  failed: {},
  current: null,
  play: (messageId, text) => {
    talkStopped();
    following = null;
    read(messageId, text);
    settleTalk();
  },
  stop: () => {
    talkStopped();
    following = null;
    if (session) end(session);
    settleTalk();
  },
  dismiss: (key) => set((s) => ({ failed: without(s.failed, key) })),
}));

// The speed chosen in Settings → Voice is the sound's at once, also while it plays.
useVoice.subscribe((now, before) => {
  if (element && now.prefs?.readSpeed !== before.prefs?.readSpeed) {
    element.defaultPlaybackRate = speed();
    element.playbackRate = speed();
  }
});

/** Opens Voice as it was left (Task WW1): where a failure whose fix is in Voice is fixed. */
export function openVoice(): void {
  window.dispatchEvent(new CustomEvent("app:open-voice"));
}

/** Opens Voice, which says that reading aloud needs a voice model (design 6.6). */
export function openVoiceForModel(): void {
  useVoice.getState().explainGetModels(READ_ALOUD.noModel);
  window.dispatchEvent(new CustomEvent("app:open-voice"));
}

function read(key: number, text: string): void {
  if (session) end(session);
  const parts = sentenceList(speechText(text));
  if (parts.length === 0) {
    useReadAloud.setState((s) => ({ failed: { ...s.failed, [String(key)]: failure(READ_ALOUD.nothing, "read_aloud_nothing") } }));
    return;
  }
  // Known to have no voice model at all: nothing to ask the engine.
  const models = useVoice.getState().models;
  if (models !== null && models.installed.length === 0) {
    useReadAloud.setState((s) => ({ failed: without(s.failed, key) }));
    openVoiceForModel();
    return;
  }
  begin(key, parts, false);
}

function begin(key: ReadKey, queue: Sentence[], open: boolean): void {
  if (session) end(session);
  const s: Session = {
    key,
    unstored: false,
    queue: [...queue],
    open,
    pieces: 0,
    asking: null,
    over: false,
    wake: null,
    cutSound: null,
    interrupt: () => {
      if (s.key === LIVE) following = null;
      end(s);
    },
    live: key === LIVE,
    sounding: false,
    done: false,
  };
  session = s;
  // One sound at a time: a Voice clip playing pauses, and one that starts stops this.
  stopAllPlayback();
  playbackStarted(s.interrupt);
  useReadAloud.setState((st) => ({ reading: key, playing: false, failed: without(st.failed, key) }));
  void run(s);
}

/** Reads the voice engine's status, which says whether it runs on the processor and why (the
 *  note under the reply, design 6.2). Outside the app there is no engine. */
function readEngine(): void {
  if (!ipc.isTauri()) return;
  useVoice
    .getState()
    .refreshEngine()
    .catch((e: unknown) => console.warn("Read aloud: the voice engine's status could not be read", e));
}

/** Asks for each piece and plays it, the next asked while this one plays. */
async function run(s: Session): Promise<void> {
  try {
    // An engine already running says so while the first piece is made; one started for it says
    // so once that piece is back.
    readEngine();
    let next = ask(s);
    for (;;) {
      const item = await next;
      if (s.over) return;
      if (item === null) {
        s.done = true;
        break;
      }
      if (s.pieces === 1) readEngine();
      next = ask(s);
      // Its failure is taken once this piece has played (below), not as unhandled meanwhile.
      next.catch(() => undefined);
      await play(s, item.sound, item.text);
      if (s.over) return;
    }
    end(s);
  } catch (e) {
    if (!s.over) failed(s, e);
  }
}

/** The next piece's sound and text; `null` once nothing is left to read. Waits while the reply
 *  being written has no new sentence yet. */
async function ask(s: Session): Promise<{ sound: ArrayBuffer; text: string } | null> {
  while (s.queue.length === 0 && s.open && !s.over) {
    await new Promise<void>((resolve) => (s.wake = resolve));
    s.wake = null;
  }
  if (s.over || s.queue.length === 0) return null;
  const budget = s.pieces === 0 ? 0 : Math.min(MAX_SPEAK_CHARS, SECOND_PIECE * 2 ** (s.pieces - 1));
  // The sentences of one line with a space between them and the lines with a line break, so the
  // engine, which cuts at each line break, cuts only where the reply does (Task WW1).
  let piece = s.queue.shift()!.text;
  while (s.queue.length > 0 && piece.length + 1 + s.queue[0]!.text.length <= budget) {
    const next = s.queue.shift()!;
    piece += (next.startsLine ? "\n" : " ") + next.text;
  }
  s.pieces++;
  const id = `read-aloud-${++asked}`;
  s.asking = id;
  try {
    // The model and the voice are Settings → Voice's: the backend's defaults.
    const sound = await useVoice.getState().speak(id, piece, null, null);
    return { sound, text: piece };
  } finally {
    if (s.asking === id) s.asking = null;
  }
}

/** Plays one piece's sound to its end at the read-aloud speed; its address is let go after. */
function play(s: Session, sound: ArrayBuffer, text: string): Promise<void> {
  const el = (element ??= document.createElement("audio"));
  const url = URL.createObjectURL(new Blob([sound], { type: "audio/wav" }));
  const piece = { envelope: envelopeOf(sound) };
  return new Promise<void>((resolve, reject) => {
    const settle = (error: ErrorInfo | null) => {
      if (playingPiece === piece) playingPiece = null;
      el.removeEventListener("ended", onEnded);
      el.removeEventListener("error", onError);
      s.cutSound = null;
      URL.revokeObjectURL(url);
      if (error) reject(error);
      else resolve();
    };
    const onEnded = () => settle(null);
    const onError = () => settle(failure(READ_ALOUD.cantPlay, "read_aloud_cant_play"));
    s.cutSound = () => settle(null);
    el.addEventListener("ended", onEnded);
    el.addEventListener("error", onError);
    playingPiece = piece;
    el.src = url;
    el.defaultPlaybackRate = speed();
    el.playbackRate = speed();
    el.play().then(
      () => {
        if (s.over) return;
        useReadAloud.setState({ playing: true, current: { key: s.key, text } });
        if (!s.sounding) {
          s.sounding = true;
          if (s.live && talkTurn !== null && !talkTurn.unfollowed) tell(startedListeners, talkTurn.chatId);
        }
      },
      (e: unknown) => {
        // Paused before it began (stopped meanwhile): no failure.
        if (s.over || (e instanceof DOMException && e.name === "AbortError")) return;
        console.warn("Read aloud: a sound could not be played", e);
        onError();
      },
    );
  });
}

/** The reading ends: played out, stopped, or failed (`error`, said under the reply). */
function end(s: Session, error?: ErrorInfo): void {
  if (s.over) return;
  s.over = true;
  if (s.asking !== null) {
    useVoice
      .getState()
      .cancelSpeak(s.asking)
      .catch((e: unknown) => console.warn("Read aloud: a request could not be cancelled", e));
  }
  if (element && !element.paused) element.pause();
  s.cutSound?.();
  s.wake?.();
  playbackEnded(s.interrupt);
  const current = session === s;
  if (current) session = null;
  // A failure is said under its reply; with none on screen, only its code is kept, in the log.
  if (error && s.unstored) console.warn("Read aloud: a reading under no reply failed", error.code);
  const key = s.key;
  // Talk hears how the reading ended before the state says nothing is read: what it decides then
  // (paused on a failure) must not be taken over by "nothing is read any more".
  if (s.live && talkTurn !== null) {
    talkTurn.last = error ? { how: "failed", error } : { how: s.done ? "read" : "stopped", error: null };
  }
  settleTalk();
  useReadAloud.setState((st) => ({
    ...(current ? { reading: null, playing: false, current: null } : {}),
    ...(error && !s.unstored ? { failed: { ...st.failed, [String(key)]: error } } : {}),
  }));
}

function failed(s: Session, e: unknown): void {
  const error = toErrorInfo(e);
  // Stopped meanwhile: the request answers that it was cancelled.
  if (error.code === "voice_cancelled") return end(s);
  if (s.key === LIVE) following = null;
  if (error.code === "voice_no_model") {
    // Pressed by the person: Voice opens and says why. While a reply is written, it is said
    // under the reply instead, with Open Voice: the chat does not change under the person.
    if (s.key === LIVE) return end(s, failure(READ_ALOUD.noModel, error.code));
    end(s);
    return openVoiceForModel();
  }
  end(s, error);
}

// ---- The reply being written ----------------------------------------------------------------

/** Queues the sentences of the reply being written not queued yet; the reading starts with the
 *  first. */
function queueLive(ready: Sentence[]): void {
  const f = following;
  if (f === null) return;
  const fresh = ready.slice(f.queued);
  f.queued = Math.max(f.queued, ready.length);
  if (fresh.length === 0) return;
  if (session?.key === LIVE) {
    session.queue.push(...fresh);
    session.wake?.();
  } else begin(LIVE, fresh, true);
}

/** The reply being written changed: what it has of whole sentences is queued; once a step is
 *  stored (its text goes back to empty), the rest of that step's text is queued whole. */
function followText(text: string): void {
  const f = following;
  if (f === null || text === f.text) return;
  if (text.startsWith(f.text)) {
    const added = text.slice(f.text.length);
    f.text = text;
    if (/\S|\n/.test(added)) queueLive(f.ready(text));
    return;
  }
  queueLive(readySentenceList(f.text, true));
  f.text = text;
  f.queued = 0;
  f.ready = followReply();
  if (text) queueLive(f.ready(text));
}

/** The reply was written to its end: its last sentences are read, and the reading goes on under
 *  the stored reply's id (its button stops it); a failure moves there too. With no stored reply
 *  for it (never an older one: 0.3.0 VP2), what was queued is read to its end, then the reading
 *  ends; Task FW1: meanwhile it stays the reply being written's, whose row (`LiveReadAloud`) the
 *  chat keeps with its Stop reading. */
function turnEnded(): void {
  if (following === null) return;
  queueLive(readySentenceList(following.text, true));
  const after = following.after;
  following = null;
  const last = storedAfter(after);
  const s = session?.key === LIVE ? session : null;
  if (s) {
    s.open = false;
    s.wake?.();
    if (last) {
      s.key = last.id;
      useReadAloud.setState((st) => ({
        reading: st.reading === LIVE ? last.id : st.reading,
        current: st.current && st.current.key === LIVE ? { ...st.current, key: last.id } : st.current,
      }));
    } else s.unstored = true;
  }
  moveLiveFailure(after);
  settleTalk();
}

/** The open chat's reply stored after message `after`, when there is one (never an older one). */
function storedAfter(after: number) {
  return [...(useApp.getState().detail?.messages ?? [])].reverse().find((m) => m.role === "assistant" && m.text && m.id > after);
}

/** The reply being written ended: a failure said under it moves to its stored reply (Task WW1),
 *  also when the failure stopped following it while it was written. With no stored reply, it
 *  stays under the reply being written, whose row the chat no longer draws. */
function moveLiveFailure(after: number): void {
  liveTurn = null;
  const failedLive = useReadAloud.getState().failed[LIVE];
  const last = storedAfter(after);
  if (failedLive && last) {
    useReadAloud.setState((st) => ({ failed: { ...without(st.failed, LIVE), [String(last.id)]: failedLive } }));
  }
}

/** Stops the reading of the reply being written. */
function stopLive(): void {
  talkStopped();
  following = null;
  if (session?.key === LIVE) end(session);
  settleTalk();
}

/** Stops every reading. */
function stopAll(): void {
  talkStopped();
  following = null;
  if (session) end(session);
  settleTalk();
}

/** A new reply starts: whatever is read stops; with *Read replies aloud* on, this one is read if
 *  it is the open chat's and the chat is shown. */
function turnStarted(g: Generation): void {
  stopAll();
  liveTurn = null;
  useReadAloud.setState((st) => ({ failed: without(st.failed, LIVE) }));
  const open = useApp.getState().detail?.chat.id === g.chatId;
  const shown = open && useStudio.getState().view === "chat";
  // Talk mode: its reply is read whatever the setting says, and Talk hears how its reading ends.
  if (talkOn) talkTurn = { chatId: g.chatId, unfollowed: !shown, last: null };
  if ((useVoice.getState().prefs?.readAloud || talkOn) && shown) {
    follow(g);
  }
}

/** Reads reply `g` being written from its start. */
function follow(g: Generation): void {
  following = { chatId: g.chatId, after: newestStored(), text: "", queued: 0, ready: followReply() };
  liveTurn = { chatId: g.chatId, after: following.after };
  followText(g.text);
}

/** The id of the newest message the open chat has stored (0 with none). */
function newestStored(): number {
  return Math.max(0, ...(useApp.getState().detail?.messages ?? []).map((m) => m.id));
}

/** *Try again* under the reply being written: reads it again from its start. */
export function retryLive(): void {
  useReadAloud.getState().dismiss(LIVE);
  const { generation, detail } = useApp.getState();
  if (generation === null || detail?.chat.id !== generation.chatId) return;
  follow(generation);
}

/** Follows the chat for reading aloud, from when the chat is drawn (ChatView): the reply being
 *  written, read with *Read replies aloud* on; and what stops reading (a new reply, Stop, another
 *  chat, leaving the chat, the setting turned off). Returns what stops following. */
export function followReplies(): () => void {
  // The setting is read from the start: the first reply may be read before Voice was opened.
  const voice = useVoice.getState();
  if (ipc.isTauri() && voice.prefs === null) {
    voice.refreshPrefs().catch((e: unknown) => console.warn("Read aloud: Settings → Voice could not be read", e));
  }
  const stops = [
    useApp.subscribe((now, before) => {
      if (now.activeChatId !== before.activeChatId) {
        stopAll();
        liveTurn = null;
        useReadAloud.setState((st) => ({ failed: without(st.failed, LIVE) }));
        return;
      }
      const g = now.generation;
      const was = before.generation;
      if (g !== null && was === null) return turnStarted(g);
      if (following === null) {
        // A failure stopped following the reply: it still moves to the stored reply at the end.
        if (g === null && liveTurn !== null && was?.chatId === liveTurn.chatId) moveLiveFailure(liveTurn.after);
        // Talk mode: a reply that was not read ends with nothing read.
        if (g === null && talkTurn?.unfollowed && was?.chatId === talkTurn.chatId) {
          const t = talkTurn;
          talkTurn = null;
          tell(endedListeners, { chatId: t.chatId, how: "nothing", error: null });
        }
        return;
      }
      if (g !== null && g.chatId === following.chatId) followText(g.text);
      else if (g === null && was?.chatId === following.chatId) turnEnded();
    }),
    useStudio.subscribe((now, before) => {
      if (now.view !== before.view && now.view !== "chat") stopAll();
    }),
    useVoice.subscribe((now, before) => {
      // Talk mode reads the reply whatever the setting says.
      if (before.prefs?.readAloud === true && now.prefs?.readAloud !== true && !talkOn) stopLive();
    }),
  ];
  const onStop = (e: Event) => {
    const chatId = (e as CustomEvent<number | null>).detail;
    if (following !== null && (chatId === null || chatId === following.chatId)) stopLive();
  };
  const onDiscarded = (e: Event) => {
    const f = following;
    if (f === null || (e as CustomEvent<number>).detail !== f.chatId) return;
    // What was read of it stops; the attempt that replaces it is read from its start.
    if (session?.key === LIVE) end(session);
    if (talkTurn !== null) talkTurn.last = null;
    f.text = "";
    f.queued = 0;
  };
  window.addEventListener(REPLY_STOP, onStop);
  window.addEventListener(REPLY_DISCARDED, onDiscarded);
  return () => {
    for (const stop of stops) stop();
    window.removeEventListener(REPLY_STOP, onStop);
    window.removeEventListener(REPLY_DISCARDED, onDiscarded);
    stopAll();
  };
}
