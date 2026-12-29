// WP2: the message box's text after "Unload to free memory" (the rest of ChatView is
// WP3b's and tested in ChatView.test.tsx). [0.3.0 F2] And a chat whose local model is not
// the one loaded: what the message box and the header say then.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import type { ChatDetail, MessageDto, ModelBusy, RuntimeStatus } from "../lib/types";

// Who uses the loaded model, asked only while a switch to the chat's model waits for it.
const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  runtimeStatus: vi.fn<() => Promise<RuntimeStatus>>(async () => {
    throw new Error("not asked here");
  }),
  modelBusy: vi.fn<() => Promise<ModelBusy>>(async () => ({ chatTurns: 1, modelChecks: 0, otherApps: 0 })),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./RuntimeIndicator", async (original) => ({
  ...(await original<typeof import("./RuntimeIndicator")>()),
  RuntimeIndicator: (p: { quiet?: boolean }) => <span data-testid="runtime" data-quiet={p.quiet ? "1" : "0"} />,
}));
// The Tools panel says what the chat tells it about the model.
vi.mock("./ToolsPanel", () => ({
  ToolsPanel: (p: { nCtx: number | null; unsupported?: boolean }) => (
    <div data-testid="tools" data-n-ctx={String(p.nCtx)} data-unsupported={String(p.unsupported ?? false)} />
  ),
}));
// The chip is left out; how a name is shown (`visiblePath`) is the real one.
vi.mock("./FolderChip", async (original) => ({
  ...(await original<typeof import("./FolderChip")>()),
  FolderChip: () => null,
}));
vi.mock("./AllowAllButton", () => ({ ApprovalModeMenu: () => null }));
vi.mock("./SystemPromptDialog", () => ({ SystemPromptDialog: () => null }));
vi.mock("./Composer", () => ({
  Composer: (p: {
    disabledReason: string | null;
    holdReason?: string | null;
    talkChatFix?: string | null;
    idleUnloadHint?: string | null;
    onWakeBeforeSend?: (() => Promise<boolean> | void) | null;
  }) => (
    <div>
      <p data-testid="composer" data-hold={String(p.holdReason != null)} data-talk-fix={String(p.talkChatFix)}>
        {p.disabledReason ?? p.holdReason ?? "ready"}
      </p>
      {p.idleUnloadHint && <p data-testid="idle-hint">{p.idleUnloadHint}</p>}
      {p.onWakeBeforeSend && (
        <button
          type="button"
          data-testid="wake-send"
          onClick={(e) => {
            const button = e.currentTarget;
            void Promise.resolve(p.onWakeBeforeSend?.()).then((woke) => (button.dataset.woke = String(woke)));
          }}
        >
          Wake send
        </button>
      )}
    </div>
  ),
}));

Element.prototype.scrollTo = () => undefined;

const { useApp } = await import("../store/app");
const { useWaiting } = await import("../store/modelChange");
const { ChatView } = await import("./ChatView");

function chat(modelRef: string | null, messages: MessageDto[] = []): ChatDetail {
  return {
    chat: {
      id: 1,
      title: "t",
      modelRef,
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

function stopped(unloadedPath: string | null): RuntimeStatus {
  return {
    state: "stopped",
    backend: null,
    device: null,
    modelPath: null,
    modelName: null,
    progress: null,
    stage: null,
    nCtx: null,
    supportsTools: false,
    preserveReasoning: false,
    thinking: false,
    speedTps: null,
    slow: false,
    vision: false,
    offloadedLayers: null,
    totalLayers: null,
    error: null,
    loadStage: null,
    adjustments: [],
    ctxSource: null,
    settingsChanged: false,
    reloadWaiting: false,
    unloadedPath,
    placement: null,
  };
}

function show(runtime: RuntimeStatus, modelRef: string | null = "local:/models/a.gguf", messages: MessageDto[] = []) {
  useApp.setState({
    activeChatId: 1,
    detail: chat(modelRef, messages),
    runtime,
    generation: null,
    error: null,
    approvals: [],
  });
  render(<ChatView />);
  return screen.getByTestId("composer").textContent;
}

/** With no chat open (the first screen). */
function showNoChat(runtime: RuntimeStatus) {
  useApp.setState({ activeChatId: null, detail: null, runtime, generation: null, error: null, approvals: [] });
  render(<ChatView />);
  return screen.getByTestId("composer").textContent;
}

const A = "/models/a.gguf";
const B = "/models/b.gguf";

/** The runtime with the model at `path` in `state`: one that thinks, calls no tools and
 *  remembers 4,096 tokens once it is ready. */
function holding(state: "ready" | "starting" | "failed", path: string): RuntimeStatus {
  const ready = state === "ready";
  return {
    ...stopped(null),
    state,
    modelPath: path,
    modelName: path.split("/").pop() ?? null,
    nCtx: ready ? 4_096 : null,
    thinking: ready,
    supportsTools: false,
  };
}

/** A question and its answer, which used 60 tokens. */
const ANSWERED: MessageDto[] = [1, 2].map((id) => ({
  id,
  parentId: id > 1 ? id - 1 : null,
  role: id === 1 ? "user" : "assistant",
  text: id === 1 ? "hi" : "hello",
  reasoning: null,
  status: "complete",
  modelRef: null,
  promptTokens: id === 1 ? null : 50,
  completionTokens: id === 1 ? null : 10,
  tokensPerSecond: null,
  error: null,
  createdAt: 0,
  siblingIds: [id],
  imageIds: [],
  documents: [],
  toolCalls: [],
  toolResult: null,
}));

describe("the message box after Unload to free memory", () => {
  afterEach(cleanup);

  it("B3: the box says Load a model to continue. after Unload to free memory", () => {
    expect(show(stopped("/models/a.gguf"))).toBe("Load a model to continue.");
  });

  it("B3: the box says Load a model to continue. when nothing was loaded", () => {
    expect(show(stopped(null))).toBe("Load a model to continue.");
  });

  it("B3: while a model unloads, no card shows and the box keeps Pick it again from the list above.", () => {
    expect(show({ ...holding("ready", A), state: "stopping" })).toBe(
      "The model is not loaded. Pick it again from the list above.",
    );
    expect(document.querySelector("[data-model-gate]")).toBeNull();
  });

  it("B3: the header is quiet exactly while the card shows", () => {
    const check = (rt: RuntimeStatus, ref: string | null, expectQuiet: boolean) => {
      show(rt, ref);
      expect(screen.getByTestId("runtime").getAttribute("data-quiet")).toBe(expectQuiet ? "1" : "0");
      expect(document.querySelector("[data-model-gate]") !== null).toBe(expectQuiet);
      cleanup();
    };
    check(holding("ready", A), `local:${B}`, true);
    check(holding("starting", A), `local:${B}`, true);
    check(holding("failed", A), `local:${B}`, true);
    check(stopped(null), `local:${B}`, true);
    check(holding("ready", B), `local:${B}`, false);
    check(holding("starting", B), `local:${B}`, false);
    check(holding("ready", A), "remote:1:m", false);
    useApp.setState({
      modelOptions: [{ ref: `local:${B}`, label: "b.gguf", source: "local", contextLength: null, cantOpen: true }],
    });
    check(holding("ready", A), `local:${B}`, false);
    useApp.setState({ modelOptions: [] });
  });
});

// [0.3.0 F7] A chat on a file this version cannot open: the header offers another model, never
// Load or Try again, and the message box says the same instead of sending the person to them.
describe("the message box of a chat whose model can't be used", () => {
  const dim = (ref: string) =>
    useApp.setState({ modelOptions: [{ ref, label: "x.gguf", source: "local", contextLength: null, cantOpen: true }] });
  afterEach(() => {
    cleanup();
    useApp.setState({ modelOptions: [] });
  });

  it("says to choose another model, whatever is loaded", () => {
    const words = "This version can't use this model. Choose another model at the top.";
    dim(`local:${A}`);
    // Nothing is loaded, its own load failed, or another chat's model is loaded.
    expect(show(stopped(null))).toBe(words);
    cleanup();
    expect(show(holding("failed", A))).toBe(words);
    cleanup();
    dim(`local:${B}`);
    expect(show(holding("ready", A), `local:${B}`)).toBe(words);
  });

  // B3: retargeted to Load a model to continue.
  it("leaves every other chat's words as they were", () => {
    dim(`local:${B}`);
    expect(show(stopped(null))).toBe("Load a model to continue.");
  });
});

// [WW2, R2-17] The chat's own model failed to load. "Pick it again" sent the person into a load
// that fails the same way when the failure is one a new try cannot fix (a file the runner cannot
// read, a kind it has not learned): the box names the step that can fix it, the failure's own.
describe("the message box after the chat's own model failed to load", () => {
  afterEach(cleanup);

  function failed(code: "unknown_architecture" | "model_file_invalid" | "out_of_memory", nextStep: string | null): RuntimeStatus {
    return {
      ...holding("failed", A),
      loadFailure: { code },
      error: nextStep === null ? null : { code: "model_load_failed", message: "It failed.", nextStep, details: "" },
    };
  }

  it("names the failure's own next step, never to pick the model again", () => {
    const arch = "Newer versions come with a newer model runner. Check for updates, or pick another model.";
    expect(show(failed("unknown_architecture", arch))).toBe(`The model didn't load. ${arch}`);
    cleanup();
    const file = "Download the model again, or choose a different file, such as a newer upload of the same model.";
    expect(show(failed("model_file_invalid", file))).toBe(`The model didn't load. ${file}`);
    cleanup();
    const memory = "Close other programs or pick a smaller download. Lowering How much it can remember in Model settings also helps.";
    expect(show(failed("out_of_memory", memory))).toBe(`The model didn't load. ${memory}`);
  });

  it("without the failure's words, points at another model in the header, or at Try again on the card above the box", () => {
    expect(show(failed("unknown_architecture", null))).toBe("The model didn't load. Choose another model at the top.");
    cleanup();
    expect(show(failed("model_file_invalid", null))).toBe("The model didn't load. Choose another model at the top.");
    cleanup();
    expect(show(failed("out_of_memory", null))).toBe("The model didn't load. Choose Try again above.");
  });
});

// [0.3.0 F2] One local model is loaded at a time, and each chat remembers its own. A chat on
// model B looked ready while model A was loaded, and its message was then refused.
describe("the message box in a chat whose model is not the one loaded", () => {
  afterEach(cleanup);

  // B3: retargeted to Load a model to continue. (the card above names the model).
  it.each(["ready", "starting", "failed"] as const)(
    "asks to load a model while another model is %s",
    (state) => {
      expect(show(holding(state, A), `local:${B}`)).toBe("Load a model to continue.");
    },
  );

  it("is on when the chat's own model is ready, and says it is loading while it loads", () => {
    expect(show(holding("ready", B), `local:${B}`)).toBe("ready");
    cleanup();
    expect(show(holding("starting", B), `local:${B}`)).toBe("The model is still loading…");
  });

  // B3: retargeted — the model's name and hidden characters now show in the card above the box.
  it("names the model in the card above the box, with hidden characters as codes", () => {
    expect(show(holding("ready", A), "local:C:\\models\\b.gguf")).toBe("Load a model to continue.");
    expect(document.querySelector("[data-model-gate]")?.textContent).toContain("b.gguf");
    cleanup();
    expect(show(holding("ready", A), "local:/models/b\u202Egnp.gguf")).toBe("Load a model to continue.");
    expect(document.querySelector("[data-model-gate]")?.textContent).toContain("b\\u{202E}gnp.gguf");
  });

  it("leaves a chat on an endpoint as it was, whatever the local model does", () => {
    for (const state of ["ready", "starting", "failed"] as const) {
      expect(show(holding(state, A), "remote:1:m")).toBe("ready");
      cleanup();
    }
    expect(show(stopped(null), "remote:1:m")).toBe("ready");
  });

  it("still asks a chat without a model to choose one", () => {
    for (const state of ["ready", "starting"] as const) {
      expect(show(holding(state, A), null)).toBe("Choose a model above to start chatting");
      cleanup();
    }
  });
});

// [0.3.0 F2, bug hunt m3] The first screen showed "<model> Loading…" over a message box that
// said "Choose a model to start chatting".
describe("the message box with no chat open", () => {
  afterEach(cleanup);

  it("says the model is still loading while one loads", () => {
    expect(showNoChat(holding("starting", A))).toBe("The model is still loading…");
  });

  it("is on once a model is ready, and asks for a model when none is loaded", () => {
    expect(showNoChat(holding("ready", A))).toBe("ready");
    cleanup();
    expect(showNoChat(stopped(null))).toBe("Choose a model to start chatting");
    cleanup();
    expect(showNoChat(holding("failed", A))).toBe("Choose a model to start chatting");
  });
});

describe("the header of a chat whose model is not the one loaded", () => {
  afterEach(cleanup);

  const meter = () => document.querySelector("[data-context-meter]") as HTMLElement | null;
  const tools = () => screen.getByTestId("tools");

  it("measures the chat against its own model's memory, never the loaded model's", () => {
    show(holding("ready", B), `local:${B}`, ANSWERED);
    expect(meter()?.getAttribute("data-tip")).toBe("How much it can remember: 60 of 4,096 tokens used (fewer than 100 of about 3,000 words)");
    expect(tools().dataset.nCtx).toBe("4096");
    cleanup();
    // Model A is loaded: its 4,096 tokens say nothing about model B.
    show(holding("ready", A), `local:${B}`, ANSWERED);
    expect(meter()?.getAttribute("data-tip")).toBe("How much it can remember: 60 tokens used");
    expect(tools().dataset.nCtx).toBe("null");
  });

  it("says tools are unavailable only for the chat's own loaded model", () => {
    show(holding("ready", B), `local:${B}`);
    expect(tools().dataset.unsupported).toBe("true");
    cleanup();
    // Model A calls no tools; what model B can do is not known until it is loaded.
    show(holding("ready", A), `local:${B}`);
    expect(tools().dataset.unsupported).toBe("false");
  });

  it("offers Thinking only when the chat's own loaded model can think", () => {
    show(holding("ready", B), `local:${B}`);
    expect(screen.getByRole("button", { name: "Thinking: Model's setting" })).toBeTruthy();
    cleanup();
    show(holding("ready", A), `local:${B}`);
    expect(screen.queryByRole("button", { name: /^Thinking/ })).toBeNull();
  });
});

// [0.3.0 F2, fix round 1] A pick gives the chat its model and then asks for the load. Until
// the app started it the box said "<name> is not loaded. Use a button above." over a load
// that was already on its way.
describe("the message box while a switch to the chat's model runs", () => {
  beforeEach(() => {
    ipcMock.modelBusy.mockClear();
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
  });
  afterEach(() => {
    cleanup();
    useWaiting.setState({ change: null, kind: null, path: null });
  });

  /** Shows the chat on model B and lets the answer about who uses the model arrive. */
  async function shown(runtime: RuntimeStatus) {
    useApp.setState({ activeChatId: 1, detail: chat(`local:${B}`), runtime, generation: null, error: null, approvals: [] });
    await act(async () => {
      render(<ChatView />);
    });
    return screen.getByTestId("composer").textContent;
  }

  it("says the model is still loading from the moment it is picked", async () => {
    useWaiting.setState({ change: null, kind: "switch", path: B });
    // The other model is still ready, is being unloaded, has just been unloaded.
    for (const runtime of [
      holding("ready", A),
      { ...holding("ready", A), state: "stopping" as const },
      stopped(null),
      holding("failed", A),
    ]) {
      expect(await shown(runtime), runtime.state).toBe("The model is still loading…");
      cleanup();
    }
    // Nothing waits, so nobody is asked who uses the model.
    expect(ipcMock.modelBusy).not.toHaveBeenCalled();
  });

  // B3: retargeted to Load a model to continue.
  it("still asks to load a model when the switch loads another chat's model", async () => {
    useWaiting.setState({ change: null, kind: "switch", path: "/models/c.gguf" });
    expect(await shown(holding("ready", A))).toBe("Load a model to continue.");
  });

  it("says the model changes when the reply ends while the switch waits for it", async () => {
    // "Restart when it ends": the user asked the switch to wait.
    useWaiting.setState({ change: "switch", kind: "switch", path: B });
    expect(await shown(holding("ready", A))).toBe("The model changes when the reply ends.");
    cleanup();
    // The backend waits on its own: something began to use the model after the check.
    useWaiting.setState({ change: null, kind: "switch", path: B });
    expect(await shown({ ...holding("ready", A), reloadWaiting: true })).toBe("The model changes when the reply ends.");
  });

  it("names what the switch waits for as the header's line does", async () => {
    useWaiting.setState({ change: "switch", kind: "switch", path: B });
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 0, modelChecks: 0, otherApps: 1 });
    expect(await shown(holding("ready", A))).toBe("The model changes when the other app's request ends.");
    cleanup();
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 0, modelChecks: 1, otherApps: 0 });
    expect(await shown(holding("ready", A))).toBe("The model changes when the model check ends.");
  });

  it("says the model is still loading once the wait is over and the loaded model is being unloaded", async () => {
    useWaiting.setState({ change: "switch", kind: "switch", path: B });
    expect(await shown({ ...holding("ready", A), state: "stopping" })).toBe("The model is still loading…");
  });

  // B3: retargeted to Load a model to continue.
  it("keeps the not-loaded words when the change that waits is not a switch to this chat's model", async () => {
    // A reload of the loaded model waits.
    useWaiting.setState({ change: "reload", kind: "reload", path: null });
    expect(await shown({ ...holding("ready", A), reloadWaiting: true })).toBe("Load a model to continue.");
    cleanup();
    // A switch to another chat's model waits.
    useWaiting.setState({ change: "switch", kind: "switch", path: "/models/c.gguf" });
    expect(await shown({ ...holding("ready", A), reloadWaiting: true })).toBe("Load a model to continue.");
  });
});

describe("what Talk's list offers for the chat model (0.4.1 T5 M3)", () => {
  afterEach(cleanup);
  const fix = () => screen.getByTestId("composer").getAttribute("data-talk-fix");

  it("the picker when no model is chosen, or this version cannot open it", () => {
    show(stopped(null), null);
    expect(fix()).toBe("choose");
    cleanup();
    showNoChat(stopped(null));
    expect(fix()).toBe("choose");
  });

  it("the header's Load when the chat's model was unloaded, or another model is loaded", () => {
    show(stopped(A));
    expect(fix()).toBe("load");
    cleanup();
    show(holding("ready", B));
    expect(fix()).toBe("load");
  });

  it("choose or load when the chat's model is simply not loaded", () => {
    show(stopped(null));
    expect(fix()).toBe("chooseOrLoad");
  });

  it("nothing while the model is still loading", () => {
    show(holding("starting", A));
    expect(fix()).toBe("null");
  });
});

describe("idle unload keeps the composer open and reloads on Send (0.6.5 D3.2b)", () => {
  afterEach(cleanup);

  it("after an idle unload, hides the gate, keeps the box usable, shows the hint, and wakes on Send", () => {
    const pickModel = vi.fn(async () => undefined);
    useApp.setState({ pickModel });
    const idleRt: RuntimeStatus = { ...stopped(A), unloadReason: { kind: "idle", minutes: 15 } };
    expect(show(idleRt)).toBe("ready");
    expect(document.querySelector("[data-model-gate]")).toBeNull();
    expect(screen.getByTestId("runtime").getAttribute("data-quiet")).toBe("0");
    expect(screen.getByTestId("idle-hint").textContent).toBe(
      "Send loads the model again before it answers, which takes a few seconds.",
    );
    screen.getByTestId("wake-send").click();
    expect(pickModel).toHaveBeenCalledWith(`local:${A}`);
  });

  it("tells the message box whether the load it asked for gave the model", async () => {
    // Refused before anything started (the file was moved): the runtime says nothing new.
    useApp.setState({ pickModel: vi.fn(async () => undefined) });
    show({ ...stopped(A), unloadReason: { kind: "idle", minutes: 15 } });
    await act(async () => screen.getByTestId("wake-send").click());
    expect(screen.getByTestId("wake-send").dataset.woke).toBe("false");
    // Loaded, though the runtime's own event has not come yet.
    ipcMock.runtimeStatus.mockResolvedValueOnce(holding("ready", A));
    const button = screen.getByTestId("wake-send");
    await act(async () => button.click());
    expect(button.dataset.woke).toBe("true");
    expect(useApp.getState().runtime?.state).toBe("ready");
  });

  it("after a manual unload, keeps the gate and disabled composer without the idle hint", () => {
    const userRt: RuntimeStatus = { ...stopped(A), unloadReason: { kind: "user" } };
    expect(show(userRt)).toBe("Load a model to continue.");
    expect(document.querySelector("[data-model-gate]")).not.toBeNull();
    expect(screen.queryByTestId("idle-hint")).toBeNull();
    expect(screen.queryByTestId("wake-send")).toBeNull();
  });
});
