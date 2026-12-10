// [0.4.0 A3] The buttons above the message box when the chat's model is not the one loaded.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { RuntimeStatus } from "../lib/types";

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  setChatModel: vi.fn(async () => undefined),
  loadLocalModel: vi.fn(async () => undefined),
  cancelPendingReload: vi.fn(async () => undefined),
  getChat: vi.fn(async () => undefined),
  listChats: vi.fn(async () => []),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { useApp } = await import("../store/app");
const { ModelGate } = await import("./ModelGate");

const A = "/models/a.gguf";
const B = "/models/b.gguf";

function runtime(state: RuntimeStatus["state"], modelPath: string | null): RuntimeStatus {
  return { state, modelPath } as RuntimeStatus;
}

const buttons = () => screen.queryAllByRole("button").map((b) => b.textContent);

function gate(over: Partial<Parameters<typeof ModelGate>[0]> = {}) {
  return render(<ModelGate modelRef={`local:${B}`} cantOpen={false} switching={false} {...over} />);
}

const pickModel = vi.fn(async () => undefined);
beforeEach(() => {
  pickModel.mockClear();
  useApp.setState({ runtime: runtime("ready", A), pickModel });
});
afterEach(cleanup);

describe("ModelGate", () => {
  // [0.5.0 E1.1] In a window made short by a zoom (480 px high at 150% is 320), the gate's rows, each
  // one or two lines long, left the message box no room: its Send button was under the window's
  // edge. Under 28rem high (no window at 100% is) the sentence that the message box says again
  // leaves the picture (a screen reader still has it), and the gate takes at most 35% of the
  // window's height and scrolls inside that; its padding leaves room for a button's focus ring,
  // which a scroller would cut.
  it("in a short window drops its sentence from the picture and takes at most 35% of the height", () => {
    gate();
    const classes = screen.getByRole("group", { name: "Model for this chat" }).className.split(/\s+/);
    expect(classes).toContain("max-h-[35vh]");
    expect(classes).toContain("overflow-y-auto");
    expect(classes).toContain("p-0.5");
    expect(classes).toContain("-m-0.5");
    expect(screen.getByText("b.gguf is not loaded.").className.split(/\s+/)).toContain("[@media(max-height:28rem)]:sr-only");
  });

  it("offers Load and Continue when another model is ready", () => {
    gate();
    expect(screen.getByRole("group", { name: "Model for this chat" })).toBeTruthy();
    expect(screen.getByText("b.gguf is not loaded.")).toBeTruthy();
    expect(buttons()).toEqual(["Load b.gguf", "Continue with a.gguf"]);
    fireEvent.click(screen.getByRole("button", { name: "Continue with a.gguf" }));
    expect(pickModel).toHaveBeenLastCalledWith(`local:${A}`);
    fireEvent.click(screen.getByRole("button", { name: "Load b.gguf" }));
    expect(pickModel).toHaveBeenLastCalledWith(`local:${B}`);
  });

  it("names catalog models by their catalog name, as the header does", () => {
    useApp.setState({
      modelOptions: [
        { ref: `local:${A}`, label: "a.gguf", source: "local", contextLength: null, friendlyName: "Model A" },
        { ref: `local:${B}`, label: "b.gguf", source: "local", contextLength: null, friendlyName: "Model B" },
      ],
    });
    try {
      gate();
      expect(screen.getByText("Model B is not loaded.")).toBeTruthy();
      expect(buttons()).toEqual(["Load Model B", "Continue with Model A"]);
    } finally {
      useApp.setState({ modelOptions: [] });
    }
  });

  it("offers Continue while the other model is starting, but not when it failed", () => {
    useApp.setState({ runtime: runtime("starting", A) });
    gate();
    expect(buttons()).toEqual(["Load b.gguf", "Continue with a.gguf"]);
    cleanup();
    useApp.setState({ runtime: runtime("failed", A) });
    gate();
    expect(buttons()).toEqual(["Load b.gguf"]);
  });

  it("offers only Load when nothing is loaded", () => {
    useApp.setState({ runtime: runtime("stopped", null) });
    gate();
    expect(buttons()).toEqual(["Load b.gguf"]);
  });

  it("is absent when the chat's own model is ready or loading or failed, for an endpoint chat, for a file this version cannot open, with no model, with no runtime, and while a switch to it runs", () => {
    const none = () => expect(document.querySelector("[data-model-gate]")).toBeNull();
    for (const state of ["ready", "starting", "failed"] as const) {
      useApp.setState({ runtime: runtime(state, B) });
      gate();
      none();
      cleanup();
    }
    useApp.setState({ runtime: runtime("ready", A) });
    gate({ modelRef: "remote:1:m" });
    none();
    cleanup();
    gate({ cantOpen: true });
    none();
    cleanup();
    gate({ modelRef: null });
    none();
    cleanup();
    gate({ switching: true });
    none();
    cleanup();
    useApp.setState({ runtime: null });
    gate();
    none();
  });

  it("names hidden characters as codes", () => {
    useApp.setState({ runtime: runtime("stopped", null) });
    gate({ modelRef: "local:/models/b‮gnp.gguf" });
    expect(screen.getByRole("button", { name: "Load b\\u{202E}gnp.gguf" })).toBeTruthy();
  });

  it("Continue sticks: the chat's model changes to the loaded one and nothing is loaded", async () => {
    // The real store: the chat on b, a loaded.
    const { pickModel: realPick } = await import("../store/app").then((m) => m.useApp.getInitialState());
    const chat = { id: 1, modelRef: `local:${B}` };
    useApp.setState({
      pickModel: realPick,
      activeChatId: 1,
      detail: { chat, messages: [] } as never,
      runtime: runtime("ready", A),
    });
    ipcMock.getChat.mockResolvedValue({ chat: { ...chat, modelRef: `local:${A}` }, messages: [] } as never);
    gate();
    await fireEvent.click(screen.getByRole("button", { name: "Continue with a.gguf" }));
    await vi.waitFor(() => expect(ipcMock.setChatModel).toHaveBeenCalledWith(1, `local:${A}`));
    expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
  });
});
