// Talk mode with the real app, read-aloud and talk stores together (0.4.1 T4 review): read aloud
// (subscribed first, by the chat's `followReplies`) and Talk hear the same app updates, in that
// order; whichever hears the end of a reply first, a failure pauses Talk and it never loops.
// Only the backend, the speech engine, the microphone and the `<audio>` are fakes.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Listener } from "../lib/talk/listener";
import type { VadEvent } from "../lib/talk/vad";
import type { ChatDetail, ErrorInfo, MessageDto, TurnStreamEvent } from "../lib/types";

let emit: (e: TurnStreamEvent) => void = () => undefined;

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  getChat: vi.fn(),
  listChats: vi.fn(async () => []),
  sendMessage: vi.fn(),
  regenerate: vi.fn(),
  stopGeneration: vi.fn(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("../components/voice/api");

const api = await import("../components/voice/api");
const { KOKORO, models, PREFS } = await import("../components/voice/testing/fixtures");
const { setListenerFactory } = await import("../lib/talk/listener");
const { TALK } = await import("../lib/words");
const { useApp } = await import("./app");
const { draftOf, useDrafts } = await import("./drafts");
const { setDictateApi } = await import("./dictate");
const { useStudio } = await import("./studio");
const { useVoice } = await import("./voice");
const { followReplies, readAloudAudio, useReadAloud } = await import("./readAloud");
const { useTalk } = await import("./talk");

async function flush() {
  for (let i = 0; i < 50; i++) await Promise.resolve();
}

const chat = (id: number, messages: MessageDto[] = []): ChatDetail => ({
  chat: { id, title: "c", modelRef: "local:/m.gguf", systemPrompt: null, leafMessageId: null, createdAt: 0, updatedAt: 0, thinking: true, workingFolder: null },
  messages,
});

function message(id: number, role: "user" | "assistant", text: string, error: ErrorInfo | null = null): MessageDto {
  return {
    id,
    parentId: id - 1,
    role,
    text,
    reasoning: null,
    status: error ? "error" : "complete",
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

/** What the backend has stored for chat 1. */
let stored = chat(1, [message(1, "user", "Hi"), message(2, "assistant", "Hello.")]);

// The microphone.
let hearEvent: (e: VadEvent) => void = () => undefined;
let strict: boolean[] = [];
let paused: boolean[] = [];
// The speech engine.
let answers: ((text: string) => void)[] = [];
let refusals: ((e: unknown) => void)[] = [];
// The voice: each `voice_speak` answered when the test says; the `<audio>` plays when asked.
let spoken: { answer(): void; refuse(e: unknown): void }[] = [];
const sounding = new WeakSet<HTMLMediaElement>();
const original = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };

const phase = () => useTalk.getState().phase;
const audio = (seconds: number) => new Int16Array(Math.round(16_000 * seconds)).fill(800);

async function say(words: string) {
  hearEvent({ type: "start" });
  hearEvent({ type: "end", audio: audio(2) });
  await flush();
  answers[answers.length - 1]!(words);
  await flush();
}

async function ended() {
  const el = readAloudAudio()!;
  sounding.delete(el);
  el.dispatchEvent(new Event("ended"));
  await flush();
}

let unfollow: () => void = () => undefined;

beforeEach(() => {
  strict = [];
  paused = [];
  answers = [];
  refusals = [];
  spoken = [];
  stored = chat(1, [message(1, "user", "Hi"), message(2, "assistant", "Hello.")]);
  setListenerFactory(async (cb) => {
    hearEvent = cb;
    const l: Listener = {
      setStrict: (on) => void strict.push(on),
      pauseHearing: (on) => void paused.push(on),
      close: () => {
        hearEvent = () => undefined;
      },
    };
    return l;
  });
  setDictateApi({
    status: async () => ({ offer: null, installed: { catalogId: "x", name: "x" }, downloadGroup: null }),
    transcribe: () =>
      new Promise<{ text: string }>((resolve, reject) => {
        answers.push((text) => resolve({ text }));
        refusals.push(reject);
      }),
    cancel: async () => undefined,
    download: async () => "g",
  } as never);
  ipcMock.getChat.mockImplementation(async () => stored);
  ipcMock.sendMessage.mockReset().mockImplementation((_opts: unknown, onEvent: (e: TurnStreamEvent) => void) => {
    emit = onEvent;
    return new Promise<void>(() => undefined);
  });
  ipcMock.stopGeneration.mockClear();
  vi.mocked(api.voiceSpeak).mockImplementation(
    () =>
      new Promise<ArrayBuffer>((resolve, reject) => {
        spoken.push({ answer: () => resolve(new ArrayBuffer(8)), refuse: reject });
      }),
  );
  vi.mocked(api.voiceSpeakCancel).mockResolvedValue(undefined);
  URL.createObjectURL = vi.fn(() => "blob:x");
  URL.revokeObjectURL = vi.fn();
  vi.spyOn(HTMLMediaElement.prototype, "paused", "get").mockImplementation(function (this: HTMLMediaElement) {
    return !sounding.has(this);
  });
  vi.spyOn(HTMLMediaElement.prototype, "play").mockImplementation(async function (this: HTMLMediaElement) {
    sounding.add(this);
  });
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(function (this: HTMLMediaElement) {
    sounding.delete(this);
  });
  useVoice.setState({ prefs: { ...PREFS, readAloud: false }, models: models([KOKORO]) });
  useStudio.setState({ view: "chat" });
  useApp.setState({ activeChatId: 1, detail: stored, generation: null, runningTurn: null, approvals: [], error: null });
  useReadAloud.setState({ reading: null, playing: false, failed: {} });
  useDrafts.setState({ byChat: {} });
  // The chat is drawn: read aloud follows it, subscribed before Talk.
  unfollow = followReplies();
});

afterEach(() => {
  useTalk.getState().end();
  unfollow();
  setListenerFactory(null);
  setDictateApi(null);
  URL.createObjectURL = original.create;
  URL.revokeObjectURL = original.revoke;
  vi.restoreAllMocks();
});

async function talk() {
  await useTalk.getState().start();
  await flush();
  expect(phase()).toBe("listening");
}

describe("Talk with the real stores", () => {
  it("the whole loop: the reply is read with Read replies aloud off, under the higher bar, then listening again", async () => {
    await talk();
    await say("Plan a day in Lisbon");
    expect(phase()).toBe("thinking");
    emit({ type: "started", userMessageId: 3 });
    emit({ type: "content", text: "Lisbon is hilly. Trams" });
    await flush();
    spoken[0]!.answer();
    await flush();
    expect(phase()).toBe("speaking");
    expect(strict.at(-1)).toBe(true);
    expect(paused.at(-1)).toBe(false);
    emit({ type: "content", text: " help." });
    stored = chat(1, [...stored.messages, message(3, "user", "Plan a day in Lisbon"), message(4, "assistant", "Lisbon is hilly. Trams help.")]);
    emit({ type: "messageSaved", messageId: 4, role: "assistant" });
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(phase()).toBe("speaking");
    await ended();
    spoken[1]!.answer();
    await flush();
    await ended();
    expect(phase()).toBe("listening");
    expect(paused.at(-1)).toBe(false);
  });

  it("a sound with no words (the backend's dictate_nothing_heard): listening again, nothing sent, no pause", async () => {
    await talk();
    hearEvent({ type: "start" });
    hearEvent({ type: "end", audio: audio(0.6) });
    await flush();
    refusals[refusals.length - 1]!({ code: "dictate_nothing_heard", message: "I couldn't hear any words.", nextStep: "Try again, a little closer to the microphone.", details: "" });
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "listening", pausedBy: null });
    expect(paused.at(-1)).toBe(false);
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    await say("Plan a day in Lisbon");
    expect(phase()).toBe("thinking");
  });

  it("C1: a send the app refuses pauses Talk with the reason (read aloud hearing the end first says nothing was read)", async () => {
    ipcMock.sendMessage.mockReset().mockRejectedValue({ code: "no_model", message: "No model is loaded.", nextStep: "", details: "" });
    await talk();
    await say("Hello there, how are you");
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: `${TALK.sendFailed("No model is loaded.")} ${TALK.wordsKept}` });
    expect(useApp.getState().error?.message).toBe("No model is loaded.");
    // What was said is in the chat's draft, for the box once Talk ends (final review M-4, N-2).
    expect(draftOf(1).text).toBe("Hello there, how are you");
  });

  it("C1: a reply that ends with an error before anything was read pauses Talk with the stored reason", async () => {
    await talk();
    await say("Hello there, how are you");
    emit({ type: "started", userMessageId: 3 });
    await flush();
    const failure: ErrorInfo = { code: "engine", message: "The model stopped.", nextStep: "Try again.", details: "" };
    stored = chat(1, [...stored.messages, message(3, "user", "Hello there, how are you"), message(4, "assistant", "", failure)]);
    emit({ type: "finished", status: "error", message: "The model stopped." });
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.replyFailed("The model stopped. Try again.") });
  });

  it("a voice failure pauses Talk, and the reading's end that follows does not take it back to listening", async () => {
    await talk();
    await say("Hello there, how are you");
    emit({ type: "started", userMessageId: 3 });
    emit({ type: "content", text: "One sentence here. Two" });
    await flush();
    spoken[0]!.refuse({ code: "voice_engine_failed", message: "The voice engine stopped.", nextStep: "", details: "" });
    await flush();
    expect(useTalk.getState()).toMatchObject({ phase: "paused", line: TALK.voiceFailed("The voice engine stopped.") });
  });

  it("I2: a tap while the words wait for the interrupted reply to end: nothing is sent", async () => {
    await talk();
    await say("Plan a day in Lisbon");
    emit({ type: "started", userMessageId: 3 });
    emit({ type: "content", text: "Lisbon is hilly. Trams" });
    await flush();
    spoken[0]!.answer();
    await flush();
    expect(phase()).toBe("speaking");
    // Spoken over: the reply is stopped, but has not ended yet when the words are known.
    await say("No, tell me about Porto");
    expect(phase()).toBe("thinking");
    expect(ipcMock.stopGeneration).toHaveBeenCalled();
    useTalk.getState().tap();
    emit({ type: "finished", status: "stopped", message: null });
    await flush();
    expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1);
    expect(phase()).toBe("listening");
  });

  it("I3/I4: another reply's speaker button while Talk speaks: listening, under the higher bar while that sound plays", async () => {
    await talk();
    await say("Plan a day in Lisbon");
    emit({ type: "started", userMessageId: 3 });
    emit({ type: "content", text: "Lisbon is hilly. Trams" });
    await flush();
    spoken[0]!.answer();
    await flush();
    expect(phase()).toBe("speaking");
    useReadAloud.getState().play(2, "Hello.");
    await flush();
    expect(phase()).toBe("listening");
    spoken[spoken.length - 1]!.answer();
    await flush();
    expect(useReadAloud.getState().playing).toBe(true);
    expect(strict.at(-1)).toBe(true);
    // The reply Talk sent ends meanwhile: nothing changes, and hearing stays on.
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    expect(phase()).toBe("listening");
    expect(paused.at(-1)).toBe(false);
  });

  it("I4: Regenerate while Talk listens: the reply is taken on, read, and listening follows", async () => {
    ipcMock.regenerate.mockImplementation((_c: number, _m: number, onEvent: (e: TurnStreamEvent) => void) => {
      emit = onEvent;
      return new Promise<void>(() => undefined);
    });
    await talk();
    void useApp.getState().regenerate(2);
    await flush();
    expect(phase()).toBe("thinking");
    expect(paused.at(-1)).toBe(true);
    emit({ type: "started", userMessageId: 1 });
    emit({ type: "content", text: "Hi again. More" });
    await flush();
    spoken[0]!.answer();
    await flush();
    expect(phase()).toBe("speaking");
    stored = chat(1, [message(1, "user", "Hi"), message(5, "assistant", "Hi again. More.")]);
    emit({ type: "messageSaved", messageId: 5, role: "assistant" });
    emit({ type: "finished", status: "complete", message: null });
    await flush();
    await ended();
    spoken[1]!.answer();
    await flush();
    await ended();
    expect(phase()).toBe("listening");
  });
});
