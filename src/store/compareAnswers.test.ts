import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as ipc from "../lib/ipc";
import { useApp } from "./app";
import { useCompareAnswers } from "./compareAnswers";
import { answerQuestion, useQuestion } from "./modelChange";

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
    modelBusy: vi.fn(),
    cancelPendingReload: vi.fn(() => Promise.resolve()),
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

  it("never picks a model this version cannot open", () => {
    useApp.setState({
      modelOptions: [
        { ref: "local:/bad.gguf", label: "Bad", cantOpen: true },
        { ref: "local:/a.gguf", label: "Model A" },
        { ref: "local:/b.gguf", label: "Model B" },
      ] as never,
    });
    useCompareAnswers.getState().openFor(1, 10, "hi", "local:/bad.gguf");
    expect(useCompareAnswers.getState().selectedRefs).toEqual(["local:/a.gguf", "local:/b.gguf"]);
  });

  it("mixes the order of the answers when the names are hidden, and only then", async () => {
    vi.mocked(ipc.loadLocalModel).mockResolvedValue(true);
    vi.mocked(ipc.answerWith).mockResolvedValue(undefined);
    const random = vi.spyOn(Math, "random").mockReturnValue(0);
    const refs = () => useCompareAnswers.getState().columns.map((c) => c.modelRef);
    useCompareAnswers.getState().openFor(2, 10, "hi", "local:/a.gguf");
    await useCompareAnswers.getState().run();
    expect(refs()).toEqual(["local:/a.gguf", "local:/b.gguf"]);
    useCompareAnswers.getState().setBlind(true);
    await useCompareAnswers.getState().run();
    expect(refs()).toEqual(["local:/b.gguf", "local:/a.gguf"]);
    expect(vi.mocked(ipc.answerWith).mock.calls.slice(2).map((c) => c[2])).toEqual(refs());
    random.mockRestore();
  });

  it("using an answer picks its model as the chat's list does, after stopping the differences", async () => {
    vi.mocked(ipc.switchBranch).mockResolvedValue(undefined);
    const openChat = vi.fn(async () => undefined);
    const pickModel = vi.fn(async () => {
      expect(useCompareAnswers.getState().open).toBe(false);
    });
    const before = useApp.getState();
    useApp.setState({ openChat, pickModel });
    useCompareAnswers.setState({ open: true, chatId: 1, diffRunning: true });
    await useCompareAnswers.getState().useAnswer({
      modelRef: "local:/a.gguf",
      label: "Model A",
      status: "done",
      text: "ok",
      reasoning: "",
      messageId: 42,
      error: null,
    });
    expect(ipc.stopGeneration).toHaveBeenCalledWith(1);
    expect(ipc.switchBranch).toHaveBeenCalledWith(1, 42);
    expect(pickModel).toHaveBeenCalledWith("local:/a.gguf");
    useApp.setState({ openChat: before.openChat, pickModel: before.pickModel });
  });

  describe("while something else uses the loaded model", () => {
    const status = () => useCompareAnswers.getState().columns.map((c) => c.status);
    beforeEach(() => {
      vi.mocked(ipc.modelBusy).mockResolvedValue({ chatTurns: 0, otherApps: 1, modelChecks: 0 });
      vi.mocked(ipc.loadLocalModel).mockResolvedValue(true);
      vi.mocked(ipc.answerWith).mockResolvedValue(undefined);
      useApp.setState({ runtime: { state: "ready", modelPath: "/other.gguf" } as never });
      useQuestion.setState({ hosts: 1 });
      useCompareAnswers.getState().openFor(2, 10, "hi", "local:/a.gguf");
    });
    afterEach(() => useQuestion.setState({ hosts: 0, question: null }));
    const answer = async (value: string | null) => {
      await vi.waitFor(() => expect(useQuestion.getState().question).not.toBeNull());
      expect(ipc.loadLocalModel).not.toHaveBeenCalled();
      answerQuestion(useQuestion.getState().question!.id, value);
    };

    it("asks before the first load, and Cancel ends the run with nothing loaded", async () => {
      const done = useCompareAnswers.getState().run();
      await answer(null);
      await done;
      expect(ipc.loadLocalModel).not.toHaveBeenCalled();
      expect(ipc.answerWith).not.toHaveBeenCalled();
      expect(status()).toEqual(["idle", "idle"]);
      expect(useCompareAnswers.getState().running).toBe(false);
    });

    it("asks once; a later load waits and stops nothing", async () => {
      const done = useCompareAnswers.getState().run();
      await answer("now");
      await done;
      expect(vi.mocked(ipc.loadLocalModel).mock.calls).toEqual([
        ["/a.gguf", null, false],
        ["/b.gguf", null, true],
      ]);
      expect(status()).toEqual(["done", "done"]);
    });

    it("Stop drops a load that waits, so it does not switch the model later", async () => {
      let end: (ok: boolean) => void = () => undefined;
      vi.mocked(ipc.loadLocalModel).mockImplementation(() => new Promise((resolve) => (end = resolve)));
      const done = useCompareAnswers.getState().run();
      await answer("wait");
      await vi.waitFor(() => expect(ipc.loadLocalModel).toHaveBeenCalledWith("/a.gguf", null, true));
      await useCompareAnswers.getState().stop();
      expect(ipc.cancelPendingReload).toHaveBeenCalledTimes(1);
      end(false);
      await done;
      expect(ipc.answerWith).not.toHaveBeenCalled();
    });
  });

  it("drops an attempt the app threw away", async () => {
    vi.mocked(ipc.loadLocalModel).mockResolvedValue(true);
    vi.mocked(ipc.answerWith).mockImplementation(async (_chat, _message, _ref, on) => {
      on({ type: "reasoning", text: "Hm" });
      on({ type: "content", text: "First try" });
      on({ type: "discarded" });
      on({ type: "content", text: "Second try" });
    });
    useCompareAnswers.getState().openFor(2, 10, "hi", "local:/a.gguf");
    await useCompareAnswers.getState().run();
    expect(useCompareAnswers.getState().columns.map((c) => c.text)).toEqual(["Second try", "Second try"]);
    expect(useCompareAnswers.getState().columns[0]?.reasoning).toBe("");
  });
});
