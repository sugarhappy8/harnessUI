// [0.3.0 W4, Task FW1] Read replies aloud in the chat: the row under the reply being written
// (getting ready, then Stop reading) stays while what was queued of it is read, also once the
// reply ended with nothing stored for it, so its last sentences keep their Stop.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ChatDetail, ChatSummary, MessageDto, TurnStreamEvent } from "../lib/types";

const fixtures = vi.hoisted(() => ({
  details: new Map<number, unknown>(),
  /** What the backend's turn sends for the message sent. */
  send: [] as TurnStreamEvent[],
}));

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listChats: vi.fn(async () => [] as unknown[]),
  getChat: vi.fn(async (chatId: number) => fixtures.details.get(chatId)),
  sendMessage: vi.fn(async (_opts: { chatId: number; text: string }, onEvent: (e: unknown) => void) => {
    for (const e of fixtures.send) onEvent(e);
  }),
  stopGeneration: vi.fn<(chatId?: number | null) => Promise<void>>(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("./voice/api");
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./RuntimeIndicator", () => ({ RuntimeIndicator: () => null }));
vi.mock("./ToolsPanel", () => ({ ToolsPanel: () => null }));
vi.mock("./AllowAllButton", () => ({ ApprovalModeMenu: () => null }));
vi.mock("./SystemPromptDialog", () => ({ SystemPromptDialog: () => null }));
vi.mock("./UsageLine", () => ({ UsageLine: () => null }));
vi.mock("./FolderChip", async (original) => ({
  ...(await original<typeof import("./FolderChip")>()),
  FolderChip: () => null,
}));
vi.mock("./MessageItem", () => ({
  MessageItem: (p: { message: MessageDto }) => <div data-message={p.message.id}>{p.message.text}</div>,
}));
vi.mock("./Composer", () => ({ Composer: () => <div data-testid="composer" /> }));

// jsdom does not scroll.
Element.prototype.scrollTo = () => undefined;

const voiceApi = await import("./voice/api");
const { PREFS } = await import("./voice/testing/fixtures");
const { useApp } = await import("../store/app");
const { useVoice } = await import("../store/voice");
const { useReadAloud } = await import("../store/readAloud");
const { ChatView } = await import("./ChatView");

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

function chat(messages: MessageDto[]): ChatDetail {
  return {
    chat: {
      id: 1,
      title: "Lisbon",
      modelRef: "remote:1:m",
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

/** The pieces asked of the voice engine: each is held until the test lets it go. */
let asked: { id: string; text: string }[] = [];

beforeEach(() => {
  vi.clearAllMocks();
  asked = [];
  vi.mocked(voiceApi.voiceSpeak).mockImplementation((id, text) => {
    asked.push({ id, text });
    return new Promise<ArrayBuffer>(() => undefined);
  });
  vi.mocked(voiceApi.voiceSpeakCancel).mockResolvedValue(undefined);
  useVoice.setState({ prefs: { ...PREFS, readAloud: true } });
  const open = chat([message(1, "user", "Hello"), message(2, "assistant", "Hello there.")]);
  fixtures.details.set(1, open);
  useApp.setState({
    chats: [{ id: 1, title: "Lisbon", updatedAt: 0, snippet: null } as ChatSummary],
    activeChatId: 1,
    detail: open,
    generation: null,
    runningTurn: null,
    turnNotes: null,
    stoppedTurns: {},
    error: null,
    approvals: [],
  });
});
afterEach(() => {
  act(() => useReadAloud.getState().stop());
  cleanup();
});

describe("the reply being written, read aloud", () => {
  it("a reply that ends with nothing stored keeps its row and Stop reading while what was queued is read", async () => {
    // Written to its end, and the chat as stored holds no reply for it.
    fixtures.send = [
      { type: "started", userMessageId: 3 },
      { type: "content", text: "One sentence here. Two sentences here. Three" },
      { type: "finished", status: "complete", message: null },
    ];
    render(<ChatView />);
    await act(async () => {
      await useApp.getState().send("Plan a day in Lisbon");
    });
    expect(useApp.getState().generation).toBeNull();
    expect(asked.map((a) => a.text)).toEqual(["One sentence here."]);
    // The row stays, under the chat, with the reading's button: getting the voice ready.
    const row = document.querySelector<HTMLElement>("[data-read-aloud-live]");
    expect(row).not.toBeNull();
    const button = screen.getByRole("button", { name: "Getting the voice ready…" });
    expect(row!.contains(button)).toBe(true);
    // Its Stop ends the reading, and the row goes.
    await act(async () => {
      fireEvent.click(button);
    });
    expect(voiceApi.voiceSpeakCancel).toHaveBeenCalledWith(asked[0]!.id);
    expect(document.querySelector("[data-read-aloud-live]")).toBeNull();
  });

  it("a reply stored when it ends moves its reading to the stored reply's own button: no row is left under the chat", async () => {
    const stored = chat([
      message(1, "user", "Hello"),
      message(2, "assistant", "Hello there."),
      message(3, "user", "Plan a day in Lisbon"),
      message(4, "assistant", "One sentence here. Two sentences here. Three"),
    ]);
    fixtures.send = [
      { type: "started", userMessageId: 3 },
      { type: "content", text: "One sentence here. Two sentences here. Three" },
      { type: "messageSaved", messageId: 4, role: "assistant" },
      { type: "finished", status: "complete", message: null },
    ];
    fixtures.details.set(1, stored);
    render(<ChatView />);
    await act(async () => {
      await useApp.getState().send("Plan a day in Lisbon");
    });
    expect(useReadAloud.getState().reading).toBe(4);
    expect(document.querySelector("[data-read-aloud-live]")).toBeNull();
  });
});
