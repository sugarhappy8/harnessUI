// [1.1.0 V2] The two sides of the chat list: the chats, and the archived ones.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatDetail, ChatSummary } from "../lib/types";

const ipcMock = vi.hoisted(() => ({
  listChats: vi.fn<(q: string | null, limit?: number, projectId?: number, archived?: boolean) => Promise<ChatSummary[]>>(),
  countChats: vi.fn<(archived?: boolean) => Promise<number>>(),
  setChatArchived: vi.fn<(chatId: number, archived: boolean) => Promise<void>>(),
  getChat: vi.fn<(chatId: number) => Promise<ChatDetail>>(),
  createChat: vi.fn<() => Promise<{ id: number; modelRef: string | null }>>(),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { useApp } = await import("./app");

const summary = (id: number, title: string): ChatSummary => ({ id, title, updatedAt: id, snippet: null });
const ACTIVE = [summary(1, "Fresh")];
const ARCHIVED = [summary(7, "Old plans")];

function detail(id: number, archived = false): ChatDetail {
  return {
    chat: {
      id,
      title: `Chat ${id}`,
      modelRef: null,
      systemPrompt: null,
      leafMessageId: null,
      createdAt: 0,
      updatedAt: 0,
      thinking: false,
      workingFolder: null,
      archived,
    },
    messages: [],
  };
}

async function flush() {
  for (let i = 0; i < 10; i++) await Promise.resolve();
}

describe("the archived side of the chat list", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listChats.mockImplementation(async (_q, _limit, _project, archived) => [...(archived ? ARCHIVED : ACTIVE)]);
    ipcMock.countChats.mockImplementation(async () => 1);
    ipcMock.setChatArchived.mockResolvedValue(undefined);
    ipcMock.getChat.mockImplementation(async (id) => detail(id));
    ipcMock.createChat.mockResolvedValue({ id: 9, modelRef: null });
    useApp.setState({
      chats: [],
      chatLimit: 500,
      chatTotal: null,
      archivedChats: null,
      archivedLimit: 500,
      archivedTotal: null,
      showArchived: false,
      search: "",
      activeChatId: null,
      detail: null,
      error: null,
    });
  });

  it("is off at the start", () => {
    expect(useApp.getInitialState().showArchived).toBe(false);
    expect(useApp.getInitialState().archivedChats).toBeNull();
  });

  it("reads the archived chats when it is turned on, and keeps the chats up to date", async () => {
    useApp.getState().setShowArchived(true);
    await flush();
    expect(useApp.getState().showArchived).toBe(true);
    expect(ipcMock.listChats).toHaveBeenCalledWith(null, 500, undefined, true);
    expect(useApp.getState().archivedChats).toEqual(ARCHIVED);
    expect(useApp.getState().chats).toEqual(ACTIVE);
  });

  it("searches the archived chats while the view shows them", async () => {
    useApp.setState({ showArchived: true });
    useApp.getState().setSearch(" plans ");
    await flush();
    expect(ipcMock.listChats).toHaveBeenCalledWith("plans", undefined, undefined, true);
    expect(useApp.getState().archivedChats).toEqual(ARCHIVED);
  });

  it("does not let a list read for the side left behind land", async () => {
    const held: (() => void)[] = [];
    ipcMock.listChats.mockImplementation(
      (_q, _limit, _project, archived) =>
        new Promise<ChatSummary[]>((done) => held.push(() => done(archived ? [...ARCHIVED] : [summary(1, "Before")]))),
    );
    useApp.getState().setShowArchived(true);
    await flush();
    ipcMock.listChats.mockImplementation(async () => [summary(2, "Now")]);
    useApp.getState().setShowArchived(false);
    await flush();
    held.forEach((release) => release());
    await flush();
    expect(useApp.getState().showArchived).toBe(false);
    expect(useApp.getState().archivedChats).toBeNull();
    expect(useApp.getState().chats.map((c) => c.title)).toEqual(["Now"]);
  });

  it("asks for more of the side shown when older chats are asked for", async () => {
    useApp.setState({ showArchived: true });
    await useApp.getState().loadOlderChats();
    expect(ipcMock.listChats).toHaveBeenCalledWith(null, 700, undefined, true);
    expect(ipcMock.listChats).toHaveBeenCalledWith(null, 500);
    expect(useApp.getState().archivedLimit).toBe(700);
    expect(useApp.getState().chatLimit).toBe(500);
  });

  it("archives a chat, marks the open one and reads the list again, without closing it", async () => {
    useApp.setState({ activeChatId: 3, detail: detail(3) });
    await useApp.getState().setChatArchived(3, true);
    expect(ipcMock.setChatArchived).toHaveBeenCalledWith(3, true);
    expect(useApp.getState().activeChatId).toBe(3);
    expect(useApp.getState().detail?.chat.archived).toBe(true);
    expect(ipcMock.listChats).toHaveBeenCalledWith(null, 500);
    await useApp.getState().setChatArchived(3, false);
    expect(useApp.getState().detail?.chat.archived).toBe(false);
  });

  it("marks only the chat that was archived", async () => {
    useApp.setState({ activeChatId: 3, detail: detail(3) });
    await useApp.getState().setChatArchived(4, true);
    expect(useApp.getState().detail?.chat.archived).toBe(false);
  });

  it("leaves the archived view for another chat that is not archived", async () => {
    useApp.setState({ showArchived: true, activeChatId: 1, detail: detail(1) });
    await useApp.getState().openChat(2);
    expect(useApp.getState().showArchived).toBe(false);
  });

  it("stays in the archived view for the open chat read again, or for an archived one", async () => {
    useApp.setState({ showArchived: true, activeChatId: 1, detail: detail(1) });
    await useApp.getState().openChat(1);
    expect(useApp.getState().showArchived).toBe(true);
    ipcMock.getChat.mockImplementation(async (id) => detail(id, true));
    await useApp.getState().openChat(2);
    expect(useApp.getState().showArchived).toBe(true);
  });

  it("leaves the archived view for New chat", async () => {
    useApp.setState({ showArchived: true });
    await useApp.getState().newChat();
    await flush();
    expect(useApp.getState().showArchived).toBe(false);
    expect(useApp.getState().activeChatId).toBe(9);
  });

  it("counts the archived chats on their own, and keeps the number when it cannot be read", async () => {
    ipcMock.countChats.mockResolvedValue(4);
    await useApp.getState().refreshArchivedTotal();
    expect(ipcMock.countChats).toHaveBeenCalledWith(true);
    expect(useApp.getState().archivedTotal).toBe(4);
    ipcMock.countChats.mockRejectedValue({ code: "storage", message: "No.", nextStep: "", details: "" });
    await useApp.getState().refreshArchivedTotal();
    expect(useApp.getState().archivedTotal).toBe(4);
  });

  it("says why the archived list could not be read", async () => {
    ipcMock.listChats.mockRejectedValue({ code: "storage", message: "No.", nextStep: "", details: "" });
    useApp.getState().setShowArchived(true);
    await flush();
    expect(useApp.getState().error?.message).toBe("No.");
    expect(useApp.getState().showArchived).toBe(true);
  });
});
