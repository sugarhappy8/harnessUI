// [0.4.0 A3] The chat with its real message box while the model loads: Send is on, the message
// waits and goes out once the model is ready; a load that fails sends nothing.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen } from "@testing-library/react";
import { render } from "../lib/testing/renderWithUi";
import type { ChatDetail, RuntimeStatus, TurnStreamEvent } from "../lib/types";
import { COMPOSER_WORDS } from "../lib/words";

type OnEvent = (e: TurnStreamEvent) => void;

const fixtures = vi.hoisted(() => ({ details: new Map<number, unknown>() }));

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listChats: vi.fn(async () => [] as unknown[]),
  getChat: vi.fn(async (chatId: number) => fixtures.details.get(chatId)),
  createChat: vi.fn(async (modelRef: string | null) => {
    const made = {
      chat: { id: 9, title: "New chat", modelRef, systemPrompt: null, leafMessageId: null, thinking: true },
      messages: [],
      summary: null,
    };
    fixtures.details.set(9, made);
    return made.chat;
  }),
  sendMessage: vi.fn<(opts: { chatId: number; text: string }, onEvent: OnEvent) => Promise<void>>(),
  stopGeneration: vi.fn(async () => undefined),
  searchMentions: vi.fn(async () => ({ hits: [], indexing: false, files: 0, folders: 0 })),
  resolveMentions: vi.fn(async () => []),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./RuntimeIndicator", async (original) => ({
  ...(await original<typeof import("./RuntimeIndicator")>()),
  RuntimeIndicator: () => null,
}));
vi.mock("./ToolsPanel", () => ({ ToolsPanel: () => null }));
vi.mock("./AllowAllButton", () => ({ ApprovalModeMenu: () => null, ApprovalHint: () => null }));
vi.mock("./SystemPromptDialog", () => ({ SystemPromptDialog: () => null }));
vi.mock("./UsageLine", () => ({ UsageLine: () => null }));
vi.mock("./studio/api");
vi.mock("./FolderChip", async (original) => ({
  ...(await original<typeof import("./FolderChip")>()),
  FolderChip: () => null,
}));

Element.prototype.scrollTo = () => undefined;

const { useApp } = await import("../store/app");
const { useDrafts } = await import("../store/drafts");
const { ChatView } = await import("./ChatView");

const A = "/models/a.gguf";
const B = "/models/b.gguf";

function chat(id: number, modelRef: string | null): ChatDetail {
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
    messages: [],
    summary: null,
  };
}

function holding(state: RuntimeStatus["state"], path: string): RuntimeStatus {
  return {
    state,
    modelPath: path,
    modelName: null,
    nCtx: 4_096,
    supportsTools: true,
    thinking: false,
    vision: true,
    error: null,
    adjustments: [],
    reloadWaiting: false,
    unloadedPath: null,
  } as unknown as RuntimeStatus;
}

function setRuntime(runtime: RuntimeStatus) {
  act(() => useApp.setState({ runtime }));
}

function show(open: ChatDetail | null, runtime: RuntimeStatus) {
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
const send = () => screen.getByRole("button", { name: "Send" });
const type = (value: string) => fireEvent.change(box(), { target: { value } });
const queued = () => document.querySelector("[data-queued]");

beforeEach(() => {
  vi.clearAllMocks();
  fixtures.details.clear();
  ipcMock.sendMessage.mockImplementation((_opts, onEvent) => {
    onEvent({ type: "started", userMessageId: 9 });
    onEvent({ type: "finished", status: "complete", message: null });
    return Promise.resolve();
  });
  ipcMock.getChat.mockImplementation(async (chatId: number) => fixtures.details.get(chatId));
});
afterEach(() => {
  cleanup();
  useDrafts.setState({ byChat: {} });
});

describe("Send while the chat's model loads", () => {
  it("waits, then goes out once, when the model is ready", async () => {
    show(chat(1, `local:${B}`), holding("starting", B));
    type("Hello there");
    await act(async () => {
      fireEvent.click(send());
    });
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    expect(queued()?.textContent).toBe(COMPOSER_WORDS.queued);
    setRuntime(holding("ready", B));
    await vi.waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
    expect(ipcMock.sendMessage.mock.calls[0]?.[0]).toMatchObject({ chatId: 1, text: "Hello there" });
    expect(queued()).toBeNull();
  });

  it("with no chat open: the first message waits for the loading model, then makes the chat and goes", async () => {
    show(null, holding("starting", A));
    type("First question");
    await act(async () => {
      fireEvent.click(send());
    });
    expect(ipcMock.createChat).not.toHaveBeenCalled();
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    setRuntime(holding("ready", A));
    await vi.waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
    expect(ipcMock.createChat).toHaveBeenCalledTimes(1);
    expect(ipcMock.sendMessage.mock.calls[0]?.[0]).toMatchObject({ chatId: 9, text: "First question" });
  });

  it("a load that fails sends nothing and keeps the message in the box", async () => {
    show(chat(1, `local:${B}`), holding("starting", B));
    type("Hello there");
    await act(async () => {
      fireEvent.click(send());
    });
    setRuntime({ ...holding("failed", B), error: { code: "load", message: "x", nextStep: "", details: "" } });
    await vi.waitFor(() => expect(queued()).toBeNull());
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    expect(document.querySelector("[data-queue-unsent]")?.textContent).toBe(COMPOSER_WORDS.queueDropped);
    expect(box().value).toBe("Hello there");
  });

  it("Don't send takes the message back", async () => {
    show(chat(1, `local:${B}`), holding("starting", B));
    type("Hello there");
    await act(async () => {
      fireEvent.click(send());
    });
    fireEvent.click(screen.getByRole("button", { name: "Don't send" }));
    setRuntime(holding("ready", B));
    await act(async () => undefined);
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    expect(box().value).toBe("Hello there");
  });

  // B3: retargeted to Load a model to continue., Load it, and Use a.gguf instead.
  it("another model that is only loading is a refusal, not a wait: Send stays off", () => {
    show(chat(1, `local:${B}`), holding("ready", A));
    type("Hello there");
    expect((send() as HTMLButtonElement).disabled).toBe(true);
    expect(box().placeholder).toBe("Load a model to continue.");
    expect(screen.getByRole("button", { name: "Load it" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Use a.gguf instead" })).toBeTruthy();
  });
});
