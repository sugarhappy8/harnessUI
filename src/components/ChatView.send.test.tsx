// [0.3.0 F3] The chat with its real message box and its real messages, against the app's
// answers: a message the app refuses stays in the box (and an edit in its edit box) with the
// reason in the error line above, and a Stop the app could not do says so.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ChatDetail, ErrorInfo, MessageDto, RuntimeStatus, TurnStreamEvent } from "../lib/types";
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
    expect(box().placeholder).toBe("b.gguf is not loaded. Choose Load at the top.");
    expect(sendButton().disabled).toBe(true);
    cleanup();
    // The chat's own model is still loading: what it reads is not known yet.
    show(chat(3, `local:${A}`), { ...ready(A, { vision: false }), state: "starting" });
    attach();
    expect(screen.queryByText(REASON)).toBeNull();
    expect(box().placeholder).toBe("The model is still loading…");
    expect(sendButton().disabled).toBe(true);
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
