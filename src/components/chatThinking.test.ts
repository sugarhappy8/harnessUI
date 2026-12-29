import { beforeEach, expect, it, vi } from "vitest";

const ipcMock = vi.hoisted(() => ({
  setChatThinking: vi.fn(async () => undefined),
  setChatThinkingLevel: vi.fn(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { setThinking, setThinkingLevel } = await import("./chatThinking");
const { useApp } = await import("../store/app");

const openChat = vi.fn(async () => undefined);
const settled = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  vi.clearAllMocks();
  useApp.setState({ openChat, activeChatId: 1 });
});

it("draws the open chat again with its new thinking choice", async () => {
  setThinking(1, true);
  setThinkingLevel(1, "long");
  await settled();
  expect(openChat.mock.calls).toEqual([[1], [1]]);
});

it("stays in a chat opened before the choice was saved", async () => {
  setThinking(1, true);
  setThinkingLevel(1, "long");
  useApp.setState({ activeChatId: 2 });
  await settled();
  expect(ipcMock.setChatThinkingLevel).toHaveBeenCalledWith(1, "long");
  expect(openChat).not.toHaveBeenCalled();
});
