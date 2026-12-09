// [0.4.0 B1] Regenerate and Edit and resend over a reply that changed files ask first, and list
// the files; a reply that changed nothing runs at once.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { render } from "../lib/testing/renderWithUi";
import type { ChatDetail, MessageDto, RuntimeStatus, TurnStreamEvent } from "../lib/types";
import { AGAIN, UNDO } from "../lib/words";

type OnEvent = (e: TurnStreamEvent) => void;

const fixtures = vi.hoisted(() => ({ details: new Map<number, unknown>() }));

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listChats: vi.fn(async () => [] as unknown[]),
  getChat: vi.fn(async (chatId: number) => fixtures.details.get(chatId)),
  getAttachment: vi.fn(async (id: number) => `data:image/png;base64,${id}`),
  sendMessage: vi.fn<(opts: { chatId: number; text: string }, onEvent: OnEvent) => Promise<void>>(),
  regenerate: vi.fn<(chatId: number, messageId: number, onEvent: OnEvent) => Promise<void>>(async () => undefined),
  stopGeneration: vi.fn<(chatId?: number | null) => Promise<void>>(async () => undefined),
  undoReplyChanges: vi.fn(),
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

function message(id: number, role: "user" | "assistant", text: string, over: Partial<MessageDto> = {}): MessageDto {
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
    ...over,
  };
}

const changed = (over: Partial<MessageDto> = {}): Partial<MessageDto> => ({
  changes: {
    files: [{ path: "/w/notes.txt", name: "notes.txt", change: "edited", copy: true, trashed: false, undone: false }],
    others: [],
    undone: false,
  },
  ...over,
});

function chat(messages: MessageDto[]): ChatDetail {
  return {
    chat: {
      id: 1,
      title: "Chat 1",
      modelRef: `local:${A}`,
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

function ready(): RuntimeStatus {
  return {
    state: "ready",
    backend: null,
    device: null,
    modelPath: A,
    modelName: "a.gguf",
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
  } as RuntimeStatus;
}

function show(open: ChatDetail) {
  fixtures.details.set(open.chat.id, open);
  useApp.setState({
    chats: [],
    activeChatId: open.chat.id,
    detail: open,
    runtime: ready(),
    generation: null,
    runningTurn: null,
    turnNotes: null,
    stoppedTurns: {},
    error: null,
    approvals: [],
  });
  return render(<ChatView />);
}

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
});
afterEach(() => {
  cleanup();
  useDrafts.setState({ byChat: {} });
});

const regenerateButton = () => screen.getByRole("button", { name: "Regenerate" });

describe("Regenerate over a reply that changed files", () => {
  it("shows Undo file changes under the reply", () => {
    show(chat([message(1, "user", "Tidy up"), message(2, "assistant", "Done.", changed())]));
    expect(screen.getByText("This reply changed 1 file")).toBeTruthy();
    expect(screen.getByRole("button", { name: UNDO.button })).toBeTruthy();
  });

  it("asks first, and runs only on Run again", async () => {
    show(chat([message(1, "user", "Tidy up"), message(2, "assistant", "Done.", changed())]));
    await act(async () => {
      fireEvent.click(regenerateButton());
    });
    const dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain(AGAIN.titleRegenerate);
    expect(dialog.textContent).toContain("notes.txt");
    expect(ipcMock.regenerate).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: AGAIN.runRegenerate }));
    });
    await waitFor(() => expect(ipcMock.regenerate).toHaveBeenCalledTimes(1));
    expect(ipcMock.regenerate.mock.calls[0]?.[1]).toBe(2);
  });

  it("never runs on Cancel", async () => {
    show(chat([message(1, "user", "Tidy up"), message(2, "assistant", "Done.", changed())]));
    await act(async () => {
      fireEvent.click(regenerateButton());
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: AGAIN.cancel }));
    });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(ipcMock.regenerate).not.toHaveBeenCalled();
  });

  it("asks about commands alone, which cannot be undone", async () => {
    const step = message(2, "assistant", "Ran it.", {
      toolCalls: [{ id: "c1", name: "run_command", arguments: {}, recovered: false }],
    });
    show(chat([message(1, "user", "Run it"), step]));
    await act(async () => {
      fireEvent.click(regenerateButton());
    });
    expect(screen.getByRole("alertdialog").textContent).toContain(AGAIN.commands(1));
    expect(ipcMock.regenerate).not.toHaveBeenCalled();
  });

  it("runs at once when the reply changed nothing", async () => {
    show(chat([message(1, "user", "Hi"), message(2, "assistant", "Hello.")]));
    await act(async () => {
      fireEvent.click(regenerateButton());
    });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await waitFor(() => expect(ipcMock.regenerate).toHaveBeenCalledTimes(1));
  });
});

describe("Edit and resend over replies that changed files", () => {
  async function openEdit() {
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Edit and resend" }));
    });
    const edit = screen.getByRole("textbox", { name: "Edit message" });
    fireEvent.change(edit, { target: { value: "Tidy up again" } });
    await act(async () => {
      fireEvent.click(within(edit.closest("form")!).getByRole("button", { name: "Send" }));
    });
  }

  it("asks, and Cancel leaves the edit box open with nothing sent", async () => {
    show(chat([message(1, "user", "Tidy up"), message(2, "assistant", "Done.", changed())]));
    await openEdit();
    const dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain(AGAIN.titleEdit);
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: AGAIN.cancel }));
    });
    expect(ipcMock.sendMessage).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Edit message" })).toBeTruthy();
  });

  it("sends the edit once on Send edit", async () => {
    show(chat([message(1, "user", "Tidy up"), message(2, "assistant", "Done.", changed())]));
    await openEdit();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: AGAIN.runEdit }));
    });
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
    expect(ipcMock.sendMessage.mock.calls[0]?.[0]).toMatchObject({ chatId: 1, text: "Tidy up again" });
  });

  it("sends at once when no later reply changed files", async () => {
    show(chat([message(1, "user", "Hi"), message(2, "assistant", "Hello.")]));
    await openEdit();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await waitFor(() => expect(ipcMock.sendMessage).toHaveBeenCalledTimes(1));
  });
});
