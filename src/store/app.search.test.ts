import { beforeEach, describe, expect, it, vi } from "vitest";

// [0.3.0 F6] The chat list's search: a search that could not be read was dropped without a word.
vi.mock("../lib/ipc", () => ({
  listChats: vi.fn(async () => []),
  countChats: vi.fn(async () => 0),
}));

const ipc = await import("../lib/ipc");
const { useApp } = await import("./app");

async function flush() {
  for (let i = 0; i < 5; i++) await Promise.resolve();
}

const found = { id: 3, title: "Holiday plans", updatedAt: 0, snippet: "…the <b>ferry</b> times…" };

describe("searching the chat list", () => {
  beforeEach(() => {
    vi.mocked(ipc.listChats).mockReset();
    vi.mocked(ipc.listChats).mockResolvedValue([]);
    useApp.setState({ chats: [], search: "", error: null });
  });

  it("asks for the chats that match what was typed", async () => {
    vi.mocked(ipc.listChats).mockResolvedValue([found] as never);
    useApp.getState().setSearch(" ferry ");
    await flush();
    expect(ipc.listChats).toHaveBeenCalledWith("ferry");
    expect(useApp.getState().search).toBe(" ferry ");
    expect(useApp.getState().chats).toEqual([found]);
    expect(useApp.getState().error).toBeNull();
  });

  it("shows the error when the search fails, and keeps the list it had", async () => {
    const failure = { code: "storage", message: "The chats could not be read.", nextStep: "Try again.", details: "x" };
    useApp.setState({ chats: [found] as never });
    vi.mocked(ipc.listChats).mockRejectedValue(failure);
    useApp.getState().setSearch("ferry");
    await flush();
    expect(useApp.getState().error).toEqual(failure);
    expect(useApp.getState().search).toBe("ferry");
    expect(useApp.getState().chats).toEqual([found]);
  });
});
