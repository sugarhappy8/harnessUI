// [0.3.0 F3] The chat with its real message box and its real messages, against the app's
// answers: a message the app refuses stays in the box (and an edit in its edit box) with the
// reason in the error line above, and a Stop the app could not do says so.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { render } from "../lib/testing/renderWithUi";
import type { ApprovalRequest, ChatDetail, ErrorInfo, MessageDto, RuntimeStatus, TurnStreamEvent } from "../lib/types";
import { CHAT_WORDS } from "../lib/words";
import { RUN } from "./studio/fixtures/models";

type OnEvent = (e: TurnStreamEvent) => void;

const fixtures = vi.hoisted(() => ({ details: new Map<number, unknown>() }));

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listChats: vi.fn(async () => [] as unknown[]),
  getChat: vi.fn(async (chatId: number) => fixtures.details.get(chatId)),
  /** The next chat the app makes has id 9. */
  createChat: vi.fn(async (modelRef: string | null) => {
    const made = {
      chat: { id: 9, title: "New chat", modelRef, systemPrompt: null, leafMessageId: null, thinking: true },
      messages: [],
      summary: null,
    };
    fixtures.details.set(9, made);
    return made.chat;
  }),
  getAttachment: vi.fn(async (id: number) => `data:image/png;base64,${id}`),
  sendMessage: vi.fn<(opts: { chatId: number; text: string }, onEvent: OnEvent) => Promise<void>>(),
  regenerate: vi.fn<(chatId: number, messageId: number, onEvent: OnEvent) => Promise<void>>(async () => undefined),
  stopGeneration: vi.fn<(chatId?: number | null) => Promise<void>>(async () => undefined),
  searchMentions: vi.fn(async () => ({ hits: [], indexing: false, files: 0, folders: 0 })),
  resolveMentions: vi.fn(async () => []),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));
vi.mock("./ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./RuntimeIndicator", () => ({ RuntimeIndicator: () => null }));
vi.mock("./ToolsPanel", () => ({ ToolsPanel: () => null }));
vi.mock("./AllowAllButton", () => ({ ApprovalModeMenu: () => null, ApprovalHint: () => null }));
vi.mock("./SystemPromptDialog", () => ({ SystemPromptDialog: () => null }));
vi.mock("./UsageLine", () => ({ UsageLine: () => null }));
vi.mock("./context/PinMessageButton", () => ({ PinMessageButton: () => null }));
// Studio's backend, for its *Send to chat*.
vi.mock("./studio/api");
// The chip is left out; the box's placeholder and how a name is shown are the real ones.
vi.mock("./FolderChip", async (original) => ({
  ...(await original<typeof import("./FolderChip")>()),
  FolderChip: () => null,
}));

// jsdom does not scroll.
Element.prototype.scrollTo = () => undefined;

const { useApp } = await import("../store/app");
const { useDrafts } = await import("../store/drafts");
const { useStudio } = await import("../store/studio");
const studioApi = await import("./studio/api");
const { ChatView } = await import("./ChatView");
const { INPUT_DELAY_MS } = await import("../lib/useInputDelay");
const INITIAL_STUDIO = useStudio.getState();

function message(id: number, role: "user" | "assistant", text: string): MessageDto {
  return {
    id,
    parentId: id > 1 ? id - 1 : null,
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

function chat(id: number, modelRef: string | null, messages: MessageDto[] = []): ChatDetail {
  return {
    chat: {
      id,
      title: `Chat ${id}`,
      modelRef,
      systemPrompt: null,
      leafMessageId: null,
      createdAt: 0,
      updatedAt: 0,
      thinking: true,
      workingFolder: null,
    },
    messages,
    summary: null,
  };
}

const A = "/models/a.gguf";

/** The runtime with the model at `path` ready. */
function ready(path: string, over: Partial<RuntimeStatus> = {}): RuntimeStatus {
  return {
    state: "ready",
    backend: null,
    device: null,
    modelPath: path,
    modelName: path.split("/").pop() ?? null,
    progress: null,
    stage: null,
    nCtx: 4_096,
    supportsTools: true,
    preserveReasoning: false,
    thinking: false,
    speedTps: null,
    slow: false,
    vision: true,
    offloadedLayers: null,
    totalLayers: null,
    error: null,
    loadStage: null,
    adjustments: [],
    ctxSource: null,
    settingsChanged: false,
    reloadWaiting: false,
    unloadedPath: null,
    placement: null,
    ...over,
  };
}

const DIFFERENT_MODEL: ErrorInfo = {
  code: "model_not_loaded",
  message: "A different model is loaded right now.",
  nextStep: "Pick this chat's model again from the list at the top to load it.",
  details: "",
};

/** Shows `open` (null: no chat open), with the runtime as given. */
function show(open: ChatDetail | null, runtime: RuntimeStatus | null = ready(A)) {
  if (open) fixtures.details.set(open.chat.id, open);
  useApp.setState({
    chats: [],
    activeChatId: open?.chat.id ?? null,
    detail: open,
    runtime,
    generation: null,
    runningTurn: null,
    turnNotes: null,
    stoppedTurns: {},
    error: null,
    approvals: [],
  });
  return render(<ChatView />);
}

const box = () => screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
const type = (value: string) => fireEvent.change(box(), { target: { value } });

/** The app takes the message, writes a reply and ends the turn. */
function taken(_opts: unknown, onEvent: OnEvent): Promise<void> {
  onEvent({ type: "started", userMessageId: 9 });
  onEvent({ type: "finished", status: "complete", message: null });
  return Promise.resolve();
}

beforeEach(() => {
  vi.clearAllMocks();
  fixtures.details.clear();
  ipcMock.sendMessage.mockImplementation(taken);
  ipcMock.regenerate.mockImplementation(async () => undefined);
  ipcMock.getChat.mockImplementation(async (chatId: number) => fixtures.details.get(chatId));
  ipcMock.stopGeneration.mockImplementation(async () => undefined);
});
afterEach(() => {
  cleanup();
  // What is written in the box is kept for its chat while the app runs.
  useDrafts.setState({ byChat: {} });
  useStudio.setState(INITIAL_STUDIO, true);
});

describe("a message the app refuses", () => {
  it("stays in the box, with the reason in the error line", async () => {
    ipcMock.sendMessage.mockRejectedValue(DIFFERENT_MODEL);
    show(chat(1, `local:${A}`));
    type("A long question that took a while to write");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("alert").textContent).toContain("A different model is loaded right now.");
    expect(box().value).toBe("A long question that took a while to write");
    // Once the reason is dealt with, the same message goes.
    ipcMock.sendMessage.mockImplementation(taken);
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(2));
    expect(ipcMock.sendMessage.mock.calls[1]?.[0]).toMatchObject({
      chatId: 1,
      text: "A long question that took a while to write",
    });
    expect(box().value).toBe("");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps an edit in its edit box, with the reason in the error line", async () => {
    ipcMock.sendMessage.mockRejectedValue(DIFFERENT_MODEL);
    show(chat(1, `local:${A}`, [message(1, "user", "What is 2 + 2?"), message(2, "assistant", "4")]));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    });
    const edit = screen.getByRole("textbox", { name: "Edit message" });
    fireEvent.change(edit, { target: { value: "What is 3 + 3?" } });
    await act(async () => {
      // The edit box's own Send (the message box has one too).
      fireEvent.click(within(edit.closest("form")!).getByRole("button", { name: "Send" }));
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
    expect(ipcMock.sendMessage.mock.calls[0]?.[0]).toMatchObject({ chatId: 1, text: "What is 3 + 3?", parentId: null });
    expect(screen.getByRole("alert").textContent).toContain("A different model is loaded right now.");
    expect((screen.getByRole("textbox", { name: "Edit message" }) as HTMLTextAreaElement).value).toBe("What is 3 + 3?");
  });
});

// [0.3.0 F3 fix round 1] The app checks a message, stores it, and only then gets the turn
// ready. A failure there (pinned text that does not fit) comes back before the reply starts,
// like a refusal, with the message already in the chat. The box kept the text, the stored
// message was not on screen, and the next Send stored it a second time.
describe("a message the app kept although the reply could not start", () => {
  const PINNED: ErrorInfo = {
    code: "pinned_do_not_fit",
    message: "The pinned text does not fit in what the model can remember.",
    nextStep: "Unpin something, or give the model more memory in Model settings.",
    details: "",
  };
  const SAVED = "Your message was saved, but the reply did not start.";
  const ASKED = [message(1, "user", "What is 2 + 2?"), message(2, "assistant", "4")];

  /** The app stores the message as `stored` in chat `chatId`, then fails before the reply starts. */
  function storeThenFail(chatId: number, modelRef: string | null, stored: MessageDto[]) {
    ipcMock.sendMessage.mockImplementationOnce(async () => {
      fixtures.details.set(chatId, chat(chatId, modelRef, stored));
      throw PINNED;
    });
  }

  /** Lets Continue's input delay pass. */
  async function settle() {
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, INPUT_DELAY_MS + 50));
    });
  }

  it("empties the box, shows the message once with the error, and Continue asks for the reply without sending again", async () => {
    show(chat(1, "remote:1:m", ASKED));
    storeThenFail(1, "remote:1:m", [...ASKED, message(3, "user", "And what is 3 + 3?")]);
    type("And what is 3 + 3?");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(screen.getAllByText("And what is 3 + 3?")).toHaveLength(1));
    expect(box().value).toBe("");
    expect(screen.getByRole("alert").textContent).toContain("The pinned text does not fit");
    // The chat says what happened to the message, and offers the way on.
    expect(screen.getByRole("status").textContent).toContain(SAVED);
    expect(screen.getByRole("status").textContent).toContain("Choose Continue to ask for the reply again.");
    // Nothing is left to send a second time.
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1);

    // Continue asks for the reply to the stored message; the app refuses again (the reason is
    // still there): no third message, and Continue is still offered.
    ipcMock.regenerate.mockRejectedValueOnce(PINNED);
    await settle();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    });
    expect(ipcMock.regenerate).toHaveBeenCalledTimes(1);
    expect(ipcMock.regenerate.mock.calls[0]?.slice(0, 2)).toEqual([1, 3]);
    expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1);
    expect(screen.getAllByText("And what is 3 + 3?")).toHaveLength(1);
    expect(screen.getByRole("status").textContent).toContain(SAVED);

    // The reason is dealt with: the reply is written, and the notice goes.
    ipcMock.regenerate.mockImplementationOnce(async (_chat, _message, onEvent) => {
      onEvent({ type: "started", userMessageId: null });
      fixtures.details.set(
        1,
        chat(1, "remote:1:m", [...ASKED, message(3, "user", "And what is 3 + 3?"), message(4, "assistant", "6")]),
      );
      onEvent({ type: "finished", status: "complete", message: null });
    });
    await settle();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    });
    await waitFor(() => expect(screen.getByText("6")).toBeTruthy());
    expect(ipcMock.regenerate.mock.calls[1]?.slice(0, 2)).toEqual([1, 3]);
    expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(SAVED)).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("on the first message of a new chat: the chat is open with its message, and no box keeps the text", async () => {
    show(null);
    ipcMock.sendMessage.mockImplementationOnce(async (opts) => {
      fixtures.details.set(opts.chatId, chat(opts.chatId, `local:${A}`, [message(1, "user", "My very first question")]));
      throw PINNED;
    });
    type("My very first question");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(screen.getAllByText("My very first question")).toHaveLength(1));
    expect(useApp.getState().activeChatId).toBe(9);
    expect(box().value).toBe("");
    expect(screen.getByRole("alert").textContent).toContain("The pinned text does not fit");
    expect(screen.getByRole("status").textContent).toContain(SAVED);
    expect(screen.getByRole("button", { name: "Continue" })).toBeTruthy();
    // Nothing was left behind for the first screen.
    await act(async () => {
      await useApp.getState().openChat(null);
    });
    expect(box().value).toBe("");
  });

  it("closes the edit box and shows the stored edit when it was an edit", async () => {
    show(chat(1, "remote:1:m", ASKED));
    // The edit is stored as a second version of the first message; the chat shows it now.
    storeThenFail(1, "remote:1:m", [{ ...message(3, "user", "What is 3 + 3?"), parentId: null, siblingIds: [1, 3] }]);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    });
    const edit = screen.getByRole("textbox", { name: "Edit message" });
    fireEvent.change(edit, { target: { value: "What is 3 + 3?" } });
    await act(async () => {
      fireEvent.click(within(edit.closest("form")!).getByRole("button", { name: "Send" }));
    });
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Edit message" })).toBeNull());
    expect(screen.getAllByText("What is 3 + 3?")).toHaveLength(1);
    expect(screen.queryByText("What is 2 + 2?")).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("The pinned text does not fit");
    expect(screen.getByRole("status").textContent).toContain(SAVED);
    expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1);
  });

  it("keeps the message in the box when the chat cannot be read again", async () => {
    show(chat(1, "remote:1:m", ASKED));
    ipcMock.sendMessage.mockImplementationOnce(async () => {
      ipcMock.getChat.mockRejectedValueOnce(new Error("the chat could not be read"));
      throw PINNED;
    });
    type("And what is 3 + 3?");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("The pinned text does not fit"));
    expect(box().value).toBe("And what is 3 + 3?");
    expect(screen.queryByText(SAVED)).toBeNull();
  });
});

describe("a Continue the app refuses", () => {
  it("leaves the notice and its Continue, with the reason in the error line", async () => {
    const stepLimit: ErrorInfo = {
      code: "stepCap",
      message: "The model reached the step limit for one turn.",
      nextStep: "Choose Continue to let it carry on.",
      details: "",
    };
    ipcMock.sendMessage.mockRejectedValue(DIFFERENT_MODEL);
    show(chat(1, `local:${A}`, [message(1, "user", "Install it"), message(2, "assistant", "Working on it")]));
    act(() => useApp.setState({ stoppedTurns: { 1: stepLimit } }));
    // Continue ignores clicks for a moment after it appears.
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, INPUT_DELAY_MS + 50));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("alert").textContent).toContain("A different model is loaded right now.");
    expect(screen.getByRole("status").textContent).toContain("The model reached the step limit for one turn.");
    expect(screen.getByRole("button", { name: "Continue" })).toBeTruthy();
  });
});

describe("a Stop the app could not do", () => {
  it("shows the error", async () => {
    const failed: ErrorInfo = {
      code: "unexpected",
      message: "The reply could not be stopped.",
      nextStep: "Try again.",
      details: "",
    };
    ipcMock.stopGeneration.mockRejectedValue(failed);
    // The reply never ends by itself.
    ipcMock.sendMessage.mockImplementation((_opts, onEvent) => {
      onEvent({ type: "started", userMessageId: 9 });
      return new Promise<void>(() => undefined);
    });
    show(chat(1, "remote:1:m"));
    type("hi");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await act(async () => {
      fireEvent.click(await screen.findByRole("button", { name: "Stop" }));
    });
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
    expect(screen.getByRole("alert").textContent).toContain("The reply could not be stopped.");
    // The reply goes on, so Stop is still there.
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
  });
});

// [0.3.0 F3] A local model loaded without its picture file reads no pictures (the runtime's
// `vision`). The chat says so under an attached picture and turns Send off, instead of letting
// the app refuse the message after it was sent.
describe("a picture attached for a model that can't read pictures", () => {
  const REASON = "This model can't read pictures";
  const B = "/models/b.gguf";
  const picture = { mime: "image/png", fileName: "screenshot.png", data: "iVBORw0KGgoShot" };
  const attach = () =>
    act(() => {
      window.dispatchEvent(new CustomEvent("app:compose-images", { detail: [picture] }));
    });
  const sendButton = () => screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;

  it("says so under the picture and turns Send off; the app is not asked", async () => {
    show(chat(1, `local:${A}`), ready(A, { vision: false }));
    type("What is in this picture?");
    attach();
    expect(screen.getByRole("img", { name: "screenshot.png" })).toBeTruthy();
    expect(screen.getByText(REASON)).toBeTruthy();
    expect(sendButton().disabled).toBe(true);
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    // Without the picture, the message goes.
    fireEvent.click(screen.getByRole("button", { name: "Remove screenshot.png" }));
    expect(screen.queryByText(REASON)).toBeNull();
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
  });

  it("says so with no chat open too: the new chat would use the loaded model", () => {
    show(null, ready(A, { vision: false }));
    attach();
    expect(screen.getByText(REASON)).toBeTruthy();
    expect(sendButton().disabled).toBe(true);
  });

  it("says nothing for a model that reads pictures, or one on an endpoint", () => {
    show(chat(1, `local:${A}`), ready(A, { vision: true }));
    attach();
    expect(screen.queryByText(REASON)).toBeNull();
    expect(sendButton().disabled).toBe(false);
    cleanup();
    // The loaded local model reads none, but this chat's model is not that one.
    show(chat(2, "remote:1:m"), ready(A, { vision: false }));
    attach();
    expect(screen.queryByText(REASON)).toBeNull();
    expect(sendButton().disabled).toBe(false);
  });

  it("gives way to a model that is not loaded or still loading: one reason at a time", () => {
    // Another model is loaded, without its picture file.
    show(chat(1, `local:${B}`), ready(A, { vision: false }));
    attach();
    expect(screen.queryByText(REASON)).toBeNull();
    // B3: retargeted to Load a model to continue.
    expect(box().placeholder).toBe("Load a model to continue.");
    expect(sendButton().disabled).toBe(true);
    cleanup();
    // The chat's own model is still loading: what it reads is not known yet.
    show(chat(3, `local:${A}`), { ...ready(A, { vision: false }), state: "starting" });
    attach();
    expect(screen.queryByText(REASON)).toBeNull();
    expect(box().placeholder).toBe("The model is still loading…");
    // [0.4.0 A3] Send is on while the model loads: the message waits, and is checked again
    // against what the model reads when it is ready.
    expect(sendButton().disabled).toBe(false);
  });
});

// [0.3.0 F3] Each chat has its own message box contents. The first screen (no chat open) has
// its own too, for the chat that is made next: the first Send, New chat, a model picked and
// Studio's Send to chat each make that chat, and what was written goes with it.
describe("what is written in the message box", () => {
  const picture = { mime: "image/png", fileName: "lighthouse-1.png", data: "iVBORw0KGgoStudio" };

  it("stays with its chat: another chat's box is empty, and it is there again on the way back", async () => {
    fixtures.details.set(2, chat(2, "remote:1:m"));
    show(chat(1, "remote:1:m"));
    type("Half a question for chat 1");
    await act(async () => {
      await useApp.getState().openChat(2);
    });
    expect(box().value).toBe("");
    type("And one for chat 2");
    await act(async () => {
      await useApp.getState().openChat(1);
    });
    expect(box().value).toBe("Half a question for chat 1");
    await act(async () => {
      await useApp.getState().openChat(2);
    });
    expect(box().value).toBe("And one for chat 2");
  });

  it("on the first screen stays in the new chat's box when the app refuses the first message", async () => {
    ipcMock.sendMessage.mockRejectedValue(DIFFERENT_MODEL);
    show(null);
    type("My very first question");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
    // The chat was made for the message and is open now.
    expect(useApp.getState().activeChatId).toBe(9);
    expect(screen.getByRole("alert").textContent).toContain("A different model is loaded right now.");
    expect(box().value).toBe("My very first question");
    // Sent again, the app takes it: the box empties.
    ipcMock.sendMessage.mockImplementation(taken);
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(2));
    expect(ipcMock.sendMessage.mock.calls[1]?.[0]).toMatchObject({ chatId: 9, text: "My very first question" });
    expect(box().value).toBe("");
    // Nothing is left over for the first screen either.
    await act(async () => {
      await useApp.getState().openChat(null);
    });
    expect(box().value).toBe("");
  });

  it("on the first screen goes into the chat that New chat makes", async () => {
    show(null);
    type("Written before any chat was open");
    await act(async () => {
      await useApp.getState().newChat();
    });
    expect(useApp.getState().activeChatId).toBe(9);
    expect(box().value).toBe("Written before any chat was open");
  });

  it("on the first screen is joined by the picture Studio sends to the chat it makes", async () => {
    vi.mocked(studioApi.studioOutputForChat).mockResolvedValue(picture);
    show(null);
    type("What do you see in this one?");
    await act(() => useStudio.getState().sendToChat(RUN.outputs[0]!));
    expect(useApp.getState().activeChatId).toBe(9);
    expect(box().value).toBe("What do you see in this one?");
    expect(screen.getByRole("img", { name: "lighthouse-1.png" })).toBeTruthy();
    // Both are in the new chat's box, not left behind on the first screen.
    await act(async () => {
      await useApp.getState().openChat(null);
    });
    expect(box().value).toBe("");
    expect(screen.queryByRole("img", { name: "lighthouse-1.png" })).toBeNull();
  });
});

// [WW2, R1-4] Regenerate writes a new reply in place of the newest one, which stays on screen
// until the first step of the new one is stored. The new one read as a second step of the old
// reply: close under it, with no line of its own. It is a reply of its own, so it has its own
// line and the turns' gap, until a step of it is stored; then its next steps follow that one.
describe("a reply written again", () => {
  const lines = () => [...document.querySelectorAll<HTMLElement>("[data-reply-author]")];
  /** The block of the reply being written: the one that holds `text`. */
  const liveBlock = (text: string) => screen.getByText(text).closest(".enter-fade") as HTMLElement;

  it("has its own line and the turns' gap under the reply it replaces, and its later steps follow it", async () => {
    const old: MessageDto = { ...message(2, "assistant", "The old answer."), modelRef: `local:${A}` };
    show(chat(1, `local:${A}`, [message(1, "user", "Why is the sky blue?"), old]));
    let send: OnEvent = () => undefined;
    ipcMock.regenerate.mockImplementation((_chat, _message, onEvent) => {
      send = onEvent;
      return new Promise<void>(() => undefined);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Regenerate" }));
    });
    await act(async () => {
      send({ type: "started", userMessageId: null });
      send({ type: "content", text: "Light scatters." });
    });
    // The old reply's line, and the new reply's own.
    expect(lines()).toHaveLength(2);
    expect(liveBlock("Light scatters.").firstElementChild).toBe(lines()[1]);
    expect(liveBlock("Light scatters.").classList.contains("-mt-4.5")).toBe(false);

    // Its first step is stored (a tool call): the chat shows the new reply in place of the old.
    const step: MessageDto = {
      ...message(3, "assistant", "Light scatters."),
      parentId: 1,
      modelRef: `local:${A}`,
      toolCalls: [{ id: "c1", name: "read_file", arguments: {}, recovered: false }],
    };
    fixtures.details.set(1, chat(1, `local:${A}`, [message(1, "user", "Why is the sky blue?"), step]));
    await act(async () => {
      send({ type: "messageSaved", messageId: 3, role: "assistant" });
    });
    await act(async () => {
      send({ type: "content", text: "Blue the most." });
    });
    // Its next step goes on under the stored one's line, closely, as any reply of several steps.
    expect(screen.queryByText("The old answer.")).toBeNull();
    expect(lines()).toHaveLength(1);
    expect(liveBlock("Blue the most.").classList.contains("-mt-4.5")).toBe(true);
  });

  it("after a send, has its own line while the chat still ends with the last reply", async () => {
    const last: MessageDto = { ...message(2, "assistant", "Hello."), modelRef: `local:${A}` };
    show(chat(1, `local:${A}`, [message(1, "user", "Hi"), last]));
    let send: OnEvent = () => undefined;
    ipcMock.sendMessage.mockImplementation((_opts, onEvent) => {
      send = onEvent;
      return new Promise<void>(() => undefined);
    });
    type("And then?");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    // Before the app has stored the message, the chat still ends with the last reply.
    await act(async () => {
      send({ type: "content", text: "Then this." });
    });
    expect(lines()).toHaveLength(2);
    expect(liveBlock("Then this.").firstElementChild).toBe(lines()[1]);
  });
});

// WW2 R2-19: Regenerate, Send and Stop each take themselves away (another button takes the
// place, or none while the reply is written), and the keyboard's place fell to the page. The
// message box takes it.
describe("the focus after Regenerate, Send and Stop (WW2 R2-19)", () => {
  /** Focuses `button` as the keyboard would, then presses it. */
  async function press(button: HTMLElement) {
    button.focus();
    expect(document.activeElement).toBe(button);
    await act(async () => {
      fireEvent.click(button);
    });
  }
  /** The reply never ends by itself. */
  function endless(_opts: unknown, onEvent: OnEvent) {
    onEvent({ type: "started", userMessageId: 9 });
    return new Promise<void>(() => undefined);
  }

  it("goes to the message box after Regenerate", async () => {
    ipcMock.regenerate.mockImplementation(() => new Promise<void>(() => undefined));
    show(chat(1, `local:${A}`, [message(1, "user", "Why?"), message(2, "assistant", "Because.")]));
    await press(screen.getByRole("button", { name: "Regenerate" }));
    expect(ipcMock.regenerate).toHaveBeenCalled();
    expect(document.activeElement).toBe(box());
  });

  // Task WW4 (P-4): the edited row moved the focus from its own effect, once the app took the
  // edit; by then the row may have left the list (the chat shows the edit's branch), and the
  // focus fell to the page.
  it("goes to the message box after an Edit and resend the app took, though the edited row left the list (Task WW4, P-4)", async () => {
    show(chat(1, `local:${A}`, [message(1, "user", "What is 2 + 2?"), message(2, "assistant", "4")]));
    // The app stores the edit as another version of the first message, and the chat read again
    // shows that version's branch, without the row that was edited.
    ipcMock.sendMessage.mockImplementation((_opts, onEvent) => {
      fixtures.details.set(
        1,
        chat(1, `local:${A}`, [{ ...message(3, "user", "What is 3 + 3?"), parentId: null, siblingIds: [1, 3] }]),
      );
      onEvent({ type: "started", userMessageId: 3 });
      return new Promise<void>(() => undefined);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    });
    const edit = screen.getByRole("textbox", { name: "Edit message" });
    expect(document.activeElement).toBe(edit);
    fireEvent.change(edit, { target: { value: "What is 3 + 3?" } });
    await act(async () => {
      fireEvent.click(within(edit.closest("form")!).getByRole("button", { name: "Send" }));
    });
    await waitFor(() => expect(screen.queryByText("What is 2 + 2?")).toBeNull());
    screen.getByText("What is 3 + 3?");
    expect(document.activeElement).toBe(box());
  });

  it("goes to the message box after Send, and after Stop", async () => {
    ipcMock.sendMessage.mockImplementation(endless);
    show(chat(1, `local:${A}`));
    type("hi");
    await press(screen.getByRole("button", { name: "Send" }));
    expect(ipcMock.sendMessage).toHaveBeenCalled();
    expect(document.activeElement).toBe(box());
    await press(await screen.findByRole("button", { name: "Stop" }));
    expect(ipcMock.stopGeneration).toHaveBeenCalledWith(1);
    expect(document.activeElement).toBe(box());
  });
});

// WW2 R2-18: a card that asks for an answer sat inside the reply's live region, which says
// nothing while the reply is written (aria-busy), so a screen reader never heard that the
// reply waited. A polite status outside it says so, and moves nobody's focus.
describe("a reply that waits for an approval (WW2 R2-18)", () => {
  function approval(id: string, chatId: number): ApprovalRequest {
    return {
      id,
      chatId,
      callId: `call-${id}`,
      server: "terminal",
      tool: "run_command",
      summary: "Run a command",
      preview: "rm -rf build",
      card: "grantable",
      reason: "normal",
    } as ApprovalRequest;
  }
  const status = () => document.querySelector<HTMLElement>("[data-approval-status]");

  it("is said in a polite status outside the reply being written, there before the card comes", async () => {
    ipcMock.sendMessage.mockImplementation((_opts, onEvent) => {
      onEvent({ type: "started", userMessageId: 9 });
      return new Promise<void>(() => undefined);
    });
    show(chat(1, `local:${A}`));
    type("Clean the build");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    // Mounted and quiet before anything waits, so what it says next is heard.
    expect(status()).not.toBeNull();
    expect(status()!.getAttribute("aria-live")).toBe("polite");
    expect(status()!.textContent).toBe("");
    // [0.5.0 A5] The reply is being written (Stop is offered), and nothing marks the chat busy any
    // more: the messages are not a live region, so there is none for the status to stand outside.
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
    expect(document.querySelector("[aria-busy='true']")).toBeNull();
    const typing = box();
    typing.focus();
    act(() => useApp.setState({ approvals: [approval("a1", 1)] }));
    expect(status()!.textContent).toBe(CHAT_WORDS.approvalsWaiting(1, "Run a command"));
    expect(status()!.closest("[aria-busy='true']")).toBeNull();
    expect(status()!.closest("[data-chat-scroller]")).toBeNull();
    expect(status()!.className.split(" ")).toContain("sr-only");
    // Whoever was typing goes on typing.
    expect(document.activeElement).toBe(typing);
    act(() => useApp.setState({ approvals: [approval("a1", 1), approval("a2", 1)] }));
    expect(status()!.textContent).toBe(CHAT_WORDS.approvalsWaiting(2, "Run a command"));
    act(() => useApp.setState({ approvals: [] }));
    expect(status()!.textContent).toBe("");
  });

  it("says nothing of another chat's card", () => {
    show(chat(1, `local:${A}`));
    act(() => useApp.setState({ approvals: [approval("a1", 2)] }));
    expect(status()!.textContent).toBe("");
  });

  // Task WW4 (P-8): it said a reply waited, not what waited.
  it("names what waits, from the card's own title, and the newest card's when several wait (Task WW4, P-8)", () => {
    show(chat(1, `local:${A}`));
    const write = { ...approval("a2", 1), tool: "write_file", summary: "Write notes.md" } as ApprovalRequest;
    act(() => useApp.setState({ approvals: [approval("a1", 1)] }));
    expect(status()!.textContent).toBe(
      "The reply is waiting for your approval: “Run a command”. The question is at the end of the chat.",
    );
    act(() => useApp.setState({ approvals: [approval("a1", 1), write] }));
    expect(status()!.textContent).toBe(
      "The reply is waiting for 2 approvals. The newest is “Write notes.md”. The questions are at the end of the chat.",
    );
    // Another chat's card is not this chat's newest.
    act(() => useApp.setState({ approvals: [approval("a1", 1), approval("b1", 2)] }));
    expect(status()!.textContent).toBe(
      "The reply is waiting for your approval: “Run a command”. The question is at the end of the chat.",
    );
  });
});

// [0.5.0 A5] The chat's hidden status line through a real send and a real Regenerate: the message
// box, the store, and the chat as the app stores it. The store clears the reply it shows only after
// it has read the chat again, so the line says how the reply that just ended did end, and never what
// the chat held a moment before (its older reply, which "finished", for one that was stopped).
describe("how a reply sent from this chat ended (0.5.0 A5)", () => {
  const line = () => document.querySelector<HTMLElement>("[data-chat-status]")!;
  const ASKED = [message(1, "user", "What is 2 + 2?"), message(2, "assistant", "4")];
  const REFUSED: ErrorInfo = {
    code: "unauthorized",
    message: "The key was refused.",
    nextStep: "Check the API key in Settings → Endpoints, then regenerate.",
    details: "",
  };
  /** Everything the line said from now on, one entry for each change a screen reader would hear. */
  function listen() {
    const heard: string[] = [];
    new MutationObserver(() => heard.push(line().textContent ?? "")).observe(line(), {
      childList: true,
      characterData: true,
      subtree: true,
    });
    return heard;
  }
  /** A reply is written for a moment; then the app has stored `chatAfter` and ends the turn as `status`. */
  async function writing(chatAfter: ChatDetail, status: string, onEvent: OnEvent) {
    onEvent({ type: "started", userMessageId: 3 });
    await new Promise((resolve) => setTimeout(resolve, 0));
    fixtures.details.set(1, chatAfter);
    onEvent({ type: "finished", status, message: null });
  }
  const stopped: MessageDto = { ...message(4, "assistant", "It is the"), status: "stopped" };
  const failed: MessageDto = { ...message(4, "assistant", ""), status: "error", error: REFUSED };

  async function sendsAfter(reply: MessageDto, status: string) {
    const after = chat(1, `local:${A}`, [...ASKED, message(3, "user", "And 3 + 3?"), reply]);
    ipcMock.sendMessage.mockImplementation((_opts, onEvent) => writing(after, status, onEvent));
    show(chat(1, `local:${A}`, ASKED));
    const heard = listen();
    type("And 3 + 3?");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    return heard;
  }

  it("says that it stopped, and not that it finished, though the chat held a finished reply before", async () => {
    const heard = await sendsAfter(stopped, "stopped");
    await waitFor(() => expect(line().textContent).toBe("Reply stopped."));
    expect(heard).toEqual(["Reply stopped."]);
  });

  it("says its error, from the reply as the app stored it", async () => {
    const heard = await sendsAfter(failed, "error");
    await waitFor(() => expect(line().textContent).toBe("Error: The key was refused."));
    expect(heard).toEqual(["Error: The key was refused."]);
  });

  it("says that it finished, once", async () => {
    const heard = await sendsAfter(message(4, "assistant", "6"), "complete");
    await waitFor(() => expect(line().textContent).toBe("Reply finished."));
    expect(heard).toEqual(["Reply finished."]);
    // Nothing else the chat does says it again.
    await act(async () => {
      await useApp.getState().refreshChats();
    });
    expect(heard).toEqual(["Reply finished."]);
  });

  it("says how a reply written again ended, from the chat as the app stored it", async () => {
    const after = chat(1, `local:${A}`, [message(1, "user", "What is 2 + 2?"), { ...stopped, id: 2, parentId: 1 }]);
    ipcMock.regenerate.mockImplementation((_chat, _message, onEvent) => writing(after, "stopped", onEvent));
    show(chat(1, `local:${A}`, ASKED));
    const heard = listen();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Regenerate" }));
    });
    await waitFor(() => expect(line().textContent).toBe("Reply stopped."));
    expect(heard).toEqual(["Reply stopped."]);
  });
});

describe("B9.1: waiting tool cards while an approval card is open", () => {
  it("hides a direct tool card while its approval card is open, but keeps run_subagent visible as Waiting for you", async () => {
    let emit: OnEvent | null = null;
    ipcMock.sendMessage.mockImplementation((_opts, onEvent) => {
      emit = onEvent;
      onEvent({ type: "started", userMessageId: 11 });
      return new Promise<void>(() => undefined);
    });
    show(chat(1, `local:${A}`));
    type("Check the notes");
    await act(async () => {
      fireEvent.keyDown(box(), { key: "Enter" });
    });
    await act(async () => {
      emit!({ type: "toolStarted", callId: "c-direct", name: "read_file", arguments: { path: "/w/a.txt" }, recovered: false });
      emit!({ type: "toolStarted", callId: "c-helper", name: "run_subagent", arguments: { task: "Read notes" }, recovered: false });
      emit!({ type: "toolProgress", callId: "c-helper", text: "read_file /w/notes.txt\n" });
      useApp.setState({
        approvals: [
          {
            id: "ap-1",
            chatId: 1,
            callId: "c-direct",
            server: "files",
            tool: "read_file",
            summary: "Read /w/a.txt",
            preview: "/w/a.txt",
            card: "grantable",
            reason: "normal",
          } as ApprovalRequest,
          {
            id: "ap-2",
            chatId: 1,
            callId: "c-helper",
            server: "files",
            tool: "read_file",
            summary: "Subagent: Read /w/notes.txt",
            preview: "/w/notes.txt",
            card: "grantable",
            reason: "normal",
          } as ApprovalRequest,
        ],
      });
    });
    // Direct tool call card is hidden while its approval card is open.
    expect(document.querySelector('[title*="(read_file)"]')).toBeNull();
    // Helper card stays visible with "Waiting for you" and its live progress line.
    const helperTitle = document.querySelector('[title*="(run_subagent)"]');
    expect(helperTitle).not.toBeNull();
    const helperCard = helperTitle!.closest("button")!.parentElement!;
    expect(helperCard.textContent).toContain("Waiting for you");
    expect(helperCard.textContent).toContain("read_file /w/notes.txt");
  });
});

