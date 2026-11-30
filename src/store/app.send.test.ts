// [0.3.0 F3] A send says whether the app took the message. The message box was emptied before
// the app answered, so a refusal (a different model loaded, a model that reads no pictures, a
// document too big, a reply already running) lost what was typed. `send` now resolves to
// `true` once the app has stored the message and started the reply, and to `false` when it
// refuses or a reply is already running; the box clears only on `true`. And a Stop the app
// refuses shows its error instead of nothing.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatDetail, ErrorInfo, TurnStreamEvent } from "../lib/types";

type OnEvent = (e: TurnStreamEvent) => void;

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  getChat: vi.fn(async (): Promise<unknown> => {
    throw new Error("not read in these tests");
  }),
  listChats: vi.fn(async () => [] as unknown[]),
  sendMessage: vi.fn<(opts: unknown, onEvent: OnEvent) => Promise<void>>(async () => undefined),
  stopGeneration: vi.fn<(chatId?: number | null) => Promise<void>>(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { useApp } = await import("./app");

const detail = (id: number): ChatDetail => ({
  chat: {
    id,
    title: `Chat ${id}`,
    modelRef: "local:/m.gguf",
    systemPrompt: null,
    leafMessageId: null,
    createdAt: 0,
    updatedAt: 0,
    thinking: true,
    workingFolder: null,
  },
  messages: [],
});

const NO_VISION: ErrorInfo = {
  code: "no_vision",
  message: "This model was loaded without an image file, so it can't read images.",
  nextStep: "Pick a model with the vision badge, or remove the image.",
  details: "",
};
const NOTICE: ErrorInfo = {
  code: "stepCap",
  message: "The model reached the step limit for one turn.",
  nextStep: "Choose Continue to let it carry on.",
  details: "",
};

async function flush() {
  for (let i = 0; i < 6; i++) await Promise.resolve();
}

/** What `send` has answered so far ("waiting": nothing yet). */
function answerOf(sent: Promise<unknown>): { now: unknown } {
  const answer: { now: unknown } = { now: "waiting" };
  void sent.then((v) => {
    answer.now = v;
  });
  return answer;
}

beforeEach(() => {
  vi.clearAllMocks();
  ipcMock.sendMessage.mockImplementation(async () => undefined);
  ipcMock.stopGeneration.mockImplementation(async () => undefined);
  useApp.setState({
    activeChatId: 1,
    detail: detail(1),
    generation: null,
    runningTurn: null,
    stoppedTurns: {},
    turnNotes: null,
    error: null,
  });
});

describe("send says whether the app took the message", () => {
  it("answers true once the app has started the reply, long before the reply is done", async () => {
    // The call to the app ends only when the whole reply is written.
    let started: () => void = () => undefined;
    ipcMock.sendMessage.mockImplementation(
      (_opts, onEvent) =>
        new Promise<void>(() => {
          started = () => onEvent({ type: "started", userMessageId: 5 });
        }),
    );
    const answer = answerOf(useApp.getState().send("hi"));
    await flush();
    // Stored nowhere yet: the app is still checking the message.
    expect(answer.now).toBe("waiting");
    started();
    await flush();
    expect(answer.now).toBe(true);
    // The reply is still being written.
    expect(useApp.getState().generation?.chatId).toBe(1);
    expect(useApp.getState().error).toBeNull();
  });

  it("answers true when the reply ended without a word about its start", async () => {
    await expect(useApp.getState().send("hi")).resolves.toBe(true);
  });

  it("answers false when the app refuses, and shows why", async () => {
    ipcMock.sendMessage.mockRejectedValue(NO_VISION);
    await expect(useApp.getState().send("What is in this picture?")).resolves.toBe(false);
    expect(useApp.getState().error).toEqual(NO_VISION);
    expect(useApp.getState().generation).toBeNull();
  });

  it("answers false while a reply is being written, and sends nothing", async () => {
    // This window's own reply, then one it did not start.
    useApp.setState({ runningTurn: 2 });
    await expect(useApp.getState().send("hi")).resolves.toBe(false);
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    expect(useApp.getState().error).toBeNull();
  });

  it("a refusal leaves the chat's notice with Continue where it was; a message taken clears it", async () => {
    useApp.setState({ stoppedTurns: { 1: NOTICE, 2: NOTICE } });
    ipcMock.sendMessage.mockRejectedValueOnce(NO_VISION);
    await expect(useApp.getState().send("Continue where you left off.")).resolves.toBe(false);
    expect(useApp.getState().stoppedTurns).toEqual({ 1: NOTICE, 2: NOTICE });
    await expect(useApp.getState().send("Continue where you left off.")).resolves.toBe(true);
    expect(useApp.getState().stoppedTurns).toEqual({ 2: NOTICE });
  });

  it("still shows an error that comes after the reply started", async () => {
    const broken: ErrorInfo = { code: "unexpected", message: "Something went wrong.", nextStep: "Try again.", details: "" };
    ipcMock.sendMessage.mockImplementation(async (_opts, onEvent) => {
      onEvent({ type: "started", userMessageId: 5 });
      throw broken;
    });
    await expect(useApp.getState().send("hi")).resolves.toBe(true);
    await flush();
    expect(useApp.getState().error).toEqual(broken);
    expect(useApp.getState().generation).toBeNull();
  });
});

describe("Stop", () => {
  it("shows the error when the app could not stop the reply", async () => {
    const failed: ErrorInfo = {
      code: "unexpected",
      message: "The reply could not be stopped.",
      nextStep: "Try again.",
      details: "",
    };
    ipcMock.stopGeneration.mockRejectedValue(failed);
    await expect(useApp.getState().stop(1)).resolves.toBeUndefined();
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
    expect(useApp.getState().error).toEqual(failed);
  });

  it("says nothing when the reply stopped", async () => {
    await useApp.getState().stop(1);
    expect(useApp.getState().error).toBeNull();
  });
});
