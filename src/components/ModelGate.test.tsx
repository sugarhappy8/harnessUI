// [0.5.0 B3.1, B3.2] The not-loaded card above the message box, gateShows, and middle-cut names.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { RuntimeStatus } from "../lib/types";
import { CHAT_WORDS } from "../lib/words";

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
const { ModelGate, gateFailed, gateShows } = await import("./ModelGate");

const A = "/models/a.gguf";
const B = "/models/b.gguf";
const LONG_A = "/models/Qwen3-Coder-Next-32B-Instruct-abliterated-uncensored-Q4_K_M.gguf";
const LONG_B = "/models/Qwen3-Coder-Next-32B-Instruct-abliterated-uncensored-Q5_K_M.gguf";

function runtime(state: RuntimeStatus["state"], modelPath: string | null): RuntimeStatus {
  return { state, modelPath, adjustments: [] as unknown[] } as RuntimeStatus;
}

const buttons = () => screen.queryAllByRole("button").map((b) => b.textContent);

function gate(over: Partial<Parameters<typeof ModelGate>[0]> = {}) {
  return render(<ModelGate modelRef={`local:${B}`} cantOpen={false} switching={false} {...over} />);
}

const pickModel = vi.fn(async () => undefined);
beforeEach(() => {
  pickModel.mockClear();
  useApp.setState({ runtime: runtime("ready", A), pickModel, modelOptions: [] });
});
afterEach(cleanup);

describe("ModelGate (0.5.0 B3.1, B3.2)", () => {
  it("B3: says which model the chat uses, with one Load it button", () => {
    useApp.setState({ runtime: runtime("stopped", null) });
    gate();
    const group = screen.getByRole("group", { name: "Model for this chat" });
    expect(group.className).toContain("slab");
    expect(group.querySelector("[aria-hidden='true']")).toBeTruthy();
    expect(group.textContent).toContain("This chat uses b.gguf.");
    expect(buttons()).toEqual(["Load it"]);
    const loadBtn = screen.getByRole("button", { name: "Load it" });
    expect(loadBtn.classList.contains("btn-primary")).toBe(true);
    expect(loadBtn.getAttribute("data-tip")).toBe(CHAT_WORDS.modelGate.loadHintFree("b.gguf"));
    fireEvent.click(loadBtn);
    expect(pickModel).toHaveBeenLastCalledWith(`local:${B}`);
  });

  it("B3: offers Use X instead as a link when another model is loaded", () => {
    // Another model ready.
    gate();
    expect(buttons()).toEqual(["Load it", "Use a.gguf instead"]);
    const loadBtn = screen.getByRole("button", { name: "Load it" });
    expect(loadBtn.getAttribute("data-tip")).toBe(CHAT_WORDS.modelGate.loadHint("b.gguf"));
    const insteadBtn = screen.getByRole("button", { name: "Use a.gguf instead" });
    expect(insteadBtn.classList.contains("underline")).toBe(true);
    expect(insteadBtn.classList.contains("btn-primary")).toBe(false);
    fireEvent.click(insteadBtn);
    expect(pickModel).toHaveBeenLastCalledWith(`local:${A}`);
    cleanup();

    // Another model starting.
    useApp.setState({ runtime: runtime("starting", A) });
    gate();
    expect(buttons()).toEqual(["Load it", "Use a.gguf instead"]);
    cleanup();

    // Another model failed: Load it only.
    useApp.setState({ runtime: runtime("failed", A) });
    gate();
    expect(buttons()).toEqual(["Load it"]);
  });

  it("B3: gateShows agrees with the card in every state", () => {
    const cases: Array<{
      name: string;
      modelRef: string | null;
      rt: RuntimeStatus | null;
      cantOpen: boolean;
      switching: boolean;
      expected: boolean;
    }> = [
      { name: "stopped", modelRef: `local:${B}`, rt: runtime("stopped", null), cantOpen: false, switching: false, expected: true },
      { name: "other ready", modelRef: `local:${B}`, rt: runtime("ready", A), cantOpen: false, switching: false, expected: true },
      { name: "other starting", modelRef: `local:${B}`, rt: runtime("starting", A), cantOpen: false, switching: false, expected: true },
      { name: "other failed", modelRef: `local:${B}`, rt: runtime("failed", A), cantOpen: false, switching: false, expected: true },
      { name: "own ready", modelRef: `local:${B}`, rt: runtime("ready", B), cantOpen: false, switching: false, expected: false },
      { name: "own starting", modelRef: `local:${B}`, rt: runtime("starting", B), cantOpen: false, switching: false, expected: false },
      { name: "own failed", modelRef: `local:${B}`, rt: runtime("failed", B), cantOpen: false, switching: false, expected: false },
      { name: "stopping", modelRef: `local:${B}`, rt: runtime("stopping", B), cantOpen: false, switching: false, expected: false },
      { name: "endpoint", modelRef: "remote:1:m", rt: runtime("ready", A), cantOpen: false, switching: false, expected: false },
      { name: "cantOpen", modelRef: `local:${B}`, rt: runtime("ready", A), cantOpen: true, switching: false, expected: false },
      { name: "no model", modelRef: null, rt: runtime("ready", A), cantOpen: false, switching: false, expected: false },
      { name: "switching", modelRef: `local:${B}`, rt: runtime("ready", A), cantOpen: false, switching: true, expected: false },
      { name: "no runtime", modelRef: `local:${B}`, rt: null, cantOpen: false, switching: false, expected: false },
    ];
    for (const c of cases) {
      expect(gateShows(c.modelRef, c.rt, c.cantOpen, c.switching), c.name).toBe(c.expected);
      useApp.setState({ runtime: c.rt });
      gate({ modelRef: c.modelRef, cantOpen: c.cantOpen, switching: c.switching });
      expect(document.querySelector("[data-model-gate]") !== null, c.name).toBe(c.expected);
      // The chat's own model that did not load has its own card in the same place.
      expect(document.querySelector("[data-gate-failed]") !== null, c.name).toBe(gateFailed(c.modelRef, c.rt));
      expect(gateFailed(c.modelRef, c.rt), c.name).toBe(c.name === "own failed");
      cleanup();
    }
  });

  it("the chat's own model that did not load: why, and every way on, Try again only where it can work", () => {
    const why = "Not enough memory for this model.";
    useApp.setState({ runtime: { ...runtime("failed", B), error: { code: "load_failed", message: why, nextStep: "", details: "" } } });
    gate();
    expect(screen.getByRole("alert").textContent).toContain("b.gguf did not load");
    expect(document.querySelector("[data-gate-why]")?.textContent).toBe(why);
    expect(buttons()).toEqual(["Model settings…", "Choose another model", "Try again"]);
    const asked = vi.fn();
    window.addEventListener("app:choose-model", asked);
    fireEvent.click(screen.getByRole("button", { name: "Choose another model" }));
    window.removeEventListener("app:choose-model", asked);
    expect(asked).toHaveBeenCalledTimes(1);
    cleanup();

    // A file no second try can open: the other model is the main way on.
    useApp.setState({ runtime: { ...runtime("failed", B), loadFailure: { code: "model_file_invalid" } as RuntimeStatus["loadFailure"] } });
    gate();
    expect(buttons()).toEqual(["Model settings…", "Choose another model"]);
    expect(screen.getByRole("button", { name: "Choose another model" }).className).toContain("btn-primary");
  });

  // B3: retargeted to "This chat uses Model B." and "Use Model A instead".
  it("names catalog models by their catalog name, as the header does", () => {
    useApp.setState({
      modelOptions: [
        { ref: `local:${A}`, label: "a.gguf", source: "local", contextLength: null, friendlyName: "Model A" },
        { ref: `local:${B}`, label: "b.gguf", source: "local", contextLength: null, friendlyName: "Model B" },
      ],
    });
    gate();
    expect(screen.getByRole("group", { name: "Model for this chat" }).textContent).toContain("This chat uses Model B.");
    expect(buttons()).toEqual(["Load it", "Use Model A instead"]);
  });

  // B3: retargeted to hidden code in the card's sentence.
  it("names hidden characters as codes", () => {
    useApp.setState({ runtime: runtime("stopped", null) });
    gate({ modelRef: "local:/models/b\u202Egnp.gguf" });
    expect(screen.getByRole("group", { name: "Model for this chat" }).textContent).toContain("b\\u{202E}gnp.gguf");
  });

  // B3: retargeted to "Use a.gguf instead".
  it("Continue sticks: the chat's model changes to the loaded one and nothing is loaded", async () => {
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
    fireEvent.click(screen.getByRole("button", { name: "Use a.gguf instead" }));
    await vi.waitFor(() => expect(ipcMock.setChatModel).toHaveBeenCalledWith(1, `local:${A}`));
    expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
  });

  it("B3: cuts a long file name in its middle, keeps the whole name as its title and for a screen reader", () => {
    const fullB = LONG_B.split("/").pop()!;
    const fullA = LONG_A.split("/").pop()!;
    useApp.setState({ runtime: runtime("ready", LONG_A) });
    gate({ modelRef: `local:${LONG_B}` });

    const line = document.querySelector("[data-cut='gate']") as HTMLElement;
    const drawn = line.querySelector('[aria-hidden="true"]:not([data-cut-sizer])') as HTMLElement;
    expect(drawn.textContent).toMatch(/^Qwen3-Co/);
    expect(drawn.textContent).toMatch(/Q5_K_M\.gguf$/);
    expect(drawn.textContent).toContain("…");
    expect(line.getAttribute("title")).toBe(fullB);
    expect(line.querySelector(".sr-only")?.textContent).toBe(fullB);

    const otherLine = document.querySelector("[data-cut='gate-other']") as HTMLElement;
    const otherDrawn = otherLine.querySelector('[aria-hidden="true"]:not([data-cut-sizer])') as HTMLElement;
    expect(otherDrawn.textContent).toMatch(/^Qwen3-Co/);
    expect(otherDrawn.textContent).toMatch(/Q4_K_M\.gguf$/);
    expect(otherDrawn.textContent).toContain("…");
    expect(otherLine.querySelector(".sr-only")?.textContent).toBe(fullA);
  });

  it("B3: the tooltip over the other model's name in Use X instead is the link's own", () => {
    const fullA = LONG_A.split("/").pop()!;
    useApp.setState({ runtime: runtime("ready", LONG_A) });
    gate({ modelRef: `local:${LONG_B}` });
    const otherLine = document.querySelector("[data-cut='gate-other']") as HTMLElement;
    expect(otherLine.hasAttribute("title")).toBe(false);
    const drawn = otherLine.querySelector('[aria-hidden="true"]:not([data-cut-sizer])') as HTMLElement;
    const tipHost = drawn.closest("[data-tip]") as HTMLElement;
    expect(tipHost.tagName).toBe("BUTTON");
    expect(tipHost.getAttribute("data-tip")).toBe(CHAT_WORDS.modelGate.continueHint(fullA));
  });

  it("B6: after Load it, the card shows the load's stage and percent until the model is ready", async () => {
    useApp.setState({ runtime: runtime("stopped", null), activeChatId: 1 });
    const view = gate();
    fireEvent.click(screen.getByRole("button", { name: "Load it" }));
    // Switching before runtime enters starting: card stays without blinking.
    view.rerender(<ModelGate modelRef={`local:${B}`} cantOpen={false} switching={true} />);
    expect(document.querySelector("[data-gate-loading]")).toBeTruthy();
    expect(screen.getByRole("group", { name: "Model for this chat" }).textContent).toContain("Loading b.gguf");

    // Runtime enters starting with stage and progress.
    useApp.setState({
      runtime: { state: "starting", modelPath: B, progress: 0.45, loadStage: { kind: "readingModel" } } as RuntimeStatus,
    });
    view.rerender(<ModelGate modelRef={`local:${B}`} cantOpen={false} switching={false} />);
    expect(document.querySelector("[data-gate-loading]")).toBeTruthy();
    expect(document.querySelector("[data-gate-stage]")?.textContent).toContain("45%");
    expect(document.querySelector("[data-gate-stage]")?.textContent).toContain("Reading the model file");

    // Ready: card goes away.
    useApp.setState({ runtime: runtime("ready", B) });
    view.rerender(<ModelGate modelRef={`local:${B}`} cantOpen={false} switching={false} />);
    expect(document.querySelector("[data-model-gate]")).toBeNull();
  });

  it("B6: a load started elsewhere does not bring the card back", () => {
    useApp.setState({
      runtime: { state: "starting", modelPath: B, progress: 0.45, loadStage: { kind: "readingModel" } } as RuntimeStatus,
      activeChatId: 1,
    });
    gate();
    expect(document.querySelector("[data-model-gate]")).toBeNull();
  });
});
