import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatDetail, TurnStreamEvent } from "../lib/types";

let emit: (e: TurnStreamEvent) => void = () => undefined;
let rejectSend: (e: unknown) => void = () => undefined;

const makeDetail = (id: number, title: string): ChatDetail => ({
  chat: {
    id,
    title,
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

vi.mock("../lib/ipc", () => ({
  getChat: vi.fn(),
  getMessagesAfter: vi.fn(async () => ({ messages: [], parentSiblingIds: [] })),
  listChats: vi.fn(async () => []),
  countChats: vi.fn(async () => 0),
  sendMessage: vi.fn((_opts: unknown, onEvent: (e: TurnStreamEvent) => void) => {
    emit = onEvent;
    return new Promise<void>((_res, rej) => {
      rejectSend = rej;
    });
  }),
  resolveApproval: vi.fn(async () => undefined),
  createChat: vi.fn(async () => makeDetail(9, "new").chat),
  deleteChat: vi.fn(async () => undefined),
  setChatModel: vi.fn(async () => undefined),
  setChatPinned: vi.fn(async () => undefined),
}));

const ipc = await import("../lib/ipc");
const { setStreamFrameSchedulerForTest, useApp } = await import("./app");

describe("app store race & stream buffer fixes", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setStreamFrameSchedulerForTest(null);
    useApp.setState({
      activeChatId: null,
      detail: null,
      generation: null,
      turnNotes: null,
      error: null,
      stoppedTurns: {},
      approvals: [],
    });
  });

  it("ignores stale openChat responses when switching chats rapidly (FE-H03)", async () => {
    let resolveChat1!: (d: ChatDetail) => void;
    let resolveChat2!: (d: ChatDetail) => void;

    vi.mocked(ipc.getChat).mockImplementation((id: number) => {
      return new Promise<ChatDetail>((res) => {
        if (id === 1) resolveChat1 = res;
        else resolveChat2 = res;
      });
    });

    const p1 = useApp.getState().openChat(1);
    const p2 = useApp.getState().openChat(2);

    resolveChat2(makeDetail(2, "Chat 2"));
    await p2;
    expect(useApp.getState().activeChatId).toBe(2);

    resolveChat1(makeDetail(1, "Chat 1"));
    await p1;
    expect(useApp.getState().activeChatId).toBe(2);
    expect(useApp.getState().detail?.chat.title).toBe("Chat 2");
  });

  it("flushes buffered stream deltas on rejected turn so they do not bleed into next turn (FE-H04)", async () => {
    let nextId = 1;
    const queued = new Map<number, () => void>();
    setStreamFrameSchedulerForTest({
      request: (cb) => {
        const id = nextId++;
        queued.set(id, cb);
        return id;
      },
      cancel: (id) => {
        queued.delete(id);
      },
    });

    useApp.setState({ activeChatId: 1, detail: makeDetail(1, "Chat 1") });
    vi.mocked(ipc.getChat).mockResolvedValue(makeDetail(1, "Chat 1"));

    const p1 = useApp.getState().send("first", null);
    emit({ type: "content", text: "stale buffered text" });
    rejectSend({ code: "boom", message: "Turn failed", nextStep: "", details: "" });
    expect(await p1).toBe(false);

    // Start a fresh turn on the same chat and flush any queued frames.
    void useApp.getState().send("second", null);
    for (const cb of [...queued.values()]) cb();

    expect(useApp.getState().generation?.text).toBe("");
    setStreamFrameSchedulerForTest(null);
  });
});
