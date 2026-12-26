import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Chat, ChatDetail } from "../lib/types";

// [0.4.0 A3] "Summarise and continue in a new chat" in the store.
const old: Chat = {
  id: 1,
  title: "Report",
  modelRef: "local:/m.gguf",
  systemPrompt: null,
  leafMessageId: null,
  createdAt: 0,
  updatedAt: 0,
  thinking: true,
  workingFolder: null,
};
const made: Chat = { ...old, id: 2, title: "Report (continued)" };
const detailOf = (chat: Chat): ChatDetail => ({ chat, messages: [] });

const continueInNewChat = vi.fn(async () => made);
const forkChat = vi.fn(async () => ({ ...old, id: 3, title: "Report (branch)" }));
const listChats = vi.fn(async () => []);
const countChats = vi.fn(async () => 0);
vi.mock("../lib/ipc", () => ({
  getChat: vi.fn(async (id: number) =>
    detailOf(id === 2 ? made : id === 3 ? { ...old, id: 3, title: "Report (branch)" } : old),
  ),
  listChats,
  countChats,
  continueInNewChat,
  forkChat,
}));

const { useApp } = await import("./app");

describe("continueInNewChat", () => {
  beforeEach(() => {
    continueInNewChat.mockClear();
    listChats.mockClear();
    useApp.setState({
      activeChatId: 1,
      detail: detailOf(old),
      generation: null,
      runningTurn: null,
      carrying: null,
      error: null,
    });
  });

  it("opens the new chat, refreshes the list, and sets and clears carrying", async () => {
    let release: () => void = () => undefined;
    continueInNewChat.mockImplementationOnce(
      () =>
        new Promise<Chat>((resolve) => {
          release = () => resolve(made);
        }),
    );
    const done = useApp.getState().continueInNewChat(1);
    await Promise.resolve();
    expect(useApp.getState().carrying).toBe(1);
    release();
    await done;
    expect(useApp.getState().carrying).toBeNull();
    expect(useApp.getState().activeChatId).toBe(2);
    expect(useApp.getState().detail?.chat.id).toBe(2);
    expect(listChats).toHaveBeenCalled();
    expect(useApp.getState().error).toBeNull();
  });

  it("stays quiet when the person pressed Stop", async () => {
    continueInNewChat.mockRejectedValueOnce({ code: "cancelled", message: "Stopped.", nextStep: "", details: "" });
    await useApp.getState().continueInNewChat(1);
    expect(useApp.getState().error).toBeNull();
    expect(useApp.getState().carrying).toBeNull();
    expect(useApp.getState().activeChatId).toBe(1);
  });

  it("shows any other failure and stays in the old chat", async () => {
    continueInNewChat.mockRejectedValueOnce({
      code: "summary_failed",
      message: "Could not summarise this chat.",
      nextStep: "Start a new chat instead.",
      details: "",
    });
    await useApp.getState().continueInNewChat(1);
    expect(useApp.getState().error?.code).toBe("summary_failed");
    expect(useApp.getState().carrying).toBeNull();
    expect(useApp.getState().activeChatId).toBe(1);
  });

  it("does nothing while a reply is written or another chat is being carried over", async () => {
    useApp.setState({ runningTurn: 1 });
    await useApp.getState().continueInNewChat(1);
    useApp.setState({ runningTurn: null, carrying: 3 });
    await useApp.getState().continueInNewChat(1);
    expect(continueInNewChat).not.toHaveBeenCalled();
    expect(useApp.getState().carrying).toBe(3);
  });
});

describe("forkChat", () => {
  beforeEach(() => {
    forkChat.mockClear();
    listChats.mockClear();
    useApp.setState({
      activeChatId: 1,
      detail: detailOf(old),
      generation: null,
      runningTurn: null,
      carrying: null,
      error: null,
    });
  });

  it("branches to a new chat, refreshes the list, and opens the branched chat", async () => {
    await useApp.getState().forkChat(1, 42);
    expect(forkChat).toHaveBeenCalledWith(1, 42);
    expect(listChats).toHaveBeenCalled();
    expect(useApp.getState().activeChatId).toBe(3);
    expect(useApp.getState().detail?.chat.id).toBe(3);
    expect(useApp.getState().error).toBeNull();
  });

  it("does nothing while a reply is running or carrying over, and reports failures", async () => {
    useApp.setState({ runningTurn: 1 });
    await useApp.getState().forkChat(1, 42);
    useApp.setState({ runningTurn: null, carrying: 1 });
    await useApp.getState().forkChat(1, 42);
    expect(forkChat).not.toHaveBeenCalled();

    useApp.setState({ carrying: null });
    forkChat.mockRejectedValueOnce({
      code: "bad_request",
      message: "Wait for this reply to finish before branching it.",
      nextStep: "",
      details: "",
    });
    await useApp.getState().forkChat(1, 42);
    expect(useApp.getState().error?.code).toBe("bad_request");
    expect(useApp.getState().activeChatId).toBe(1);
  });
});
