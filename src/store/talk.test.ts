// Talk mode (0.4.1, design section 2): listening -> hearing -> turning -> thinking -> speaking ->
// listening, with interrupts, approvals, needs, pauses and ends; nothing sent or played once
// Talk ended, and no loop on a failure.
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import type { Listener, ListenerOptions } from "../lib/talk/listener";
import type { VadEvent } from "../lib/talk/vad";
import type { ApprovalRequest, ChatDetail, ErrorInfo, MessageDto } from "../lib/types";
import type { DictateStatus } from "../lib/dictate/types";

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  getChat: vi.fn(),
  listChats: vi.fn(async () => []),
  sendMessage: vi.fn(),
  stopGeneration: vi.fn(async () => undefined),
  keepChatModelAwake: vi.fn(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("../components/voice/api");

// Read aloud, seen through what Talk uses of it.
const ra = vi.hoisted(() => ({
  started: new Set<(chatId: number) => void>(),
  ended: new Set<(e: { chatId: number; how: string; error: unknown }) => void>(),
  talkFollow: vi.fn(),
  stop: vi.fn(),
}));
vi.mock("./readAloud", async () => {
  const { create } = await import("zustand");
  const useReadAloud = create(() => ({ reading: null as unknown, playing: false, failed: {}, play: vi.fn(), stop: ra.stop, dismiss: vi.fn() }));
  return {
    talkFollow: ra.talkFollow,
    onReadingStarted: (cb: (chatId: number) => void) => {
      ra.started.add(cb);
      return () => void ra.started.delete(cb);
    },
    onReadingEnded: (cb: (e: { chatId: number; how: string; error: unknown }) => void) => {
      ra.ended.add(cb);
      return () => void ra.ended.delete(cb);
    },
    useReadAloud,
  };
});

const { RecorderError } = await import("../lib/dictate/recorder");
const { setListenerFactory } = await import("../lib/talk/listener");
const { APACHE, KOKORO, models, PREFS } = await import("../components/voice/testing/fixtures");
const voiceApi = await import("../components/voice/api");
const { DICTATE, TALK } = await import("../lib/words");
const { useApp } = await import("./app");
const { noticeText, setDictateApi, useDictate } = await import("./dictate");
const { useStudio } = await import("./studio");
const { useVoice } = await import("./voice");
const { useReadAloud } = await import("./readAloud");
const { cleanWords, fixFor, HALLUCINATIONS, IDLE_MS, NOTICE_MS, QUIET_WAIT_MS, STRICT_TAIL_MS, TURNING_TIMEOUT_MS, useTalk } = await import("./talk");
const { draftOf, editDraft, useDrafts } = await import("./drafts");

const OFFER = {
  catalogId: "qwen3-asr-0.6b-q8",
  name: "Qwen3-ASR 0.6B",
  why: "Turns your speech into text",
  languagesNote: "30 languages",
  sizeBytes: 1_019_142_080,
  repo: "ggml-org/Qwen3-ASR-0.6B-GGUF",
  licence: APACHE,
};
const READY: DictateStatus = { offer: OFFER, installed: { catalogId: OFFER.catalogId, name: OFFER.name }, downloadGroup: null };
const MISSING: DictateStatus = { offer: OFFER, installed: null, downloadGroup: null };
/** The backend's answer for a sound with no words in it (src-tauri/src/dictate/errors.rs). */
const NOTHING_HEARD: ErrorInfo = { code: "dictate_nothing_heard", message: "I couldn't hear any words.", nextStep: "Try again, a little closer to the microphone.", details: "" };

const chat = (id: number, modelRef: string | null = "local:/m.gguf", messages: MessageDto[] = []): ChatDetail => ({
  chat: { id, title: `Chat ${id}`, modelRef, systemPrompt: null, leafMessageId: null, createdAt: 0, updatedAt: 0, thinking: true, workingFolder: null },
  messages,
});

function failedReply(id: number, error: ErrorInfo): MessageDto {
  return {
    id,
    parentId: id - 1,
    role: "assistant",
    text: "",
    reasoning: null,
    status: "error",
    modelRef: null,
    promptTokens: null,
    completionTokens: null,
    tokensPerSecond: null,
    error,
    createdAt: 0,
    siblingIds: [id],
    imageIds: [],
    documents: [],
    toolCalls: [],
    toolResult: null,
  };
}

const gen = (chatId: number, since = 3) => ({
  chatId,
  text: "",
  reasoning: "",
  tools: [],
  notes: [],
  step: 0,
  tokensPerSecond: null,
  promptTokens: null,
  completionTokens: null,
  contextUsed: null,
  nCtx: null,
  since,
});

function approval(id: string, chatId: number): ApprovalRequest {
  return { id, chatId, callId: "c1", server: "files", tool: "write", summary: "Write a file", preview: "", card: "onceOnly", reason: "normal" };
}

// ---- the fake listener ----------------------------------------------------------------------

interface Fake extends Listener {
  emit(e: VadEvent): void;
  opts: ListenerOptions;
  strict: boolean[];
  paused: boolean[];
  closed: boolean;
}
let fakes: Fake[] = [];
/** Opens at once unless a test holds it (`held`). */
let hold = false;
let held: { resolve(): void; reject(e: unknown): void; fake: Fake }[] = [];

/** As the real listener: while hearing is paused only levels pass; pausing it during an
 *  utterance delivers one `cancel` at once, inside the call (listener.ts, ed35cbd). */
function makeFake(onEvent: (e: VadEvent) => void, opts: ListenerOptions = {}): Fake {
  let speaking = false;
  let paused = false;
  const deliver = (e: VadEvent) => {
    if (e.type === "start") speaking = true;
    else if (e.type !== "level") speaking = false;
    onEvent(e);
  };
  const f: Fake = {
    opts,
    strict: [],
    paused: [],
    closed: false,
    emit: (e) => {
      if (f.closed || (paused && e.type !== "level")) return;
      deliver(e);
    },
    setStrict: (on) => void f.strict.push(on),
    pauseHearing: (on) => {
      f.paused.push(on);
      if (on && !paused && speaking && !f.closed) deliver({ type: "cancel" });
      paused = on;
    },
    close: () => {
      f.closed = true;
    },
  };
  return f;
}

const fake = () => fakes[fakes.length - 1]!;
const lastStrict = () => fake().strict[fake().strict.length - 1];
const hearingPaused = () => fake().paused[fake().paused.length - 1] === true;

// ---- the fake speech engine -----------------------------------------------------------------

interface Asked {
  id: string;
  kind: string;
  bytes: number;
  answer(text: string): void;
  refuse(e: unknown): void;
}
let asked: Asked[] = [];
const dictate = {
  status: vi.fn(async (): Promise<DictateStatus> => READY),
  transcribe: vi.fn(
    (audio: Uint8Array, kind: string, id: string) =>
      new Promise<{ text: string }>((resolve, reject) => {
        asked.push({ id, kind, bytes: audio.byteLength, answer: (text) => resolve({ text }), refuse: reject });
      }),
  ),
  cancel: vi.fn(async () => undefined),
  download: vi.fn(async () => "g1"),
};

// ---- the chat -------------------------------------------------------------------------------

const send = vi.fn(async (...args: [string]) => {
  void args;
  useApp.setState({ generation: gen(1) });
  return true;
});
const stop = vi.fn(async (...args: [(number | null)?]): Promise<void> => void args);

async function flush() {
  for (let i = 0; i < 30; i++) await Promise.resolve();
}

const phase = () => useTalk.getState().phase;
const audio = (seconds: number) => new Int16Array(Math.round(16_000 * seconds)).fill(800);

/** As the real read aloud: the sound plays, then Talk hears it started. */
function readingStarted(chatId = 1) {
  useReadAloud.setState({ reading: "live", playing: true });
  for (const cb of [...ra.started]) cb(chatId);
}
/** As the real read aloud: Talk hears how it ended, then nothing is read any more. */
function readingEnded(how: string, error: unknown = null, chatId = 1) {
  for (const cb of [...ra.ended]) cb({ chatId, how, error });
  useReadAloud.setState({ reading: null, playing: false });
}

/** Talk on and listening. */
async function talk() {
  await useTalk.getState().start();
  await flush();
  expect(phase()).toBe("listening");
}

/** Someone says something `seconds` long, and the engine hears `words`. */
async function utter(words: string, seconds = 2) {
  fake().emit({ type: "start" });
  fake().emit({ type: "end", audio: audio(seconds) });
  await flush();
  asked[asked.length - 1]!.answer(words);
  await flush();
}

/** Talk listening, then thinking: words sent, the reply started. */
async function untilThinking() {
  await talk();
  await utter("What is the weather like in Lisbon");
  expect(phase()).toBe("thinking");
}

/** Then speaking: the reply's sound started. */
async function untilSpeaking() {
  await untilThinking();
  readingStarted();
  expect(phase()).toBe("speaking");
}

beforeEach(() => {
  vi.useFakeTimers();
  useDrafts.setState({ byChat: {} });
  fakes = [];
  hold = false;
  held = [];
  asked = [];
  setListenerFactory(async (onEvent, opts) => {
    const f = makeFake(onEvent, opts);
    fakes.push(f);
    if (!hold) return f;
    return new Promise<Listener>((resolve, reject) => held.push({ resolve: () => resolve(f), reject, fake: f }));
  });
  dictate.status.mockReset().mockResolvedValue(READY);
  dictate.cancel.mockClear();
  dictate.transcribe.mockClear();
  setDictateApi(dictate as never);
  send.mockClear();
  stop.mockClear();
  ra.talkFollow.mockClear();
  ra.stop.mockReset().mockImplementation(() => {
    const following = ra.talkFollow.mock.calls.at(-1)?.[0] === true;
    if (following && useReadAloud.getState().reading !== null) for (const cb of [...ra.ended]) cb({ chatId: useTalk.getState().chatId ?? 1, how: "stopped", error: null });
    useReadAloud.setState({ reading: null, playing: false });
  });
  vi.mocked(voiceApi.voiceModels).mockResolvedValue(models([KOKORO]));
  vi.mocked(voiceApi.voicePrefs).mockResolvedValue(PREFS);
  useDictate.setState({ status: null, phase: "idle", where: null, seconds: 0, notice: null });
  useVoice.setState({ models: models([KOKORO]), prefs: null });
  useApp.setState({ activeChatId: 1, detail: chat(1), generation: null, runningTurn: null, approvals: [], error: null, send, stop });
  useStudio.setState({ view: "chat" });
  useReadAloud.setState({ reading: null, playing: false });
});

afterEach(() => {
  useTalk.getState().end();
  useTalk.getState().setChatBlock(null);
  setListenerFactory(null);
  setDictateApi(null);
  vi.useRealTimers();
});

describe("the whole loop", () => {
  it("listens, hears, turns the speech into text, sends it, speaks the reply, and listens again", async () => {
    await useTalk.getState().start();
    await flush();
    expect(ra.talkFollow).toHaveBeenLastCalledWith(true);
    expect(fakes).toHaveLength(1);
    expect(fake().opts.signal).toBeInstanceOf(AbortSignal);
    expect(useTalk.getState()).toMatchObject({ phase: "listening", line: TALK.listening, chatId: 1 });

    fake().emit({ type: "level", level: 0.42 });
    expect(useTalk.getState().level).toBe(0.42);
    fake().emit({ type: "start" });
    expect(useTalk.getState()).toMatchObject({ phase: "hearing", line: TALK.hearing });
    fake().emit({ type: "end", audio: audio(2) });
    expect(useTalk.getState()).toMatchObject({ phase: "turning", line: TALK.turning });
    // Nothing new is heard while it is turned into text.
    expect(hearingPaused()).toBe(true);
    await flush();
    expect(asked).toHaveLength(1);
    expect(asked[0]).toMatchObject({ kind: "pcm16k", bytes: 2 * 16_000 * 2 });

    asked[0]!.answer(" What is the weather like in Lisbon? ");
    await flush();
    expect(send).toHaveBeenCalledWith("What is the weather like in Lisbon?");
    expect(useTalk.getState()).toMatchObject({ phase: "thinking", line: TALK.thinking });
    // Still nothing heard while it thinks.
    expect(hearingPaused()).toBe(true);

    readingStarted();
    expect(useTalk.getState()).toMatchObject({ phase: "speaking", line: TALK.speaking });
    expect(lastStrict()).toBe(true);
    expect(hearingPaused()).toBe(false);

    useApp.setState({ generation: null });
    await flush();
    expect(phase()).toBe("speaking");
    readingEnded("read");
    expect(useTalk.getState()).toMatchObject({ phase: "listening", line: TALK.listening });
    // The higher bar stays 300 ms more, for the echo's tail.
    expect(lastStrict()).toBe(true);
    vi.advanceTimersByTime(STRICT_TAIL_MS - 1);
    expect(lastStrict()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(lastStrict()).toBe(false);

    // And round again.
    await utter("And tomorrow");
    expect(send).toHaveBeenLastCalledWith("And tomorrow");
  });

  it("a reply with nothing to read: listening again when it ends, hearing back on", async () => {
    await untilThinking();
    useApp.setState({ generation: null });
    await flush();
    readingEnded("nothing");
    expect(phase()).toBe("listening");
    expect(hearingPaused()).toBe(false);
  });

  it("a reply that nothing reads (the reading never began): listening again once it ends", async () => {
    await untilThinking();
    useApp.setState({ generation: null });
    await flush();
    vi.advanceTimersByTime(1);
    expect(phase()).toBe("listening");
  });

  it("the engine hears no words (the backend's dictate_nothing_heard, as it sends it): back to listening, nothing sent, no pause, the microphone kept", async () => {
    await talk();
    for (let i = 0; i < 2; i++) {
      fake().emit({ type: "start" });
      fake().emit({ type: "end", audio: audio(0.6) });
      await flush();
      asked[asked.length - 1]!.refuse(NOTHING_HEARD);
      await flush();
      expect(useTalk.getState()).toMatchObject({ phase: "listening", pausedBy: null, line: TALK.listening });
      expect(hearingPaused()).toBe(false);
      expect(fake().closed).toBe(false);
    }
    // The request already ended: nothing to cancel. The next utterance is heard and sent.
    expect(dictate.cancel).not.toHaveBeenCalled();
    expect(fakes).toHaveLength(1);
    expect(send).not.toHaveBeenCalled();
    await utter("Hello there");
    expect(send).toHaveBeenCalledWith("Hello there");
  });

  it("no words heard while a card came: waits for the card, nothing sent", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(0.6) });
    await flush();
    useApp.setState({ approvals: [approval("a1", 1)] });
    asked[0]!.refuse(NOTHING_HEARD);
    await flush();
    expect(phase()).toBe("waiting");
    useApp.setState({ approvals: [] });
    expect(phase()).toBe("listening");
    expect(send).not.toHaveBeenCalled();
  });

  it("empty words, or only the engine's marker for none: back to listening, nothing sent", async () => {
    await talk();
    for (const words of ["", "   ", "[BLANK_AUDIO]", "(silence)", " [ Silence ] ", "..."]) {
      await utter(words, 3);
      expect(phase()).toBe("listening");
      expect(hearingPaused()).toBe(false);
    }
    expect(send).not.toHaveBeenCalled();
    expect(cleanWords("[BLANK_AUDIO] Hello there")).toBe("Hello there");
  });
});

describe("what a short sound makes up", () => {
  it.each(HALLUCINATIONS)("drops %j heard in an utterance under 1.5 s", async (words) => {
    await talk();
    await utter(`${words[0]!.toUpperCase()}${words.slice(1)}.`, 1.2);
    expect(phase()).toBe("listening");
    expect(send).not.toHaveBeenCalled();
  });

  it("never drops a longer utterance", async () => {
    await talk();
    await utter("Thank you.", 1.6);
    expect(send).toHaveBeenCalledWith("Thank you.");
  });

  it("sends real words in a short utterance", async () => {
    await talk();
    await utter("Yes", 0.5);
    expect(send).toHaveBeenCalledWith("Yes");
  });
});

describe("what Talk says when it drops words (A8.1)", () => {
  it("shows I didn't catch that when words are dropped", async () => {
    await talk();
    await utter("Okay.", 0.9);
    expect(send).not.toHaveBeenCalled();
    expect(useTalk.getState()).toMatchObject({ phase: "listening", line: TALK.listening, notice: TALK.notCaught });
    vi.advanceTimersByTime(2_499);
    expect(useTalk.getState().notice).toBe(TALK.notCaught);
    vi.advanceTimersByTime(1);
    expect(useTalk.getState()).toMatchObject({ phase: "listening", line: TALK.listening, notice: null });
  });

  it("shows nothing new for a sound with no words", async () => {
    await talk();
    await utter("", 2);
    await utter("[BLANK_AUDIO]", 0.9);
    expect(useTalk.getState().notice).toBeNull();
    // The engine's "nothing heard" answer: back to listening, nothing shown, nothing sent.
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(0.6) });
    await flush();
    asked[asked.length - 1]!.refuse(NOTHING_HEARD);
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "listening", notice: null });
    expect(send).not.toHaveBeenCalled();
  });

  it("an echo drop (a short sound of one word over the reply) shows nothing new: the app heard itself", async () => {
    await untilSpeaking();
    useApp.setState({ generation: null });
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(0.5) });
    await flush();
    asked[1]!.answer("Right.");
    await flush();
    expect(phase()).toBe("listening");
    expect(send).toHaveBeenCalledTimes(1);
    expect(useTalk.getState().notice).toBeNull();
  });

  it("the notice gives way at once when someone speaks, and goes when Talk ends", async () => {
    await talk();
    await utter("Okay.", 0.9);
    expect(useTalk.getState().notice).toBe(TALK.notCaught);
    fake().emit({ type: "start" });
    expect(useTalk.getState()).toMatchObject({ phase: "hearing", line: TALK.hearing, notice: null });
    fake().emit({ type: "cancel" });
    await utter("Okay.", 0.9);
    expect(useTalk.getState().notice).toBe(TALK.notCaught);
    useTalk.getState().end();
    expect(useTalk.getState()).toMatchObject({ phase: "off", notice: null });
    vi.advanceTimersByTime(NOTICE_MS);
    expect(useTalk.getState().notice).toBeNull();
  });

  it("a card that comes while the words are turned into text: waiting with its line, no notice, then listening with none", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(0.9) });
    await flush();
    useApp.getState().addApproval(approval("a1", 1));
    expect(phase()).toBe("turning");
    asked[0]!.answer("Okay.");
    await flush();
    // The words are dropped as made up, but the card has taken Talk to waiting: its line stays.
    expect(useTalk.getState()).toMatchObject({ phase: "waiting", line: TALK.waiting, notice: null });
    vi.advanceTimersByTime(NOTICE_MS);
    expect(useTalk.getState().notice).toBeNull();
    useApp.getState().removeApproval("a1");
    expect(useTalk.getState()).toMatchObject({ phase: "listening", line: TALK.listening, notice: null });
    expect(send).not.toHaveBeenCalled();
  });
});

// [0.5.0 A8.2] *How long a pause ends my turn* (Settings → Voice) is read when Talk opens the
// microphone: the detector is made with the pause's end timings (`talkPauseVad`).
describe("the pause that ends a turn (A8.2)", () => {
  it("starts listening with the chosen pause", async () => {
    useVoice.setState({ prefs: { ...PREFS, talkPause: "long" } });
    await talk();
    expect(fakes).toHaveLength(1);
    expect(fake().opts.vad).toEqual({ endMs: 1400, endWindowMs: 1500 });
  });

  it("gives Short its own timings, and Normal none, so the detector's own stay", async () => {
    useVoice.setState({ prefs: { ...PREFS, talkPause: "short" } });
    await talk();
    expect(fake().opts.vad).toEqual({ endMs: 600, endWindowMs: 700 });
    useTalk.getState().end();
    useVoice.setState({ prefs: { ...PREFS, talkPause: "normal" } });
    await talk();
    expect(fakes).toHaveLength(2);
    expect(fake().opts.vad).toEqual({});
  });

  it("reads Settings → Voice when they have not been read, so the saved choice is used", async () => {
    // Voice's models were read, its settings were not (the read made when the chat was drawn
    // failed): Talk reads them itself before it listens.
    vi.mocked(voiceApi.voicePrefs).mockClear();
    vi.mocked(voiceApi.voicePrefs).mockResolvedValue({ ...PREFS, talkPause: "long" });
    expect(useVoice.getState().prefs).toBeNull();
    await talk();
    expect(voiceApi.voicePrefs).toHaveBeenCalledTimes(1);
    expect(useVoice.getState().prefs?.talkPause).toBe("long");
    expect(fake().opts.vad).toEqual({ endMs: 1400, endWindowMs: 1500 });
  });

  it("does not read Settings → Voice again when they have been read", async () => {
    useVoice.setState({ prefs: { ...PREFS, talkPause: "short" } });
    vi.mocked(voiceApi.voicePrefs).mockClear();
    await talk();
    expect(voiceApi.voicePrefs).not.toHaveBeenCalled();
    expect(fake().opts.vad).toEqual({ endMs: 600, endWindowMs: 700 });
  });

  it("uses the normal pause, and still listens, when Settings → Voice cannot be read", async () => {
    vi.mocked(voiceApi.voicePrefs).mockClear();
    vi.mocked(voiceApi.voicePrefs).mockRejectedValue(new Error("the settings could not be read"));
    const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    try {
      await talk();
      expect(voiceApi.voicePrefs).toHaveBeenCalledTimes(1);
      expect(useVoice.getState().prefs).toBeNull();
      expect(fake().opts.vad).toEqual({});
      expect(warned).toHaveBeenCalledTimes(1);
    } finally {
      warned.mockRestore();
    }
  });

  it("opens no microphone for a Talk that ended while Settings → Voice was being read", async () => {
    let answer!: (prefs: typeof PREFS) => void;
    vi.mocked(voiceApi.voicePrefs).mockReturnValue(new Promise<typeof PREFS>((resolve) => (answer = resolve)));
    const started = useTalk.getState().start();
    await flush();
    expect(phase()).toBe("checking");
    useTalk.getState().end();
    answer({ ...PREFS, talkPause: "long" });
    await started;
    await flush();
    expect(phase()).toBe("off");
    expect(fakes).toHaveLength(0);
  });

  it("uses the normal pause for saved settings that name none (an older build's)", async () => {
    const { talkPause, ...old } = PREFS;
    void talkPause;
    useVoice.setState({ prefs: old as typeof PREFS });
    await talk();
    expect(fake().opts.vad).toEqual({});
  });

  it("uses a choice made since the next time it starts listening, not before", async () => {
    useVoice.setState({ prefs: { ...PREFS, talkPause: "short" } });
    await talk();
    useVoice.setState({ prefs: { ...PREFS, talkPause: "long" } });
    // The listener Talk has is the one it made: nothing is made again by the change.
    expect(fakes).toHaveLength(1);
    expect(fake().opts.vad).toEqual({ endMs: 600, endWindowMs: 700 });
    // Paused for 60 s of silence, then started again from the circle.
    vi.advanceTimersByTime(IDLE_MS);
    expect(phase()).toBe("paused");
    useTalk.getState().tap();
    await flush();
    expect(phase()).toBe("listening");
    expect(fakes).toHaveLength(2);
    expect(fake().opts.vad).toEqual({ endMs: 1400, endWindowMs: 1500 });
  });
});

describe("interrupting the reply", () => {
  it("by voice: the reading and the reply stop, the bar is lowered, and what is said is heard and sent", async () => {
    await untilSpeaking();
    fake().emit({ type: "start" });
    expect(phase()).toBe("hearing");
    expect(ra.stop).toHaveBeenCalled();
    expect(stop).toHaveBeenCalledWith(1);
    expect(lastStrict()).toBe(false);
    // The stopped reading's end is not the turn's end.
    readingEnded("stopped");
    expect(phase()).toBe("hearing");
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    asked[1]!.answer("No, tell me about Porto instead");
    await flush();
    // The reply interrupted is still ending: the words wait for it.
    expect(send).toHaveBeenCalledTimes(1);
    useApp.setState({ generation: null });
    await flush();
    expect(send).toHaveBeenLastCalledWith("No, tell me about Porto instead");
  });

  it("the interrupted reply ending while the words wait for it is not the new turn's end", async () => {
    await untilSpeaking();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    asked[1]!.answer("What about Porto");
    await flush();
    expect(phase()).toBe("thinking");
    useApp.setState({ generation: null });
    await flush();
    vi.advanceTimersByTime(10);
    expect(send).toHaveBeenLastCalledWith("What about Porto");
    expect(phase()).toBe("thinking");
    readingStarted();
    expect(phase()).toBe("speaking");
  });

  it("a short sound that started over the reply, of under two words, is dropped (most likely its echo)", async () => {
    await untilSpeaking();
    useApp.setState({ generation: null });
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(0.5) });
    await flush();
    asked[1]!.answer("Right.");
    await flush();
    expect(phase()).toBe("listening");
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("a short barge-in of two words is sent", async () => {
    await untilSpeaking();
    useApp.setState({ generation: null });
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(0.5) });
    await flush();
    asked[1]!.answer("Stop now");
    await flush();
    expect(send).toHaveBeenLastCalledWith("Stop now");
  });

  it("an utterance that started in the echo's tail (strict still on) counts as a barge-in", async () => {
    await untilSpeaking();
    useApp.setState({ generation: null });
    readingEnded("read");
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(0.6) });
    await flush();
    asked[1]!.answer("Okay then.");
    await flush();
    // "okay then" is two words: sent; "Right." would not be.
    expect(send).toHaveBeenLastCalledWith("Okay then.");
  });

  it("by a tap: the reading and the reply stop, and it listens", async () => {
    await untilSpeaking();
    useTalk.getState().tap();
    expect(phase()).toBe("listening");
    expect(ra.stop).toHaveBeenCalled();
    expect(stop).toHaveBeenCalledWith(1);
    expect(lastStrict()).toBe(false);
    expect(hearingPaused()).toBe(false);
  });

  it("a tap while it thinks stops the reply too", async () => {
    await untilThinking();
    useTalk.getState().tap();
    expect(phase()).toBe("listening");
    expect(stop).toHaveBeenCalledWith(1);
    expect(hearingPaused()).toBe(false);
  });

  it("does not stop a reply that has already ended", async () => {
    await untilSpeaking();
    useApp.setState({ generation: null });
    useTalk.getState().tap();
    expect(stop).not.toHaveBeenCalled();
  });
});

describe("approvals", () => {
  it("an approval card for Talk's chat: waiting, nothing heard; answered: back to thinking", async () => {
    await untilThinking();
    useApp.getState().addApproval(approval("a1", 2));
    expect(phase()).toBe("thinking");
    useApp.getState().addApproval(approval("a2", 1));
    expect(useTalk.getState()).toMatchObject({ phase: "waiting", line: TALK.waiting });
    expect(hearingPaused()).toBe(true);
    useApp.getState().removeApproval("a2");
    expect(phase()).toBe("thinking");
    expect(hearingPaused()).toBe(true);
  });

  it("while speaking: waiting with nothing heard, then speaking again with hearing back", async () => {
    await untilSpeaking();
    useApp.getState().addApproval(approval("a1", 1));
    expect(phase()).toBe("waiting");
    expect(hearingPaused()).toBe(true);
    // Nothing heard interrupts it (the listener passes nothing on; a stray start does nothing).
    fake().emit({ type: "start" });
    expect(phase()).toBe("waiting");
    expect(ra.stop).not.toHaveBeenCalled();
    useApp.getState().removeApproval("a1");
    expect(phase()).toBe("speaking");
    expect(hearingPaused()).toBe(false);
  });

  it("a card while someone is heard (after a barge-in): the cancel that pausing hearing gives does not undo waiting; answered: listening", async () => {
    await untilSpeaking();
    fake().emit({ type: "start" });
    expect(phase()).toBe("hearing");
    useApp.getState().addApproval(approval("a1", 1));
    expect(useTalk.getState()).toMatchObject({ phase: "waiting", line: TALK.waiting });
    expect(hearingPaused()).toBe(true);
    // The utterance was dropped by the pause: nothing is turned into text.
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    expect(asked).toHaveLength(1);
    useApp.getState().removeApproval("a1");
    expect(phase()).toBe("listening");
    expect(hearingPaused()).toBe(false);
  });

  it("the reply starts speaking or ends while the card waits: it goes back to where that leads", async () => {
    await untilThinking();
    useApp.getState().addApproval(approval("a1", 1));
    readingStarted();
    expect(phase()).toBe("waiting");
    expect(lastStrict()).toBe(true);
    useApp.setState({ generation: null });
    expect(phase()).toBe("waiting");
    readingEnded("read");
    expect(phase()).toBe("waiting");
    useApp.getState().removeApproval("a1");
    expect(phase()).toBe("listening");
    expect(hearingPaused()).toBe(false);
  });
});

describe("ending", () => {
  it("while turning speech into text: the request is cancelled and nothing is sent", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    useTalk.getState().end();
    expect(dictate.cancel).toHaveBeenCalledWith(asked[0]!.id);
    expect(fake().closed).toBe(true);
    asked[0]!.answer("Send this anyway");
    await flush();
    expect(send).not.toHaveBeenCalled();
    expect(useTalk.getState()).toMatchObject({ phase: "off", chatId: null, line: "" });
  });

  it("while speaking: the reading stops, the microphone is let go, the reply goes on on screen", async () => {
    await untilSpeaking();
    useTalk.getState().end();
    expect(ra.stop).toHaveBeenCalled();
    expect(ra.talkFollow).toHaveBeenLastCalledWith(false);
    expect(fake().closed).toBe(true);
    expect(stop).not.toHaveBeenCalled();
    expect(phase()).toBe("off");
  });

  it("ends when another chat is opened", async () => {
    await talk();
    useApp.setState({ activeChatId: 2, detail: chat(2) });
    expect(phase()).toBe("off");
    expect(fake().closed).toBe(true);
  });

  it("ends when the chat is left for Studio or Voice", async () => {
    await talk();
    useStudio.setState({ view: "voice" });
    expect(phase()).toBe("off");
    expect(fake().closed).toBe(true);
  });

  it("ends when Models → Compare opens", async () => {
    await talk();
    window.dispatchEvent(new CustomEvent("app:open-models", { detail: "installed" }));
    expect(phase()).toBe("listening");
    window.dispatchEvent(new CustomEvent("app:open-models", { detail: "compare" }));
    expect(phase()).toBe("off");
  });

  it("ended while the microphone opens: it is let go as soon as it opens, and nothing is said", async () => {
    hold = true;
    void useTalk.getState().start();
    await flush();
    expect(held).toHaveLength(1);
    useTalk.getState().end();
    expect(held[0]!.fake.opts.signal!.aborted).toBe(true);
    held[0]!.resolve();
    await flush();
    expect(held[0]!.fake.closed).toBe(true);
    expect(useTalk.getState()).toMatchObject({ phase: "off", line: "" });
  });

  it("ended while the microphone opens, which then rejects with the abort: no failure said", async () => {
    hold = true;
    void useTalk.getState().start();
    await flush();
    useTalk.getState().end();
    held[0]!.reject(new DOMException("aborted", "AbortError"));
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "off", line: "" });
  });

  it("after ending, a reading's start or end and a late approval change nothing", async () => {
    await untilThinking();
    useTalk.getState().end();
    readingStarted();
    readingEnded("read");
    useApp.getState().addApproval(approval("a1", 1));
    expect(phase()).toBe("off");
  });
});

describe("pauses", () => {
  it("after 60 s of listening with nothing said: paused, the microphone let go", async () => {
    await talk();
    vi.advanceTimersByTime(IDLE_MS - 1);
    expect(phase()).toBe("listening");
    vi.advanceTimersByTime(1);
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.pausedIdle, pausedBy: "idle" });
    expect(fake().closed).toBe(true);
    // A tap starts again, checking the needs again.
    useTalk.getState().tap();
    await flush();
    expect(phase()).toBe("listening");
    expect(fakes).toHaveLength(2);
  });

  it("hearing someone, or a sound too short to be words, starts the 60 s afresh", async () => {
    await talk();
    vi.advanceTimersByTime(IDLE_MS - 10);
    fake().emit({ type: "start" });
    fake().emit({ type: "cancel" });
    expect(phase()).toBe("listening");
    vi.advanceTimersByTime(IDLE_MS - 10);
    expect(phase()).toBe("listening");
    vi.advanceTimersByTime(10);
    expect(phase()).toBe("paused");
  });

  it("T5 M4: a send refused with no reason (a reply still being written) pauses as busy, not as a failure; a new Talk clears it", async () => {
    send.mockImplementationOnce(async () => false);
    await talk();
    await utter("Hello there");
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: `${TALK.busy} ${TALK.wordsKept}`, pausedBy: "busy" });
    useTalk.getState().end();
    expect(useTalk.getState().pausedBy).toBeNull();
  });

  it("a send the app refuses: paused with its reason, and it does not try again", async () => {
    const refused: ErrorInfo = { code: "no_model", message: "No model is loaded.", nextStep: "Load one at the top.", details: "" };
    send.mockImplementationOnce(async () => {
      useApp.setState({ error: refused });
      return false;
    });
    await talk();
    await utter("Hello there");
    // [0.5.0 B5.1] With a Choose a model button offered on the panel, the "at the top" next step is omitted.
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: `${TALK.sendFailed("No model is loaded.")} ${TALK.wordsKept}`, pausedBy: "failure", pauseFix: "choose" });
    expect(fake().closed).toBe(true);
    await flush();
    vi.advanceTimersByTime(IDLE_MS * 2);
    expect(send).toHaveBeenCalledTimes(1);
    expect(phase()).toBe("paused");
  });

  it("B5.1: maps errors to load, choose or retry, and clears pauseFix on start and end", async () => {
    expect(fixFor({ code: "model_not_loaded", message: "Not loaded.", nextStep: "Pick it at the top.", details: "" })).toBe("load");
    expect(fixFor({ code: "no_model", message: "No model.", nextStep: "Choose one at the top.", details: "" })).toBe("choose");
    expect(fixFor({ code: "network", message: "Lost connection.", nextStep: "Try again.", details: "" })).toBe("retry");
    expect(fixFor(null)).toBeNull();

    const notLoaded: ErrorInfo = { code: "model_not_loaded", message: "The model is not loaded.", nextStep: "Pick it at the top of the chat.", details: "" };
    send.mockImplementationOnce(async () => {
      useApp.setState({ error: notLoaded });
      return false;
    });
    await talk();
    await utter("Hello there");
    expect(useTalk.getState()).toMatchObject({
      phase: "paused",
      pauseFix: "load",
      line: `${TALK.sendFailed("The model is not loaded.")} ${TALK.wordsKept}`,
    });
    expect(useTalk.getState().line).not.toMatch(/at the top/i);

    await useTalk.getState().start();
    await flush();
    expect(useTalk.getState().pauseFix).toBeNull();

    send.mockImplementationOnce(async () => {
      useApp.setState({ error: { code: "network", message: "Connection dropped.", nextStep: "Try again.", details: "" } });
      return false;
    });
    await utter("Try once more");
    expect(useTalk.getState().pauseFix).toBe("retry");
    useTalk.getState().end();
    expect(useTalk.getState().pauseFix).toBeNull();
  });

  it("final review M-4: a refused send puts what was said in the chat's draft, for the box to show when Talk ends", async () => {
    const refused: ErrorInfo = { code: "no_model", message: "No model is loaded.", nextStep: "", details: "" };
    send.mockImplementationOnce(async () => {
      useApp.setState({ error: refused });
      return false;
    });
    await talk();
    await utter("Plan a day in Lisbon with trams and custard tarts");
    // The pause line says where the words went (re-review N-2).
    expect(useTalk.getState().line).toBe(`${TALK.sendFailed("No model is loaded.")} ${TALK.wordsKept}`);
    expect(draftOf(1).text).toBe("Plan a day in Lisbon with trams and custard tarts");
    // Another chat's draft is not touched.
    expect(draftOf(2).text).toBe("");
  });

  it("re-review N-2: the app refuses as the send runs (the reply's end says it): the words are kept and the line says so", async () => {
    send.mockImplementationOnce(async () => {
      useApp.setState({ generation: gen(1) });
      useApp.setState({ generation: null, error: { code: "no_model", message: "No model is loaded.", nextStep: "", details: "" } });
      return false;
    });
    await talk();
    await utter("Hello there");
    expect(useTalk.getState()).toMatchObject({ phase: "paused", pausedBy: "failure", line: `${TALK.sendFailed("No model is loaded.")} ${TALK.wordsKept}` });
    expect(draftOf(1).text).toBe("Hello there");
  });

  it("re-review N-2: a send that failed but was stored all the same (it answers true): no words in the box, no line about them", async () => {
    send.mockImplementationOnce(async () => {
      useApp.setState({ generation: gen(1) });
      useApp.setState({ generation: null, error: { code: "x", message: "The engine stopped.", nextStep: "", details: "" } });
      return true;
    });
    await talk();
    await utter("Hello there");
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.sendFailed("The engine stopped.") });
    expect(draftOf(1).text).toBe("");
  });

  it("final review M-4: a draft already written is kept, the words added on a new line", async () => {
    editDraft(1, (d) => ({ ...d, text: "Half a thought" }));
    send.mockImplementationOnce(async () => false);
    await talk();
    await utter("Hello there");
    expect(useTalk.getState()).toMatchObject({ phase: "paused", pausedBy: "busy" });
    expect(draftOf(1).text).toBe("Half a thought\nHello there");
  });

  it("final review M-4: words that wait too long for the interrupted reply go to the draft too; sent words never do", async () => {
    await untilSpeaking();
    expect(draftOf(1).text).toBe("");
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    asked[1]!.answer("What about Porto");
    await flush();
    vi.advanceTimersByTime(QUIET_WAIT_MS);
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: `${TALK.busy} ${TALK.wordsKept}`, pausedBy: "busy" });
    expect(draftOf(1).text).toBe("What about Porto");
  });

  it.each(["end", "pause"] as const)("final review M-6: words waiting for the interrupted reply let go of what they wait with on %s", async (how) => {
    await untilSpeaking();
    const subscribe = useApp.subscribe;
    const offs: Mock[] = [];
    const spy = vi.spyOn(useApp, "subscribe").mockImplementation((listener) => {
      const off = vi.fn(subscribe(listener));
      offs.push(off);
      return off;
    });
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    asked[1]!.answer("What about Porto");
    await flush();
    spy.mockRestore();
    expect(phase()).toBe("thinking");
    // The wait's own subscription: Talk's watchers subscribed at start, before the spy.
    expect(offs).toHaveLength(1);
    expect(offs[0]).not.toHaveBeenCalled();
    if (how === "end") useTalk.getState().end();
    else fake().opts.onLost!(new RecorderError("none"));
    expect(phase()).toBe(how === "end" ? "off" : "paused");
    expect(offs[0]).toHaveBeenCalledTimes(1);
    expect(vi.getTimerCount()).toBe(0);
    useApp.setState({ generation: null });
    await flush();
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("a reply that fails: paused with the reason the app stored", async () => {
    const failure: ErrorInfo = { code: "engine", message: "The model stopped.", nextStep: "", details: "" };
    await untilSpeaking();
    useApp.setState({ generation: null, detail: chat(1, "local:/m.gguf", [failedReply(5, failure)]) });
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.replyFailed("The model stopped."), pausedBy: "failure" });
    expect(ra.stop).toHaveBeenCalled();
    expect(ra.talkFollow).toHaveBeenLastCalledWith(false);
    expect(fake().closed).toBe(true);
  });

  it("a failure the send's call ends with: paused with its words", async () => {
    await untilThinking();
    useApp.setState({ generation: null, error: { code: "x", message: "The engine stopped.", nextStep: "Try again.", details: "" } });
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.replyFailed("The engine stopped. Try again."), pausedBy: "failure" });
  });

  it("the speech engine fails: paused with its words", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    asked[0]!.refuse({ code: "dictate_failed", message: "The speech engine stopped.", nextStep: "Try again." });
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.heardFailed("The speech engine stopped. Try again."), pausedBy: "failure" });
    expect(send).not.toHaveBeenCalled();
  });

  it("the voice fails: paused with its words", async () => {
    await untilSpeaking();
    readingEnded("failed", { code: "voice_engine_failed", message: "The voice engine stopped.", nextStep: "Try again.", details: "" });
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.voiceFailed("The voice engine stopped. Try again."), pausedBy: "failure" });
    expect(fake().closed).toBe(true);
  });

  it("the microphone can't be used: paused in the mic button's words", async () => {
    setListenerFactory(async () => {
      throw new RecorderError("denied");
    });
    await useTalk.getState().start();
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.micFailed(noticeText(new RecorderError("denied"))!), pausedBy: "failure" });
  });

  it("the microphone goes away mid-conversation: paused, saying so", async () => {
    await talk();
    fake().opts.onLost!(new RecorderError("none"));
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.micFailed(DICTATE.noMicrophone), pausedBy: "failure" });
  });

  it("a transcription answered after a pause acts on nothing", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    fake().opts.onLost!(new RecorderError("none"));
    asked[0]!.answer("Too late");
    await flush();
    expect(send).not.toHaveBeenCalled();
    expect(phase()).toBe("paused");
  });
});

describe("what Talk needs", () => {
  it("lists what is missing, with sizes, and starts by itself once all of it is there", async () => {
    dictate.status.mockResolvedValue(MISSING);
    useVoice.setState({ models: models([]) });
    vi.mocked(voiceApi.voiceModels).mockResolvedValue(models([]));
    useApp.setState({ detail: chat(1, null) });
    await useTalk.getState().start();
    await flush();
    const s = useTalk.getState();
    expect(s.phase).toBe("needs");
    expect(s.needs.map((n) => [n.need, n.sizeBytes, n.catalogId])).toEqual([
      ["speech", OFFER.sizeBytes, OFFER.catalogId],
      ["voice", 270_000_000, "kokoro-82m"],
      ["chat", null, null],
    ]);
    expect(s.needs[0]!.line).toBe(TALK.needSpeech("1.0 GB"));
    expect(s.needs[2]!.line).toBe(TALK.needChat);
    expect(fakes).toHaveLength(0);

    useDictate.setState({ status: READY });
    expect(useTalk.getState().needs.map((n) => n.need)).toEqual(["voice", "chat"]);
    useVoice.setState({ models: models([KOKORO]) });
    expect(useTalk.getState().needs.map((n) => n.need)).toEqual(["chat"]);
    useApp.setState({ detail: chat(1) });
    await flush();
    expect(phase()).toBe("listening");
    expect(fakes).toHaveLength(1);
  });

  it("the chat box's own reason it can't send is a need until it clears", async () => {
    useTalk.getState().setChatBlock("The model is still loading…");
    await useTalk.getState().start();
    await flush();
    expect(useTalk.getState().needs).toEqual([{ need: "chat", sizeBytes: null, catalogId: null, line: "The model is still loading…" }]);
    useTalk.getState().setChatBlock(null);
    await flush();
    expect(phase()).toBe("listening");
  });

  it("gets the speech model in place and starts the suggested voice model's download", async () => {
    dictate.status.mockResolvedValue(MISSING);
    useVoice.setState({ models: models([]) });
    vi.mocked(voiceApi.voiceModels).mockResolvedValue(models([]));
    vi.mocked(voiceApi.voiceDownloadSuggested).mockResolvedValue("vg1");
    await useTalk.getState().start();
    await flush();
    const getModel = vi.spyOn(useDictate.getState(), "getModel").mockResolvedValue(undefined);
    useDictate.setState({ getModel });
    await useTalk.getState().getNeed("speech");
    expect(getModel).toHaveBeenCalledWith("chat");
    await useTalk.getState().getNeed("voice");
    expect(voiceApi.voiceDownloadSuggested).toHaveBeenCalledWith("kokoro-82m");
  });
});

describe("the mic button and Talk exclude each other", () => {
  it("Talk does not start while the mic button records", async () => {
    useDictate.setState({ phase: "recording" });
    await useTalk.getState().start();
    expect(phase()).toBe("off");
    expect(fakes).toHaveLength(0);
  });

  it("the mic button does not start while Talk is on", async () => {
    await talk();
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().phase).toBe("idle");
  });
});

describe("a first send with no chat open", () => {
  it("goes on in the chat the send made", async () => {
    useApp.setState({ activeChatId: null, detail: null, runtime: { state: "ready" } as never });
    send.mockImplementationOnce(async () => {
      useApp.setState({ activeChatId: 7, detail: chat(7), generation: gen(7) });
      return true;
    });
    await talk();
    expect(useTalk.getState().chatId).toBeNull();
    await utter("Start a new chat about Lisbon");
    expect(useTalk.getState()).toMatchObject({ phase: "thinking", chatId: 7 });
    readingStarted(7);
    expect(phase()).toBe("speaking");
  });
});

describe("a tap while the send is on its way", () => {
  it("stops it, listens, and a refusal of the stopped send says nothing", async () => {
    let answer: (ok: boolean) => void = () => undefined;
    send.mockImplementationOnce(
      () =>
        new Promise<boolean>((resolve) => {
          useApp.setState({ generation: gen(1) });
          answer = resolve;
        }),
    );
    await talk();
    await utter("Tell me a story");
    expect(phase()).toBe("thinking");
    useTalk.getState().tap();
    expect(stop).toHaveBeenCalledWith(1);
    useApp.setState({ generation: null });
    answer(false);
    await flush();
    expect(phase()).toBe("listening");
  });
});

describe("a card already waiting when Talk starts", () => {
  it("waits for it before hearing anything", async () => {
    useApp.setState({ approvals: [approval("a1", 1)] });
    await useTalk.getState().start();
    await flush();
    expect(phase()).toBe("waiting");
    expect(hearingPaused()).toBe(true);
    useApp.getState().removeApproval("a1");
    expect(phase()).toBe("listening");
  });
});

describe("review fixes", () => {
  it("I2: a tap while the words wait for the interrupted reply to end: they are never sent", async () => {
    await untilSpeaking();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    asked[1]!.answer("Tell me about Porto instead");
    await flush();
    expect(phase()).toBe("thinking");
    useTalk.getState().tap();
    expect(phase()).toBe("listening");
    useApp.setState({ generation: null });
    await flush();
    expect(send).toHaveBeenCalledTimes(1);
    expect(phase()).toBe("listening");
  });

  it("I3: the reading stopped by the person while the reply runs: listening, and the reply's end later changes nothing", async () => {
    await untilSpeaking();
    readingEnded("stopped");
    expect(phase()).toBe("listening");
    expect(hearingPaused()).toBe(false);
    useApp.setState({ generation: null });
    await flush();
    vi.advanceTimersByTime(10);
    expect(phase()).toBe("listening");
    // The next turn: hearing stays off while it thinks.
    await utter("And what about tomorrow");
    expect(phase()).toBe("thinking");
    vi.advanceTimersByTime(10);
    expect(hearingPaused()).toBe(true);
    readingStarted();
    expect(phase()).toBe("speaking");
  });

  it("I4: a reply Talk did not send (Regenerate, Continue) is taken on: thinking, nothing heard, then speaking", async () => {
    await talk();
    useApp.setState({ generation: gen(1) });
    expect(phase()).toBe("thinking");
    expect(hearingPaused()).toBe(true);
    readingStarted();
    expect(phase()).toBe("speaking");
    expect(lastStrict()).toBe(true);
    useApp.setState({ generation: null });
    readingEnded("read");
    expect(phase()).toBe("listening");
  });

  it("I4: a reply taken on while someone is heard or words are turned into text drops those words", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    useApp.setState({ generation: gen(1) });
    expect(phase()).toBe("thinking");
    expect(dictate.cancel).toHaveBeenCalledWith(asked[0]!.id);
    asked[0]!.answer("These words are dropped");
    await flush();
    expect(send).not.toHaveBeenCalled();
  });

  it("I4: any read-aloud sound while Talk listens puts the higher bar on while it plays, and 300 ms after", async () => {
    await talk();
    useReadAloud.setState({ reading: 5, playing: true });
    expect(lastStrict()).toBe(true);
    expect(phase()).toBe("listening");
    useReadAloud.setState({ reading: null, playing: false });
    expect(lastStrict()).toBe(true);
    vi.advanceTimersByTime(STRICT_TAIL_MS);
    expect(lastStrict()).toBe(false);
  });

  it("Ma: a card that comes while turning: the words are not sent, waiting, then listening once answered", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    useApp.getState().addApproval(approval("a1", 1));
    expect(phase()).toBe("turning");
    asked[0]!.answer("Yes, go ahead and do it");
    await flush();
    expect(phase()).toBe("waiting");
    expect(send).not.toHaveBeenCalled();
    useApp.getState().removeApproval("a1");
    expect(phase()).toBe("listening");
    expect(hearingPaused()).toBe(false);
  });

  it("Mb: an error the app shows while the reply runs (a search) is not the reply's failure", async () => {
    await untilThinking();
    useApp.setState({ error: { code: "search", message: "The search failed.", nextStep: "", details: "" } });
    useApp.setState({ generation: null });
    readingEnded("nothing");
    expect(phase()).toBe("listening");
  });

  it("Mc: the reply ends (nothing reading it) while a card waits: listening once it is answered", async () => {
    await untilThinking();
    useApp.getState().addApproval(approval("a1", 1));
    useApp.setState({ generation: null });
    expect(phase()).toBe("waiting");
    useApp.getState().removeApproval("a1");
    expect(phase()).toBe("listening");
    expect(hearingPaused()).toBe(false);
  });

  it("T5 M2: a tap while turning does nothing: the words on their way are kept and sent", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    useTalk.getState().tap();
    expect(phase()).toBe("turning");
    expect(dictate.cancel).not.toHaveBeenCalled();
    asked[0]!.answer("Still wanted");
    await flush();
    expect(send).toHaveBeenCalledWith("Still wanted");
  });

  it("Md: a transcription that never answers pauses after 60 s", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    vi.advanceTimersByTime(TURNING_TIMEOUT_MS - 1);
    expect(phase()).toBe("turning");
    vi.advanceTimersByTime(1);
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.turningTimeout, pausedBy: "timeout" });
    expect(dictate.cancel).toHaveBeenCalledWith(asked[0]!.id);
    expect(fake().closed).toBe(true);
  });

  it("Me: a reply already running in the chat when Talk starts is taken on, and listening follows its end", async () => {
    useApp.setState({ generation: gen(1) });
    await useTalk.getState().start();
    await flush();
    expect(phase()).toBe("thinking");
    expect(hearingPaused()).toBe(true);
    useApp.setState({ generation: null });
    expect(phase()).toBe("listening");
  });
});

describe("re-review minors", () => {
  it("dropped words while a card is on screen: waiting, not listening", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    useApp.getState().addApproval(approval("a1", 1));
    asked[0]!.answer("[BLANK_AUDIO]");
    await flush();
    expect(phase()).toBe("waiting");
    expect(hearingPaused()).toBe(true);
    useApp.getState().removeApproval("a1");
    expect(phase()).toBe("listening");
  });

  it("a tap while turning with a card on screen changes nothing: the words wait for the card", async () => {
    await talk();
    fake().emit({ type: "start" });
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    useApp.getState().addApproval(approval("a1", 1));
    useTalk.getState().tap();
    expect(phase()).toBe("turning");
    asked[0]!.answer("Hello");
    await flush();
    expect(phase()).toBe("waiting");
    expect(send).not.toHaveBeenCalled();
  });

  it("an error the app shows after the reply ended, while its reading plays, is not the reply's failure", async () => {
    await untilSpeaking();
    useApp.setState({ generation: null });
    expect(phase()).toBe("speaking");
    useApp.setState({ error: { code: "search", message: "The search failed.", nextStep: "", details: "" } });
    readingEnded("read");
    expect(phase()).toBe("listening");
  });
});

describe("D7.3 live words in Talk", () => {
  it("streams chunks, shows live deltas while hearing, commits final text, and clears liveWords", async () => {
    const deltaRef: { current: ((d: { id: string; text: string }) => void) | null } = { current: null };
    const liveStart = vi.fn<(id: string) => Promise<void>>(async () => undefined);
    const liveAppend = vi.fn<(id: string, pcm: Uint8Array) => Promise<void>>(async () => undefined);
    const liveCommit = vi.fn<(id: string) => Promise<{ text: string }>>(async () => ({
      text: "Tell me about Lisbon",
    }));
    const liveCancel = vi.fn<(id: string) => Promise<void>>(async () => undefined);
    setDictateApi({
      ...dictate,
      liveStart,
      liveAppend,
      liveCommit,
      liveCancel,
      onLiveDelta: async (cb) => {
        deltaRef.current = cb;
        return () => {
          deltaRef.current = null;
        };
      },
    });
    await talk();
    fake().emit({ type: "start" });
    await flush();
    expect(liveStart).toHaveBeenCalledTimes(1);
    const liveId = liveStart.mock.calls[0]![0];
    fake().opts.onSpeechChunk?.(audio(0.2));
    await flush();
    expect(liveAppend).toHaveBeenCalledTimes(1);
    deltaRef.current?.({ id: liveId, text: "Tell me about" });
    expect(useTalk.getState().liveWords).toBe("Tell me about");
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    expect(liveCommit).toHaveBeenCalledWith(liveId);
    expect(dictate.transcribe).not.toHaveBeenCalled();
    expect(useTalk.getState().liveWords).toBe("");
    expect(send).toHaveBeenCalledWith("Tell me about Lisbon");
  });

  it("shows all the words heard so far, though the engine sends them a piece at a time", async () => {
    let delta: (d: { id: string; text: string }) => void = () => undefined;
    const liveStart = vi.fn<(id: string) => Promise<void>>(async () => undefined);
    setDictateApi({
      ...dictate,
      liveStart,
      liveAppend: async () => undefined,
      liveCommit: async () => ({ text: "Tell me about Paris" }),
      liveCancel: async () => undefined,
      onLiveDelta: async (cb) => {
        delta = cb;
        return () => undefined;
      },
    });
    await talk();
    fake().emit({ type: "start" });
    await flush();
    const id = liveStart.mock.calls[0]![0];
    for (const text of ["Tell", " me", " about"]) delta({ id, text });
    expect(useTalk.getState().liveWords).toBe("Tell me about");
    // The next utterance starts from nothing.
    fake().emit({ type: "cancel" });
    fake().emit({ type: "start" });
    await flush();
    delta({ id: liveStart.mock.calls[1]![0], text: "Stop" });
    expect(useTalk.getState().liveWords).toBe("Stop");
  });

  it("sends the live sound in order, one append at a time, to its last chunk, before it commits", async () => {
    const started: (() => void)[] = [];
    const calls: string[] = [];
    const appended: (() => void)[] = [];
    setDictateApi({
      ...dictate,
      liveStart: () => new Promise<void>((resolve) => started.push(resolve)),
      liveAppend: (_id, pcm) => {
        calls.push(`append ${Array.from(new Int16Array(pcm.slice().buffer)).join(",")}`);
        return new Promise<void>((resolve) => appended.push(resolve));
      },
      liveCommit: async () => {
        calls.push("commit");
        return { text: "Stop the server" };
      },
      liveCancel: async () => undefined,
      onLiveDelta: async () => () => undefined,
    });
    await talk();
    fake().emit({ type: "start" });
    const chunk = (...samples: number[]) => fake().opts.onSpeechChunk?.(Int16Array.from(samples));
    // Heard while the engine still starts.
    chunk(1, 2);
    chunk(3);
    started[0]!();
    await flush();
    expect(calls).toEqual(["append 1,2,3"]);
    // The last chunk comes just before the end, while the first is still on its way.
    chunk(4, 5);
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    expect(calls).toEqual(["append 1,2,3"]);
    appended[0]!();
    await flush();
    expect(calls).toEqual(["append 1,2,3", "append 4,5"]);
    appended[1]!();
    await flush();
    expect(calls).toEqual(["append 1,2,3", "append 4,5", "commit"]);
    expect(send).toHaveBeenCalledWith("Stop the server");
  });

  it("keeps a live append within the engine's 64 KiB, and sends nothing more once Talk ends", async () => {
    const sizes: number[] = [];
    let answer: () => void = () => undefined;
    let started: () => void = () => undefined;
    const liveCancel = vi.fn(async () => undefined);
    setDictateApi({
      ...dictate,
      liveStart: () => new Promise<void>((resolve) => (started = resolve)),
      liveAppend: (_id, pcm) => {
        sizes.push(pcm.byteLength);
        return new Promise<void>((resolve) => (answer = resolve));
      },
      liveCommit: async () => ({ text: "never" }),
      liveCancel,
      onLiveDelta: async () => () => undefined,
    });
    await talk();
    fake().emit({ type: "start" });
    for (let i = 0; i < 5; i++) fake().opts.onSpeechChunk?.(audio(1));
    started();
    await flush();
    answer();
    await flush();
    expect(sizes).toEqual([64_000, 64_000]);
    useTalk.getState().end();
    expect(liveCancel).toHaveBeenCalledTimes(1);
    answer();
    await flush();
    expect(sizes).toHaveLength(2);
  });

  it("turns the whole utterance into text when a live append fails", async () => {
    const liveCommit = vi.fn(async () => ({ text: "never" }));
    setDictateApi({
      ...dictate,
      liveStart: async () => undefined,
      liveAppend: async () => {
        throw new Error("closed");
      },
      liveCommit,
      liveCancel: async () => undefined,
      onLiveDelta: async () => () => undefined,
    });
    await talk();
    fake().emit({ type: "start" });
    await flush();
    fake().opts.onSpeechChunk?.(audio(0.2));
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    expect(liveCommit).not.toHaveBeenCalled();
    expect(dictate.transcribe).toHaveBeenCalledTimes(1);
  });

  it("falls back cleanly to one-shot transcribe when the live session fails", async () => {
    const liveStart = vi.fn(async () => {
      throw new Error("realtime unsupported");
    });
    const liveAppend = vi.fn(async () => undefined);
    const liveCommit = vi.fn(async () => ({ text: "never" }));
    const liveCancel = vi.fn(async () => undefined);
    setDictateApi({
      ...dictate,
      liveStart,
      liveAppend,
      liveCommit,
      liveCancel,
      onLiveDelta: async () => () => undefined,
    });
    await talk();
    fake().emit({ type: "start" });
    await flush();
    fake().opts.onSpeechChunk?.(audio(0.2));
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    expect(liveCommit).not.toHaveBeenCalled();
    expect(dictate.transcribe).toHaveBeenCalledTimes(1);
    asked[0]!.answer("Fallback transcript works");
    await flush();
    expect(send).toHaveBeenCalledWith("Fallback transcript works");
  });

  it("D3.2: keeps the local chat model awake while Talk is open and stops when Talk ends", async () => {
    ipcMock.keepChatModelAwake.mockClear();
    await talk();
    expect(ipcMock.keepChatModelAwake).toHaveBeenCalledTimes(1);
    fake().emit({ type: "start" });
    vi.advanceTimersByTime(60_000);
    expect(ipcMock.keepChatModelAwake).toHaveBeenCalledTimes(2);
    useTalk.getState().end();
    vi.advanceTimersByTime(120_000);
    expect(ipcMock.keepChatModelAwake).toHaveBeenCalledTimes(2);
  });

  it("FE-H09: falls back to one-shot transcribe when liveCommit returns empty/whitespace text", async () => {
    const liveStart = vi.fn().mockResolvedValue(undefined);
    const liveAppend = vi.fn().mockResolvedValue(undefined);
    const liveCommit = vi.fn().mockResolvedValue({ text: "   ", seconds: 2 });
    const liveCancel = vi.fn().mockResolvedValue(undefined);
    setDictateApi({
      ...dictate,
      liveStart,
      liveAppend,
      liveCommit,
      liveCancel,
      onLiveDelta: async () => () => undefined,
    });
    await talk();
    fake().emit({ type: "start" });
    await flush();
    fake().opts.onSpeechChunk?.(audio(0.2));
    fake().emit({ type: "end", audio: audio(2) });
    await flush();
    expect(liveCommit).toHaveBeenCalledTimes(1);
    expect(dictate.transcribe).toHaveBeenCalledTimes(1);
    asked[0]!.answer("Recovered utterance");
    await flush();
    expect(send).toHaveBeenCalledWith("Recovered utterance");
  });

  it("passes avoidLoopback and saved voice mic deviceId to makeListener", async () => {
    const { saveVoiceMicId } = await import("../lib/dictate/devices");
    saveVoiceMicId("usb-talk-mic");
    try {
      await talk();
      expect(fake().opts.avoidLoopback).toBe(true);
      expect(fake().opts.deviceId).toBe("usb-talk-mic");
    } finally {
      saveVoiceMicId(null);
    }
  });
});
