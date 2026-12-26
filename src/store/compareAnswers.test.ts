import { beforeEach, describe, expect, it, vi } from "vitest";
import * as ipc from "../lib/ipc";
import { useApp } from "./app";
import { useCompareAnswers } from "./compareAnswers";

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    loadLocalModel: vi.fn(),
    answerWith: vi.fn(),
    switchBranch: vi.fn(),
    setChatModel: vi.fn(),
    stopGeneration: vi.fn(() => Promise.resolve()),
    getChat: vi.fn(),
  };
});

describe("useCompareAnswers", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useApp.setState({
      activeChatId: 1,
      error: null,
      runtime: { state: "idle", modelPath: null } as never,
      modelOptions: [
        { ref: "local:/a.gguf", label: "Model A" },
        { ref: "local:/b.gguf", label: "Model B" },
      ] as never,
    });
    useCompareAnswers.setState({
      open: false,
      chatId: null,
      userMessageId: null,
      userText: "",
      selectedRefs: [],
      running: false,
      columns: [],
      diffText: "",
      diffRunning: false,
      diffError: null,
      chosenMessageId: null,
    });
  });

  it("marks columns error/idle instead of stuck loading/queued when loadLocalModel returns false", async () => {
    vi.mocked(ipc.loadLocalModel).mockResolvedValue(false);
    useCompareAnswers.getState().openFor(1, 10, "hi", "local:/a.gguf");
    await useCompareAnswers.getState().run();

    const cols = useCompareAnswers.getState().columns;
    expect(cols).toHaveLength(2);
    expect(cols[0]?.status).toBe("error");
    expect(cols[1]?.status).toBe("idle");
    expect(useCompareAnswers.getState().running).toBe(false);
  });

  it("ignores stale events when openFor is called mid-run", async () => {
    let emitOld!: (ev: { type: "content"; text: string }) => void;
    let resolveOld!: () => void;
    vi.mocked(ipc.loadLocalModel).mockResolvedValue(true);
    vi.mocked(ipc.answerWith).mockImplementation((_chatId, _msgId, _ref, onEvent) => {
      emitOld = onEvent as typeof emitOld;
      return new Promise<void>((res) => {
        resolveOld = res;
      });
    });

    useCompareAnswers.getState().openFor(1, 10, "first", "local:/a.gguf");
    const runPromise = useCompareAnswers.getState().run();
    await vi.waitFor(() => expect(emitOld).toBeDefined());

    useCompareAnswers.getState().openFor(2, 20, "second", "local:/a.gguf");
    emitOld({ type: "content", text: "stale text" });
    resolveOld();
    await runPromise;

    expect(useCompareAnswers.getState().chatId).toBe(2);
    expect(useCompareAnswers.getState().columns).toEqual([]);
  });

  it("catches errors in useAnswer and shows them via useApp without mutating chosenMessageId", async () => {
    vi.mocked(ipc.switchBranch).mockRejectedValue({
      code: "fail",
      message: "Branch failed",
      nextStep: "",
      details: "",
    });
    useCompareAnswers.setState({ open: true, chatId: 1, chosenMessageId: null });
    await useCompareAnswers.getState().useAnswer({
      modelRef: "local:/a.gguf",
      label: "Model A",
      status: "done",
      text: "ok",
      reasoning: "",
      messageId: 42,
      error: null,
    });
    expect(useCompareAnswers.getState().chosenMessageId).toBeNull();
    expect(useCompareAnswers.getState().open).toBe(true);
    expect(useApp.getState().error?.message).toBe("Branch failed");
  });
});
