// WP2: the message box's text after "Unload to free memory" (the rest of ChatView is
// WP3b's and tested in ChatView.test.tsx). [0.3.0 F2] And a chat whose local model is not
// the one loaded: what the message box and the header say then.
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import type { ChatDetail, MessageDto, RuntimeStatus } from "../lib/types";

vi.mock("../lib/ipc", () => ({ isTauri: () => false }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./ModelPicker", () => ({ ModelPicker: () => null }));
vi.mock("./RuntimeIndicator", () => ({ RuntimeIndicator: () => null }));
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
  Composer: (p: { disabledReason: string | null }) => <p data-testid="composer">{p.disabledReason ?? "ready"}</p>,
}));

Element.prototype.scrollTo = () => undefined;

const { useApp } = await import("../store/app");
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

  it("says the model was unloaded and how to load it again", () => {
    expect(show(stopped("/models/a.gguf"))).toBe(
      "The model was unloaded to free memory. Choose Load at the top to load it again.",
    );
  });

  it("keeps the plain not-loaded text when nothing was unloaded by the user", () => {
    expect(show(stopped(null))).toBe("The model is not loaded. Pick it again from the list above.");
  });
});

// [0.3.0 F2] One local model is loaded at a time, and each chat remembers its own. A chat on
// model B looked ready while model A was loaded, and its message was then refused.
describe("the message box in a chat whose model is not the one loaded", () => {
  afterEach(cleanup);

  it.each(["ready", "starting", "failed"] as const)(
    "names the chat's model and points at Load while another model is %s",
    (state) => {
      expect(show(holding(state, A), `local:${B}`)).toBe("b.gguf is not loaded. Choose Load at the top.");
    },
  );

  it("is on when the chat's own model is ready, and says it is loading while it loads", () => {
    expect(show(holding("ready", B), `local:${B}`)).toBe("ready");
    cleanup();
    expect(show(holding("starting", B), `local:${B}`)).toBe("The model is still loading…");
  });

  it("names the model by its file name, with hidden characters as codes", () => {
    expect(show(holding("ready", A), "local:C:\\models\\b.gguf")).toBe("b.gguf is not loaded. Choose Load at the top.");
    cleanup();
    expect(show(holding("ready", A), "local:/models/b\u202Egnp.gguf")).toBe(
      "b\\u{202E}gnp.gguf is not loaded. Choose Load at the top.",
    );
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

  const meter = () => document.querySelector("[title^='How much it can remember']") as HTMLElement | null;
  const tools = () => screen.getByTestId("tools");

  it("measures the chat against its own model's memory, never the loaded model's", () => {
    show(holding("ready", B), `local:${B}`, ANSWERED);
    expect(meter()?.title).toBe("How much it can remember: 60 of 4,096 tokens used (fewer than 100 of about 3,000 words)");
    expect(tools().dataset.nCtx).toBe("4096");
    cleanup();
    // Model A is loaded: its 4,096 tokens say nothing about model B.
    show(holding("ready", A), `local:${B}`, ANSWERED);
    expect(meter()?.title).toBe("How much it can remember: 60 tokens used");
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
    expect(screen.getByRole("button", { name: "Thinking on" })).toBeTruthy();
    cleanup();
    show(holding("ready", A), `local:${B}`);
    expect(screen.queryByRole("button", { name: /^Thinking/ })).toBeNull();
  });
});
