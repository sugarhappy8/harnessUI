// [0.3.0 F3] A send says whether the app took the message. The message box was emptied before
// the app answered, so a refusal (a different model loaded, a model that reads no pictures, a
// document too big, a reply already running) lost what was typed. `send` now resolves to
// `true` once the app has stored the message and started the reply, and to `false` when it
// refuses or a reply is already running; the box clears only on `true`. And a Stop the app
// refuses shows its error instead of nothing.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatDetail, ErrorInfo, MessageDto, TurnStreamEvent } from "../lib/types";

type OnEvent = (e: TurnStreamEvent) => void;

/** The chats the app has, by id (none: reading one fails). */
const chats = vi.hoisted(() => new Map<number, unknown>());

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  getChat: vi.fn(async (chatId: number): Promise<unknown> => {
    if (!chats.has(chatId)) throw new Error("not read in these tests");
    return chats.get(chatId);
  }),
  listChats: vi.fn(async () => [] as unknown[]),
  /** The next chat the app makes has id 9. */
  createChat: vi.fn(async (modelRef: string | null) => {
    const made = { chat: { id: 9, title: "New chat", modelRef }, messages: [] };
    chats.set(9, made);
    return made.chat;
  }),
  deleteChat: vi.fn(async (chatId: number) => void chats.delete(chatId)),
  sendMessage: vi.fn<(opts: unknown, onEvent: OnEvent) => Promise<void>>(async () => undefined),
  regenerate: vi.fn<(chatId: number, messageId: number, onEvent: OnEvent) => Promise<void>>(async () => undefined),
  stopGeneration: vi.fn<(chatId?: number | null) => Promise<void>>(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { useApp, NO_REPLY } = await import("./app");
const { draftOf, editDraft, useDrafts } = await import("./drafts");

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
  chats.clear();
  useDrafts.setState({ byChat: {} });
  ipcMock.sendMessage.mockImplementation(async () => undefined);
  ipcMock.regenerate.mockImplementation(async () => undefined);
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

// [0.3.0 F3] What is written in the message box belongs to its chat (src/store/drafts.ts). On
// the first screen no chat is open: what is written there is for the chat that is made next,
// and goes with it when it is made, so it is in the box of the chat that opens.
describe("what was written before the chat had an id", () => {
  const write = (text: string) => editDraft(null, (d) => ({ ...d, text }));

  beforeEach(() => {
    useApp.setState({ activeChatId: null, detail: null, runtime: null, modelOptions: [] });
  });

  it("stays with the new chat when the app refuses its first message", async () => {
    write("My first question");
    ipcMock.sendMessage.mockRejectedValue(NO_VISION);
    await expect(useApp.getState().send("My first question")).resolves.toBe(false);
    // The chat was made and is open; the message is still in its box.
    expect(useApp.getState().activeChatId).toBe(9);
    expect(draftOf(9).text).toBe("My first question");
    expect(draftOf(null).text).toBe("");
  });

  it("stays on the first screen when the chat for the first message could not be made, with the reason", async () => {
    const failed: ErrorInfo = { code: "unexpected", message: "The chat could not be made.", nextStep: "Try again.", details: "" };
    write("My first question");
    ipcMock.createChat.mockRejectedValueOnce(failed);
    await expect(useApp.getState().send("My first question")).resolves.toBe(false);
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    expect(useApp.getState().error).toEqual(failed);
    expect(useApp.getState().activeChatId).toBeNull();
    expect(draftOf(null).text).toBe("My first question");
  });

  it("goes to the chat that New chat makes from the first screen", async () => {
    write("Half a thought");
    await useApp.getState().newChat();
    expect(useApp.getState().activeChatId).toBe(9);
    expect(draftOf(9).text).toBe("Half a thought");
    expect(draftOf(null).text).toBe("");
  });

  it("goes to the chat a picked model makes from the first screen", async () => {
    write("Half a thought");
    await useApp.getState().setChatModel("remote:1:m");
    expect(useApp.getState().activeChatId).toBe(9);
    expect(draftOf(9).text).toBe("Half a thought");
    expect(draftOf(null).text).toBe("");
  });

  it("stays where it is when a new chat is made while another chat is open", async () => {
    write("For later, from the first screen");
    chats.set(1, detail(1));
    useApp.setState({ activeChatId: 1, detail: detail(1) });
    editDraft(1, (d) => ({ ...d, text: "In chat 1" }));
    await useApp.getState().newChat();
    expect(useApp.getState().activeChatId).toBe(9);
    // The new chat starts empty; each of the others keeps its own.
    expect(draftOf(9).text).toBe("");
    expect(draftOf(1).text).toBe("In chat 1");
    expect(draftOf(null).text).toBe("For later, from the first screen");
  });
});

describe("a deleted chat", () => {
  it("takes what was written in it with it, and no other chat's", async () => {
    chats.set(1, detail(1));
    editDraft(1, (d) => ({ ...d, text: "Never sent" }));
    editDraft(2, (d) => ({ ...d, text: "Kept" }));
    await useApp.getState().deleteChat(1);
    expect(draftOf(1).text).toBe("");
    expect(Object.keys(useDrafts.getState().byChat)).toEqual(["2"]);
    expect(draftOf(2).text).toBe("Kept");
  });
});

// [0.3.0 F3 fix round 1] The app checks a message, stores it, and only then gets the turn
// ready. A failure there (pinned text that does not fit what the model remembers) comes back
// before the reply starts, like a refusal, but the message is already in the chat. Told
// "refused", the box kept the text, the stored message was not on screen, and the next Send
// stored it a second time. The store reads the chat again to tell the two apart, by message
// id: a message of the person's newer than the newest one before the call was stored.
describe("a message the app kept although the reply could not start", () => {
  const PINNED: ErrorInfo = {
    code: "pinned_do_not_fit",
    message: "The pinned text does not fit in what the model can remember.",
    nextStep: "Unpin something, or give the model more memory in Model settings.",
    details: "",
  };

  function message(id: number, role: "user" | "assistant", text: string, parentId: number | null): MessageDto {
    return {
      id,
      parentId,
      role,
      text,
      reasoning: null,
      status: "complete",
      modelRef: null,
      promptTokens: null,
      completionTokens: null,
      tokensPerSecond: null,
      error: null,
      createdAt: 0,
      siblingIds: [id],
      imageIds: [],
      documents: [],
      toolCalls: [],
      toolResult: null,
    };
  }

  const withMessages = (id: number, messages: MessageDto[]): ChatDetail => ({ ...detail(id), messages });
  const ASKED = [message(1, "user", "What is 2 + 2?", null), message(2, "assistant", "4", 1)];

  /** Chat 1 with a question and its answer, open. */
  function open(): ChatDetail {
    const shown = withMessages(1, ASKED);
    chats.set(1, shown);
    useApp.setState({ activeChatId: 1, detail: shown });
    return shown;
  }

  /** The app stores the message in chat `chatId` as `stored`, then fails before the reply starts. */
  function storeThenFail(chatId: number, stored: MessageDto[]) {
    ipcMock.sendMessage.mockImplementationOnce(async () => {
      chats.set(chatId, withMessages(chatId, stored));
      throw PINNED;
    });
  }

  it("counts as taken: the chat shows the message once, with the error and a way to ask for the reply", async () => {
    open();
    storeThenFail(1, [...ASKED, message(3, "user", "And 3 + 3?", 2)]);
    await expect(useApp.getState().send("And 3 + 3?")).resolves.toBe(true);
    const s = useApp.getState();
    expect(ipcMock.getChat).toHaveBeenCalledWith(1);
    expect(s.detail?.messages.map((m) => [m.id, m.text])).toEqual([
      [1, "What is 2 + 2?"],
      [2, "4"],
      [3, "And 3 + 3?"],
    ]);
    expect(s.error).toEqual(PINNED);
    expect(s.generation).toBeNull();
    // The chat's notice with Continue: its message is saved, the reply did not start.
    expect(s.stoppedTurns[1]).toEqual({
      code: NO_REPLY,
      message: "Your message was saved, but the reply did not start.",
      nextStep: "Choose Continue to ask for the reply again.",
      details: "",
    });
  });

  it("Continue then asks for the reply to that message, and stores nothing more", async () => {
    open();
    storeThenFail(1, [...ASKED, message(3, "user", "And 3 + 3?", 2)]);
    await useApp.getState().send("And 3 + 3?");
    // The reason is still there: the app refuses again, and the notice stays to try again.
    ipcMock.regenerate.mockRejectedValueOnce(PINNED);
    await useApp.getState().continueTurn(1);
    expect(ipcMock.regenerate).toHaveBeenCalledTimes(1);
    expect(ipcMock.regenerate.mock.calls[0]?.slice(0, 2)).toEqual([1, 3]);
    expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1);
    expect(useApp.getState().error).toEqual(PINNED);
    expect(useApp.getState().stoppedTurns[1]?.code).toBe(NO_REPLY);
    // Dealt with: the reply starts, and the notice goes.
    ipcMock.regenerate.mockImplementationOnce(async (_chat, _message, onEvent) => {
      onEvent({ type: "started", userMessageId: null });
    });
    await useApp.getState().continueTurn(1);
    expect(ipcMock.regenerate).toHaveBeenCalledTimes(2);
    expect(ipcMock.regenerate.mock.calls[1]?.slice(0, 2)).toEqual([1, 3]);
    expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1);
    expect(useApp.getState().stoppedTurns[1]).toBeUndefined();
    expect(useApp.getState().error).toBeNull();
  });

  it("a true refusal stays a refusal, and nothing is read into view", async () => {
    const shown = open();
    // The chat as the app has it: the same messages, read again.
    chats.set(1, withMessages(1, ASKED));
    ipcMock.sendMessage.mockRejectedValueOnce(NO_VISION);
    await expect(useApp.getState().send("And 3 + 3?")).resolves.toBe(false);
    expect(ipcMock.getChat).toHaveBeenCalledWith(1);
    expect(useApp.getState().detail).toBe(shown);
    expect(useApp.getState().error).toEqual(NO_VISION);
    expect(useApp.getState().stoppedTurns).toEqual({});
  });

  it("goes by the message's id, never its text", async () => {
    open();
    // The same words as a message already in the chat, refused: not stored.
    ipcMock.sendMessage.mockRejectedValueOnce(NO_VISION);
    await expect(useApp.getState().send("What is 2 + 2?")).resolves.toBe(false);
    // The same words, stored again on purpose, then the turn fails: stored.
    storeThenFail(1, [...ASKED, message(3, "user", "What is 2 + 2?", 2)]);
    await expect(useApp.getState().send("What is 2 + 2?")).resolves.toBe(true);
    expect(useApp.getState().detail?.messages.map((m) => m.id)).toEqual([1, 2, 3]);
  });

  it("counts an edit that was stored as taken, and shows the stored edit", async () => {
    open();
    // The edit is a second version of message 1: the chat shows its branch now.
    storeThenFail(1, [{ ...message(3, "user", "What is 3 + 3?", null), siblingIds: [1, 3] }]);
    await expect(useApp.getState().send("What is 3 + 3?", null)).resolves.toBe(true);
    expect(useApp.getState().detail?.messages.map((m) => [m.id, m.text])).toEqual([[3, "What is 3 + 3?"]]);
    expect(useApp.getState().error).toEqual(PINNED);
    await useApp.getState().continueTurn(1);
    expect(ipcMock.regenerate.mock.calls[0]?.slice(0, 2)).toEqual([1, 3]);
  });

  it("on the first message of a new chat: the chat is there with its message, and nothing is left for the first screen", async () => {
    useApp.setState({ activeChatId: null, detail: null, runtime: null, modelOptions: [] });
    editDraft(null, (d) => ({ ...d, text: "My first question" }));
    ipcMock.sendMessage.mockImplementationOnce(async () => {
      chats.set(9, withMessages(9, [message(1, "user", "My first question", null)]));
      throw PINNED;
    });
    await expect(useApp.getState().send("My first question")).resolves.toBe(true);
    const s = useApp.getState();
    expect(s.activeChatId).toBe(9);
    expect(s.detail?.chat.id).toBe(9);
    expect(s.detail?.messages.map((m) => m.text)).toEqual(["My first question"]);
    expect(s.error).toEqual(PINNED);
    expect(s.stoppedTurns[9]?.code).toBe(NO_REPLY);
    // The draft went to the new chat when it was made (the box empties it on `true`).
    expect(draftOf(null).text).toBe("");
    expect(draftOf(9).text).toBe("My first question");
  });

  it("answers false when the chat cannot be read again, and leaves everything as it is", async () => {
    const shown = open();
    ipcMock.sendMessage.mockImplementationOnce(async () => {
      chats.delete(1);
      throw PINNED;
    });
    await expect(useApp.getState().send("And 3 + 3?")).resolves.toBe(false);
    expect(useApp.getState().detail).toBe(shown);
    expect(useApp.getState().error).toEqual(PINNED);
    expect(useApp.getState().generation).toBeNull();
    expect(useApp.getState().stoppedTurns).toEqual({});
  });

  it("when another chat was opened meanwhile, leaves that chat's view alone and keeps the notice for its own chat", async () => {
    open();
    const other = detail(2);
    ipcMock.sendMessage.mockImplementationOnce(async () => {
      useApp.setState({ activeChatId: 2, detail: other });
      chats.set(1, withMessages(1, [...ASKED, message(3, "user", "And 3 + 3?", 2)]));
      throw PINNED;
    });
    await expect(useApp.getState().send("And 3 + 3?")).resolves.toBe(true);
    expect(useApp.getState().detail).toBe(other);
    expect(useApp.getState().stoppedTurns[1]?.code).toBe(NO_REPLY);
    expect(useApp.getState().stoppedTurns[2]).toBeUndefined();
  });

  it("a Regenerate the app refuses puts the chat's notice back, as a refused send does", async () => {
    open();
    useApp.setState({ stoppedTurns: { 1: NOTICE } });
    ipcMock.regenerate.mockRejectedValueOnce(NO_VISION);
    await useApp.getState().regenerate(2);
    expect(useApp.getState().stoppedTurns).toEqual({ 1: NOTICE });
    expect(useApp.getState().error).toEqual(NO_VISION);
  });
});
