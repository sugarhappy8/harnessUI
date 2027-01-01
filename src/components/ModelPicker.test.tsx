import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ModelOption, RuntimeStatus } from "../lib/types";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  modelLoadInfo: vi.fn(),
  modelBusy: vi.fn(),
  unloadModel: vi.fn(),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const { ModelPicker } = await import("./ModelPicker");
const { clearModelFitCache } = await import("./models/fitCache");
const { useApp } = await import("../store/app");
const { useConnect } = await import("../store/connect");
const { answerQuestion, registerQuestionHost, useQuestion } = await import("../store/modelChange");

async function openMenu() {
  await act(async () => {
    render(<ModelPicker />);
  });
  await act(async () => {
    fireEvent.keyDown(screen.getByRole("button", { name: "Model for this chat" }), { key: "Enter" });
  });
}

describe("ModelPicker: a gear on each local model", () => {
  const pickModel = vi.fn(async () => undefined);
  beforeEach(() => {
    vi.clearAllMocks();
    useApp.setState({
      detail: null,
      pickModel,
      refreshModelOptions: async () => undefined,
      modelOptions: [
        { ref: "local:/models/b.gguf", label: "b.gguf", source: "local", contextLength: null },
        { ref: "provider:1:x", label: "x", source: "provider", contextLength: null },
      ],
    });
  });
  afterEach(cleanup);

  it("opens Settings for this model from the gear, without picking the model", async () => {
    const opened = vi.fn();
    window.addEventListener("app:open-model-settings", opened);
    await openMenu();
    const gears = screen.getAllByRole("menuitem", { name: /^Settings for this model/ });
    expect(gears).toHaveLength(1);
    expect(gears[0]?.getAttribute("aria-label")).toBe("Settings for this model: b.gguf");
    await act(async () => {
      fireEvent.click(gears[0] as HTMLElement);
    });
    expect((opened.mock.calls[0]?.[0] as CustomEvent).detail).toBe("/models/b.gguf");
    expect(pickModel).not.toHaveBeenCalled();
    window.removeEventListener("app:open-model-settings", opened);
  });

  // [0.3.0 F7] The header's "Choose another model" (after a load that cannot work) opens this menu.
  it("opens when the header asks for another model, and reads the list again", async () => {
    const refresh = vi.fn(async () => undefined);
    useApp.setState({ refreshModelOptions: refresh });
    await act(async () => {
      render(<ModelPicker />);
    });
    expect(screen.queryByRole("menu")).toBeNull();
    refresh.mockClear();
    await act(async () => {
      window.dispatchEvent(new Event("app:choose-model"));
    });
    expect(screen.getByRole("menu")).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "b.gguf" })).toBeTruthy();
    expect(refresh).toHaveBeenCalledTimes(1);
    // It closes as it does after a click on its own button.
    await act(async () => {
      fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  // [0.3.0 F7] A file the app refused is on the list afterwards, dimmed: the list is read again
  // once the pick is over, so the header and the menu say so without the menu being reopened.
  it("reads the list again after Open a GGUF file…, whether the file loaded or was refused", async () => {
    const refresh = vi.fn(async () => undefined);
    const openModelFile = vi.fn(async () => undefined);
    useApp.setState({ refreshModelOptions: refresh, openModelFile });
    await openMenu();
    refresh.mockClear();
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: "Open a GGUF file…" }));
    });
    expect(openModelFile).toHaveBeenCalledTimes(1);
    expect(refresh).toHaveBeenCalledTimes(1);
  });

  // B3.2: retargeted to middle-cut CutName (room 40 in jsdom).
  it("is as wide as the model's name up to 18rem, with the whole name as its tooltip (header-layout)", async () => {
    const name = "Qwen3-Coder-30B-A3B-Instruct-UD-Q4_K_XL.gguf";
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: `local:/models/${name}`,
          systemPrompt: null,
          leafMessageId: null,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [],
        summary: null,
      },
    });
    await act(async () => {
      render(<ModelPicker />);
    });
    const button = screen.getByRole("button", { name: "Model for this chat" });
    expect(button.getAttribute("data-tip")).toBe(name);
    expect(button.className.split(" ")).toContain("min-w-[7rem]");
    const shown = button.querySelector("[data-model-name]") as HTMLElement;
    expect(shown.getAttribute("data-cut")).toBe("chip");
    expect(shown.getAttribute("title")).toBe(name);
    const drawn = shown.querySelector('[aria-hidden="true"]:not([data-cut-sizer])') as HTMLElement;
    expect(drawn.textContent).toMatch(/^Qwen3-Coder/);
    expect(drawn.textContent).toMatch(/\.gguf$/);
    expect(drawn.textContent).toContain("…");
  });

  it("B3: the chip cuts a long name in its middle, whole in its tooltip", async () => {
    const name = "Qwen3-Coder-Next-32B-Instruct-abliterated-uncensored-Q5_K_M.gguf";
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: `local:/models/${name}`,
          systemPrompt: null,
          leafMessageId: null,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [],
        summary: null,
      },
    });
    await act(async () => {
      render(<ModelPicker />);
    });
    const shown = document.querySelector("[data-model-name]") as HTMLElement;
    const drawn = shown.querySelector('[aria-hidden="true"]:not([data-cut-sizer])') as HTMLElement;
    expect(drawn.textContent).toContain("…");
    expect(drawn.textContent).toMatch(/Q5_K_M\.gguf$/);
    expect(shown.getAttribute("title")).toBe(name);
  });

  it("B3: over a catalog model's name, the tooltip is still the file's name", async () => {
    useApp.setState({
      modelOptions: [
        { ref: "local:/models/a.gguf", label: "a.gguf", source: "local", contextLength: null, friendlyName: "Fancy 4B" },
      ],
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: "local:/models/a.gguf",
          systemPrompt: null,
          leafMessageId: null,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [],
        summary: null,
      },
    });
    await act(async () => {
      render(<ModelPicker />);
    });
    const drawn = screen.getByText("Fancy 4B");
    expect(drawn.closest("[title]")?.getAttribute("title")).toBe("a.gguf");
  });

  it("still picks a model by its name", async () => {
    await openMenu();
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: "b.gguf" }));
    });
    expect(pickModel).toHaveBeenCalledWith("local:/models/b.gguf");
  });
});

// [0.3.0 C4] The trigger is Studio's model chip: a soft pill, 32 pixels high, with a dot that
// says whether the chat's model is loaded. The dot is always there for a chosen model and one
// size, so the chip does not change width as the model loads.
describe("ModelPicker: the trigger looks like Studio's model chip (0.3.0)", () => {
  const A = "/models/a.gguf";
  function show(modelRef: string | null, runtime: Partial<RuntimeStatus> | null, friendlyName?: string, chatOpen = modelRef !== null) {
    useApp.setState({
      runtime: runtime as RuntimeStatus | null,
      pickModel: async () => undefined,
      refreshModelOptions: async () => undefined,
      modelOptions: [
        { ref: `local:${A}`, label: "a.gguf", source: "local", contextLength: null, friendlyName },
        { ref: "provider:1:x", label: "x", source: "provider", contextLength: null },
      ],
      detail:
        !chatOpen
          ? null
          : {
              chat: {
                id: 1,
                title: "t",
                modelRef: modelRef as string,
                systemPrompt: null,
                leafMessageId: null,
                createdAt: 0,
                updatedAt: 0,
                thinking: false,
                workingFolder: null,
              },
              messages: [],
              summary: null,
            },
    });
    render(<ModelPicker />);
    const button = screen.getByRole("button", { name: "Model for this chat" });
    return { button, dot: button.querySelector("[data-model-dot]") as HTMLElement | null };
  }
  afterEach(() => {
    cleanup();
    useApp.setState({ runtime: null, detail: null });
  });

  it("is a soft pill as high as the header's buttons, with the one focus ring", () => {
    const { button } = show(`local:${A}`, { state: "ready", modelPath: A });
    for (const c of ["chip", "h-8", "rounded-full", "min-w-[7rem]", "max-w-[18rem]", "focus-visible:ring-2"]) {
      expect(button.className.split(" "), c).toContain(c);
    }
    // The pill is the chip, not a box: no corner radius of a box, no surface, no shadow.
    expect(button.className).not.toMatch(/(^| )(rounded-lg|bg-surface|shadow-soft)( |$)/);
    // [0.3.0 C4 fix 1] Its edge: a hairline in the border colour, so the soft pill reads on
    // today's page and on Studio's grey (its ground alone stood about 1.06 to 1 on the grey), in
    // both themes; the surface with the soft shadow added nothing in the dark theme.
    for (const c of ["border", "border-border"]) expect(button.className.split(" "), c).toContain(c);
    // A name cut short starts beside the dot all the same: a button centres its words, which put
    // what was left of the cut line on both sides of the name.
    expect(button.className.split(" ")).toContain("text-left");
    // The dot says nothing to a screen reader and adds nothing to the button's text.
    expect(button.textContent).toBe("a.gguf");
  });

  it("has a green dot while the chat's model is loaded and ready, a red one when it did not load, a grey one otherwise", () => {
    const sized = (dot: HTMLElement | null) => {
      expect(dot?.getAttribute("aria-hidden")).toBe("true");
      for (const c of ["size-2", "shrink-0", "rounded-full"]) expect(dot?.className.split(" "), c).toContain(c);
      return dot?.className.split(" ").filter((c) => c.startsWith("bg-"));
    };
    expect(sized(show(`local:${A}`, { state: "ready", modelPath: A }).dot)).toEqual(["bg-success"]);
    cleanup();
    expect(sized(show(`local:${A}`, { state: "failed", modelPath: A }).dot)).toEqual(["bg-danger"]);
    cleanup();
    // Loading is not loaded yet; another chat's model and no model are not either.
    // The grey is the muted colour at three quarters: at least 3 to 1 against the chip in both
    // themes (measured in the preview harness: 3.2 in light, 3.9 in dark), so the dot is in sight
    // while it says "not loaded". At 40% it was 1.8 and 2.1.
    for (const runtime of [
      { state: "starting", modelPath: A },
      { state: "ready", modelPath: "/models/b.gguf" },
      { state: "stopped", modelPath: null },
      null,
    ] as const) {
      expect(sized(show(`local:${A}`, runtime).dot), JSON.stringify(runtime)).toEqual(["bg-fg-muted/75"]);
      cleanup();
    }
  });

  it("has the accent's dot for an endpoint's model, which nothing here loads, and none before a model is chosen", () => {
    const remote = show("provider:1:x", { state: "ready", modelPath: A });
    expect(remote.dot?.className.split(" ").filter((c) => c.startsWith("bg-"))).toEqual(["bg-accent"]);
    cleanup();
    const none = show(null, { state: "stopped", modelPath: null });
    expect(none.dot).toBeNull();
    expect(none.button.textContent).toBe("Choose a model");
  });

  it("names the loaded model, with a dot, when no chat is open", () => {
    const loaded = show(null, { state: "ready", modelPath: A });
    expect(loaded.button.textContent).toBe("a.gguf");
    expect(loaded.dot?.className).toContain("bg-success");
    cleanup();
    const starting = show(null, { state: "starting", modelPath: A });
    expect(starting.button.textContent).toBe("a.gguf");
    expect(starting.dot?.className).toContain("bg-fg-muted/75");
  });

  it("keeps 'Choose a model' for an open chat with no model while one is loaded", () => {
    const open = show(null, { state: "ready", modelPath: A }, undefined, true);
    expect(open.button.textContent).toBe("Choose a model");
    expect(open.dot).toBeNull();
  });

  it("shows a catalog model's name with its file name as the tooltip", () => {
    const { button } = show(`local:${A}`, { state: "ready", modelPath: A }, "Fancy 4B");
    expect(button.textContent).toBe("Fancy 4B");
    expect(button.getAttribute("data-tip")).toBe("a.gguf");
  });
});

describe("ModelPicker: a model this version can't open yet", () => {
  const pickModel = vi.fn(async () => undefined);
  beforeEach(() => {
    vi.clearAllMocks();
    useApp.setState({
      detail: null,
      pickModel,
      refreshModelOptions: async () => undefined,
      modelOptions: [
        { ref: "local:/models/ok.gguf", label: "ok.gguf", source: "local", contextLength: null },
        { ref: "local:/models/new.gguf", label: "new.gguf", source: "local", contextLength: null, cantOpen: true },
      ],
    });
  });
  afterEach(cleanup);

  /** The Installed row switches Use off and says why; the picker listed the same model with no
   *  hint, and choosing it stopped the working model and failed. */
  it("says so beside its name and does not pick it", async () => {
    await openMenu();
    const items = screen.getAllByRole("menuitem").filter((el) => !/^Settings for this model/.test(el.getAttribute("aria-label") ?? ""));
    const dim = items.find((el) => el.textContent?.includes("new.gguf"));
    expect(dim?.textContent).toContain("can't be used");
    expect(dim?.getAttribute("aria-disabled")).toBe("true");
    await act(async () => {
      fireEvent.click(dim as HTMLElement);
    });
    expect(pickModel).not.toHaveBeenCalled();
    const ok = items.find((el) => el.textContent?.includes("ok.gguf"));
    expect(ok?.textContent).not.toContain("can't be used");
    expect(ok?.getAttribute("aria-disabled")).toBeNull();
    // Its settings stay reachable: they say why.
    expect(screen.getByRole("menuitem", { name: "Settings for this model: new.gguf" })).toBeTruthy();
  });

  // Fix round 1: the row's reason was a sentence of its own ("… Its settings say why."), and only
  // a tooltip. It is the one sentence the model's page, the chat header and its Installed row
  // say for that file, and a screen reader is told it as the row's description.
  it("says the reason the model's page says, where a screen reader finds it", async () => {
    useApp.setState({
      modelOptions: [
        { ref: "local:/models/ok.gguf", label: "ok.gguf", source: "local", contextLength: null },
        { ref: "local:/models/new.gguf", label: "new.gguf", source: "local", contextLength: null, cantOpen: true },
        { ref: "local:/models/early.gguf", label: "early.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "layout" },
        { ref: "local:/models/whisper.gguf", label: "whisper.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "speech" },
        { ref: "local:/models/kokoro.gguf", label: "kokoro.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "voice" },
        { ref: "local:/models/flux.gguf", label: "flux.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "picture" },
      ],
    });
    await openMenu();
    const rows = screen
      .getAllByRole("menuitem")
      .filter((el) => !/^Settings for this model/.test(el.getAttribute("aria-label") ?? "") && el.textContent !== "Open Voice");
    const row = (name: string) => rows.find((el) => el.textContent?.includes(name)) as HTMLElement;
    for (const [name, reason] of [
      ["new.gguf", "This version can't open this model yet"],
      ["early.gguf", "This file is in an early layout"],
      ["whisper.gguf", "This is a speech or sound model"],
      ["kokoro.gguf", "This is a voice model"],
      ["flux.gguf", "This is a picture or video model"],
    ] as const) {
      const dim = row(name);
      expect(dim.getAttribute("title"), name).toBe(reason);
      // The description a screen reader reads after the row's name: text that is in the page.
      const described = document.getElementById(dim.getAttribute("aria-describedby") ?? "");
      expect(described?.textContent, name).toBe(reason);
      expect(described?.className, name).toContain("sr-only");
      // The words in sight stay as they were, and the name is the file's.
      expect(dim.textContent, name).toContain("· can't be used");
      expect(dim.textContent, name).not.toContain(reason);
    }
    expect(document.body.textContent).not.toContain("Its settings say why");
    // A model that opens has no description, and its tooltip is where the file is.
    const ok = row("ok.gguf");
    expect(ok.getAttribute("aria-describedby")).toBeNull();
    expect(ok.getAttribute("title")).toBe("/models/ok.gguf");
  });

  // 0.3.0 Voice: a voice model is not picked for the chat, and its row offers Voice instead.
  it("offers Open Voice beside a voice model, and only there", async () => {
    useApp.setState({
      modelOptions: [
        { ref: "local:/models/ok.gguf", label: "ok.gguf", source: "local", contextLength: null },
        { ref: "local:/models/whisper.gguf", label: "whisper.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "speech" },
        { ref: "local:/models/kokoro.gguf", label: "kokoro.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "voice" },
      ],
    });
    await openMenu();
    const open = screen.getAllByRole("menuitem", { name: "Open Voice: kokoro.gguf" });
    expect(open).toHaveLength(1);
    expect(screen.queryByRole("menuitem", { name: /Open Voice: (ok|whisper)/ })).toBeNull();
    const asked = vi.fn();
    window.addEventListener("app:open-voice", asked);
    await act(async () => {
      fireEvent.click(open[0]!);
    });
    window.removeEventListener("app:open-voice", asked);
    expect(asked).toHaveBeenCalledTimes(1);
    expect((asked.mock.calls[0]![0] as CustomEvent).detail).toBe("models");
    expect(screen.queryByRole("menu")).toBeNull();
  });
});

describe("ModelPicker: facts, fit cache and fixed width (0.6.0 B11)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    clearModelFitCache();
    ipcMock.modelLoadInfo.mockReset();
    useApp.setState({
      detail: null,
      pickModel: vi.fn(async () => undefined),
      refreshModelOptions: async () => undefined,
      modelOptions: [],
    });
  });
  afterEach(() => {
    cleanup();
    clearModelFitCache();
    vi.useRealTimers();
  });

  const fitResponse = (verdict: "green" | "yellow" | "red", tooLarge = false) => ({
    fit: verdict,
    tooLarge,
  });

  it("B11: a local row's second line says Q4_K_M · 5.2 GB and the fit once read", async () => {
    ipcMock.modelLoadInfo.mockResolvedValue(fitResponse("green"));
    useApp.setState({
      modelOptions: [
        {
          ref: "local:/models/qwen.gguf",
          label: "qwen.gguf",
          friendlyName: "Qwen3-8B",
          source: "local",
          contextLength: null,
          quant: "Q4_K_M",
          sizeBytes: 5_200_000_000,
        },
      ],
    });
    await openMenu();
    await vi.waitFor(() => {
      const facts = document.querySelector("[data-model-facts]");
      expect(facts?.textContent).toContain("Q4_K_M · 5.2 GB");
      expect(facts?.textContent).toContain("Fits");
      expect(facts?.querySelector("[data-fit-pip='green']")).toBeTruthy();
    });
  });

  it("B11: fits are read once when the menu opens and kept for 60 seconds", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(100_000));
    ipcMock.modelLoadInfo.mockResolvedValue(fitResponse("yellow"));
    useApp.setState({
      modelOptions: [
        {
          ref: "local:/models/a.gguf",
          label: "a.gguf",
          source: "local",
          contextLength: null,
          quant: "Q4_K_M",
          sizeBytes: 4_000_000_000,
        },
      ],
    });
    await openMenu();
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledTimes(1);

    // Close and reopen within 60 s: cached, no second read.
    await act(async () => {
      fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    });
    vi.advanceTimersByTime(30_000);
    await act(async () => {
      fireEvent.keyDown(screen.getByRole("button", { name: "Model for this chat" }), { key: "Enter" });
    });
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledTimes(1);

    // Close and reopen after 60 s: cache expired, reads again.
    await act(async () => {
      fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    });
    vi.advanceTimersByTime(31_000);
    await act(async () => {
      fireEvent.keyDown(screen.getByRole("button", { name: "Model for this chat" }), { key: "Enter" });
    });
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledTimes(2);
  });

  it("B11: no fit is read for a file this version can't open", async () => {
    ipcMock.modelLoadInfo.mockResolvedValue(fitResponse("green"));
    useApp.setState({
      modelOptions: [
        { ref: "local:/models/ok.gguf", label: "ok.gguf", source: "local", contextLength: null },
        { ref: "local:/models/bad.gguf", label: "bad.gguf", source: "local", contextLength: null, cantOpen: true },
      ],
    });
    await openMenu();
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledTimes(1);
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledWith("/models/ok.gguf");
  });

  it("B11: the menu is 22.5rem wide and a long name is cut in its middle with the full name as its title", async () => {
    const longName = "Qwen3-Coder-Next-32B-Instruct-abliterated-uncensored-Q5_K_M.gguf";
    ipcMock.modelLoadInfo.mockResolvedValue(fitResponse("red", true));
    useApp.setState({
      modelOptions: [{ ref: `local:/models/${longName}`, label: longName, source: "local", contextLength: null }],
    });
    await openMenu();
    const menu = screen.getByRole("menu");
    expect(menu.className).toContain("w-[22.5rem]");
    expect(menu.className).toContain("max-w-[calc(100vw-1rem)]");
    const cut = menu.querySelector("[data-cut='picker']") as HTMLElement;
    expect(cut).toBeTruthy();
    expect(cut.getAttribute("title")).toBe(longName);
    const drawn = cut.querySelector('[aria-hidden="true"]:not([data-cut-sizer])') as HTMLElement;
    expect(drawn.textContent).toContain("…");
    expect(drawn.textContent).toMatch(/Q5_K_M\.gguf$/);
    expect(cut.querySelector(".sr-only")?.textContent).toBe(longName);
  });

  it("D5.2b: shows measured speed on local models (single engine and multi-engine)", async () => {
    ipcMock.modelLoadInfo.mockResolvedValue(fitResponse("green"));
    useApp.setState({
      modelOptions: [
        {
          ref: "local:/models/one.gguf",
          label: "one.gguf",
          source: "local",
          contextLength: null,
          measuredSpeed: {
            entries: [{ backend: "vulkan", replyTps: 30, promptTps: 200, stale: false }],
            stale: false,
          },
        },
        {
          ref: "local:/models/two.gguf",
          label: "two.gguf",
          source: "local",
          contextLength: null,
          measuredSpeed: {
            entries: [
              { backend: "rocm", replyTps: 56, promptTps: 500, stale: false },
              { backend: "vulkan", replyTps: 48, promptTps: 400, stale: false },
            ],
            stale: false,
          },
        },
      ],
    });
    await openMenu();
    const menu = screen.getByRole("menu");
    expect(menu.textContent).toContain("on this computer");
    expect(menu.textContent).toContain("with ROCm");
    expect(menu.textContent).toContain("with Vulkan");
  });

  it("0.6.6: filters models inline when 4+ exist, marks active selection, and hands off zero-match queries to Hugging Face Browse", async () => {
    ipcMock.modelLoadInfo.mockResolvedValue(fitResponse("green"));
    useApp.setState({
      modelOptions: [
        { ref: "local:/models/qwen-7b.gguf", label: "qwen-7b.gguf", source: "local", contextLength: null },
        { ref: "local:/models/llama-8b.gguf", label: "llama-8b.gguf", source: "local", contextLength: null },
        { ref: "local:/models/gemma-9b.gguf", label: "gemma-9b.gguf", source: "local", contextLength: null },
        { ref: "provider:1:gpt-4o", label: "gpt-4o", source: "provider", contextLength: null },
      ],
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: "local:/models/qwen-7b.gguf",
          systemPrompt: null,
          leafMessageId: null,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [],
        summary: null,
      },
    });
    await openMenu();
    const menu = screen.getByRole("menu");
    const active = menu.querySelector("[data-selected='true']");
    expect(active?.textContent).toContain("qwen-7b.gguf");

    const filter = menu.querySelector("[data-model-picker-filter]") as HTMLInputElement;
    expect(filter).toBeTruthy();
    fireEvent.change(filter, { target: { value: "llama" } });
    expect(menu.textContent).toContain("llama-8b.gguf");
    expect(menu.textContent).not.toContain("gemma-9b.gguf");

    // Zero matches offers a direct handoff into Models → Browse prefilled with the query.
    const opened = vi.fn();
    window.addEventListener("app:open-models", opened);
    try {
      fireEvent.change(filter, { target: { value: "deepseek-r1" } });
      const handoff = screen.getByRole("menuitem", { name: /Search Hugging Face for/ });
      fireEvent.click(handoff);
      expect(opened).toHaveBeenCalledTimes(1);
      expect((opened.mock.calls[0]![0] as CustomEvent).detail).toEqual({
        tab: "browse",
        query: "deepseek-r1",
      });
    } finally {
      window.removeEventListener("app:open-models", opened);
    }
  });

  it("0.6.6: offers Browse models to download when no models are installed", async () => {
    useApp.setState({ modelOptions: [], detail: null });
    await openMenu();
    const opened = vi.fn();
    window.addEventListener("app:open-models", opened);
    try {
      fireEvent.click(screen.getByRole("menuitem", { name: "Browse models to download…" }));
      expect(opened).toHaveBeenCalledTimes(1);
      expect((opened.mock.calls[0]![0] as CustomEvent).detail).toBe("browse");
    } finally {
      window.removeEventListener("app:open-models", opened);
    }
  });
});

describe("ModelPicker: the filter, the keyboard and the pointer", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    clearModelFitCache();
    ipcMock.modelLoadInfo.mockResolvedValue({ fit: "green", tooLarge: false });
    useApp.setState({
      detail: null,
      pickModel: vi.fn(async () => undefined),
      refreshModelOptions: async () => undefined,
      modelOptions: ["a", "b", "c", "d"].map((n) => ({
        ref: `provider:1:${n}`,
        label: `model-${n}`,
        source: "provider" as const,
        contextLength: null,
      })),
    });
  });
  afterEach(cleanup);
  const filter = () => document.querySelector("[data-model-picker-filter]") as HTMLInputElement;
  const row = (name: string) => screen.getByRole("menuitem", { name });

  it("Up from the first row reaches the filter, and Down goes back to the first match", async () => {
    await openMenu();
    act(() => row("model-a").focus());
    // From the second row, Up is the menu's own.
    act(() => row("model-b").focus());
    fireEvent.keyDown(row("model-b"), { key: "ArrowUp" });
    expect(document.activeElement).not.toBe(filter());
    act(() => row("model-a").focus());
    fireEvent.keyDown(row("model-a"), { key: "ArrowUp" });
    expect(document.activeElement).toBe(filter());
    fireEvent.change(filter(), { target: { value: "model-c" } });
    fireEvent.keyDown(filter(), { key: "ArrowDown" });
    expect(document.activeElement).toBe(row("model-c"));
  });

  it("Escape clears the filter first, and closes the menu when it is empty", async () => {
    await openMenu();
    act(() => filter().focus());
    fireEvent.change(filter(), { target: { value: "model-c" } });
    await act(async () => {
      fireEvent.keyDown(filter(), { key: "Escape" });
    });
    expect(screen.getByRole("menu")).toBeTruthy();
    expect(filter().value).toBe("");
    await act(async () => {
      fireEvent.keyDown(filter(), { key: "Escape" });
    });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("the pointer over a row, or leaving it, does not take the focus from the filter", async () => {
    await openMenu();
    act(() => filter().focus());
    fireEvent.pointerMove(row("model-b"), { pointerType: "mouse" });
    expect(document.activeElement).toBe(filter());
    fireEvent.pointerOut(row("model-b"), { pointerType: "mouse", relatedTarget: document.body });
    expect(document.activeElement).toBe(filter());
    // Not typing: the row under the pointer is the chosen one, as before.
    act(() => row("model-a").focus());
    fireEvent.pointerMove(row("model-b"), { pointerType: "mouse" });
    expect(document.activeElement).toBe(row("model-b"));
  });
});

describe("ModelPicker: loading a model on a paired computer", () => {
  const load = vi.fn();
  beforeEach(() => {
    vi.clearAllMocks();
    useConnect.setState({
      loadOn: load,
      status: {
        devices: [
          {
            id: "d1",
            name: "Desk PC",
            link: { state: "connected", canLoad: [{ key: "k", name: "Big model", sizeGb: 20 }] },
          },
        ],
      } as never,
    });
    useApp.setState({
      detail: null,
      error: null,
      refreshModelOptions: async () => undefined,
      modelOptions: [
        { ref: "provider:9:x", label: "Desk PC", source: "computer", contextLength: null, deviceId: "d1", computerName: "Desk PC" },
      ],
    });
  });
  afterEach(() => {
    cleanup();
    useConnect.setState({ status: null });
    useApp.setState({ error: null });
  });

  it("the pointer resting on its row opens the submenu while the filter is being typed in; crossing it does not", async () => {
    useApp.setState((s) => ({
      modelOptions: [
        ...s.modelOptions,
        ...["a", "b", "c"].map((n) => ({ ref: `provider:1:${n}`, label: `model-${n}`, source: "provider" as const, contextLength: null })),
      ],
    }));
    await openMenu();
    const filter = document.querySelector("[data-model-picker-filter]") as HTMLInputElement;
    const opens = document.querySelector("[data-remote-load-trigger]")!;
    const other = screen.getByRole("menuitem", { name: "model-a" });
    act(() => filter.focus());
    vi.useFakeTimers();
    try {
      fireEvent.pointerMove(opens, { pointerType: "mouse" });
      act(() => void vi.advanceTimersByTime(50));
      fireEvent.pointerOut(opens, { pointerType: "mouse", relatedTarget: other });
      fireEvent.pointerMove(other, { pointerType: "mouse" });
      act(() => void vi.advanceTimersByTime(500));
      expect(opens.getAttribute("aria-expanded")).toBe("false");
      expect(document.activeElement).toBe(filter);

      fireEvent.pointerMove(opens, { pointerType: "mouse" });
      act(() => void vi.advanceTimersByTime(60));
      fireEvent.pointerMove(opens.firstElementChild!, { pointerType: "mouse" });
      act(() => void vi.advanceTimersByTime(60));
      expect(opens.getAttribute("aria-expanded")).toBe("true");
      expect(screen.getByRole("menuitem", { name: /Big model/ })).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });

  async function loadBig() {
    await openMenu();
    await act(async () => {
      fireEvent.click(document.querySelector("[data-remote-load-trigger]")!);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: /Big model/ }));
    });
    expect(load).toHaveBeenCalledWith("d1", "k");
  }

  it("says why the other computer refused, in words", async () => {
    load.mockResolvedValue({ ok: false, reason: "not_allowed" });
    await loadBig();
    const said = useApp.getState().error!;
    expect(said.message).toBe("The model did not load on Desk PC.");
    expect(said.nextStep).toContain("Desk PC isn't letting other computers load models on it.");
    expect(said.nextStep).not.toContain("not_allowed");
  });

  it("shows the other computer's own sentence, and an error of the request", async () => {
    load.mockResolvedValue({ ok: false, reason: "Desk PC is writing a reply. Try again when it's done." });
    await loadBig();
    expect(useApp.getState().error?.nextStep).toBe("Desk PC is writing a reply. Try again when it's done.");
    cleanup();
    load.mockRejectedValue({ code: "not_found", message: "Not found.", nextStep: "", details: "" });
    await loadBig();
    expect(useApp.getState().error?.code).toBe("not_found");
  });

  it("says nothing when it loaded", async () => {
    load.mockResolvedValue({ ok: true, reason: null });
    await loadBig();
    expect(useApp.getState().error).toBeNull();
  });
});

// [1.1.0 V5] Enter in the filter picks the first model drawn that can be opened, or offers to
// search Hugging Face when nothing matches, and the loaded local model's row has Unload.
describe("ModelPicker: Enter picks (1.1.0 V5)", () => {
  const pickModel = vi.fn(async () => undefined);
  // The store lists an endpoint first; the menu draws this computer's models above it.
  const OPTIONS: ModelOption[] = [
    { ref: "provider:1:qwen-online", label: "qwen-online", source: "provider", contextLength: null, place: "internet" },
    { ref: "local:/models/qwen-broken.gguf", label: "qwen-broken.gguf", source: "local", contextLength: null, cantOpen: true },
    { ref: "local:/models/llama.gguf", label: "llama.gguf", source: "local", contextLength: null },
    { ref: "local:/models/qwen-local.gguf", label: "qwen-local.gguf", source: "local", contextLength: null },
    { ref: "provider:9:desk", label: "zz-desk", source: "computer", contextLength: null, computerName: "Desk", disabledReason: "Can't be reached" },
    { ref: "provider:1:zz-net", label: "zz-net", source: "provider", contextLength: null, place: "localNetwork" },
  ];
  const opened = vi.fn();
  const filter = () => document.querySelector("[data-model-picker-filter]") as HTMLInputElement;
  /** Types `text` into the filter, which has the focus. */
  async function type(text: string) {
    await openMenu();
    act(() => filter().focus());
    fireEvent.change(filter(), { target: { value: text } });
  }
  /** Presses Enter in the filter; false when the key was taken (preventDefault). */
  async function enter(init: Record<string, unknown> = {}) {
    let notTaken = true;
    await act(async () => {
      notTaken = fireEvent.keyDown(filter(), { key: "Enter", ...init });
    });
    return notTaken;
  }

  beforeEach(() => {
    vi.clearAllMocks();
    clearModelFitCache();
    ipcMock.modelLoadInfo.mockReset(); // no fit in the rows' names
    useApp.setState({ detail: null, runtime: null, pickModel, refreshModelOptions: async () => undefined, modelOptions: OPTIONS });
    window.addEventListener("app:open-models", opened);
  });
  afterEach(() => {
    cleanup();
    window.removeEventListener("app:open-models", opened);
    useApp.setState({ runtime: null });
  });

  it("picks the first model drawn that can be opened, not the first in the store, and closes the menu", async () => {
    await type("qwen");
    // Drawn: the broken file (which cannot be opened), the local one, then the online one.
    expect(await enter(), "taken: the key does nothing else").toBe(false);
    expect(pickModel).toHaveBeenCalledTimes(1);
    expect(pickModel).toHaveBeenCalledWith("local:/models/qwen-local.gguf");
    expect(screen.queryByRole("menu")).toBeNull();
    await act(async () => void (await new Promise((resolve) => setTimeout(resolve, 0))));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Model for this chat" }));
  });

  it("picks once when Enter is held: the repeats on the button the focus returns to open nothing", async () => {
    await type("qwen");
    await enter();
    // The focus is back on the button while the key is still down.
    await act(async () => void (await new Promise((resolve) => setTimeout(resolve, 0))));
    const button = screen.getByRole("button", { name: "Model for this chat" });
    expect(document.activeElement).toBe(button);
    for (const key of ["Enter", " "]) {
      await act(async () => {
        fireEvent.keyDown(button, { key, repeat: true });
      });
      expect(screen.queryByRole("menu"), key).toBeNull();
    }
    expect(pickModel).toHaveBeenCalledTimes(1);
    // A held Tab still moves on, and a new press opens the menu.
    expect(fireEvent.keyDown(button, { key: "Tab", repeat: true })).toBe(true);
    await act(async () => {
      fireEvent.keyDown(button, { key: "Enter" });
    });
    expect(screen.getByRole("menu")).toBeTruthy();
  });

  it("presses no row with the repeats of a held Enter or Space, such as the one that opened the menu", async () => {
    await openMenu();
    const row = screen.getByRole("menuitem", { name: "llama.gguf" });
    for (const key of ["Enter", " "]) {
      await act(async () => {
        fireEvent.keyDown(row, { key, repeat: true });
      });
      expect(screen.getByRole("menu"), key).toBeTruthy();
    }
    expect(pickModel).not.toHaveBeenCalled();
    // A press of its own still picks.
    await act(async () => {
      fireEvent.keyDown(row, { key: "Enter" });
    });
    expect(pickModel).toHaveBeenCalledWith("local:/models/llama.gguf");
  });

  // Every group's rows say they are what Enter presses, not only this computer's.
  it.each([
    ["online", "qwen-online", "provider:1:qwen-online"],
    ["on this network", "zz-net", "provider:1:zz-net"],
    ["on a paired computer", "laptop", "provider:9:lap"],
  ])("picks a model %s when it is the only match", async (_where, text, ref) => {
    const paired: ModelOption = { ref: "provider:9:lap", label: "lap-model", source: "computer", contextLength: null, computerName: "Laptop" };
    useApp.setState({ modelOptions: [...OPTIONS, paired] });
    await type(text);
    await enter();
    expect(pickModel).toHaveBeenCalledTimes(1);
    expect(pickModel).toHaveBeenCalledWith(ref);
  });

  it("passes over a computer that cannot be reached", async () => {
    await type("zz");
    await enter();
    expect(pickModel).toHaveBeenCalledWith("provider:1:zz-net");
  });

  it("does nothing with an empty filter, or one with only spaces: nothing is loaded by accident", async () => {
    await type("");
    expect(await enter()).toBe(true);
    fireEvent.change(filter(), { target: { value: "   " } });
    expect(await enter()).toBe(true);
    expect(pickModel).not.toHaveBeenCalled();
    expect(opened).not.toHaveBeenCalled();
    expect(screen.getByRole("menu")).toBeTruthy();
  });

  it("opens Browse with the text typed when nothing matches", async () => {
    await type("deepseek-r1");
    expect(await enter()).toBe(false);
    expect(opened).toHaveBeenCalledTimes(1);
    expect((opened.mock.calls[0]![0] as CustomEvent).detail).toEqual({ tab: "browse", query: "deepseek-r1" });
    expect(pickModel).not.toHaveBeenCalled();
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("does nothing when the only matches cannot be opened: the row says why", async () => {
    await type("broken");
    await enter();
    expect(pickModel).not.toHaveBeenCalled();
    expect(opened).not.toHaveBeenCalled();
    expect(screen.getByRole("menu")).toBeTruthy();
  });

  it("does nothing on the Enter that ends an input method's word (WebKit: keyCode 229)", async () => {
    await type("qwen");
    expect(await enter({ isComposing: true })).toBe(true);
    expect(await enter({ keyCode: 229 })).toBe(true);
    expect(pickModel).not.toHaveBeenCalled();
    expect(screen.getByRole("menu")).toBeTruthy();
    await enter();
    expect(pickModel).toHaveBeenCalledTimes(1);
  });
});

describe("ModelPicker: Unload in the loaded model's row (1.1.0 V5)", () => {
  const A = "/models/a.gguf";
  const B = "/models/b.gguf";
  const pickModel = vi.fn(async () => undefined);
  const runtime = (state: RuntimeStatus["state"], modelPath: string | null) => ({ state, modelPath }) as RuntimeStatus;
  const unload = () => screen.getByRole("menuitem", { name: "Unload to free memory: b.gguf" });
  const tick = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 0))));
  let unhost: () => void = () => undefined;

  beforeEach(() => {
    vi.clearAllMocks();
    clearModelFitCache();
    ipcMock.modelLoadInfo.mockReset(); // no fit in the rows' names
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 0, modelChecks: 0, otherApps: 0 });
    ipcMock.unloadModel.mockResolvedValue(true);
    unhost = registerQuestionHost();
    useApp.setState({
      detail: null,
      error: null,
      pickModel,
      refreshModelOptions: async () => undefined,
      runtime: runtime("ready", B),
      modelOptions: [
        { ref: `local:${A}`, label: "a.gguf", source: "local", contextLength: null },
        { ref: `local:${B}`, label: "b.gguf", source: "local", contextLength: null },
        { ref: "provider:1:x", label: "x", source: "provider", contextLength: null },
      ],
    });
  });
  afterEach(() => {
    cleanup();
    unhost();
    useApp.setState({ runtime: null, error: null });
    useQuestion.setState({ question: null });
  });

  it("is on the loaded (or loading) local model's row only", async () => {
    for (const state of ["ready", "starting"] as const) {
      useApp.setState({ runtime: runtime(state, B) });
      await openMenu();
      expect(screen.getAllByRole("menuitem", { name: /^Unload / }), state).toHaveLength(1);
      expect(unload().textContent, state).toBe("Unload to free memory");
      // Directly under its model's row, which keeps the whole width of the menu for its words.
      expect(unload().previousElementSibling?.contains(screen.getByRole("menuitem", { name: "b.gguf" })), state).toBe(true);
      cleanup();
    }
    for (const now of [runtime("failed", B), runtime("stopped", B), runtime("stopped", null), runtime("ready", "/models/elsewhere.gguf"), null]) {
      useApp.setState({ runtime: now });
      await openMenu();
      expect(screen.queryByRole("menuitem", { name: /^Unload / }), JSON.stringify(now)).toBeNull();
      cleanup();
    }
  });

  it("unloads through unloadModel, at once when nothing uses the model, and picks nothing", async () => {
    await openMenu();
    const item = unload();
    await act(async () => {
      fireEvent.click(item);
    });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(useQuestion.getState().question).toBeNull();
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(true);
    expect(pickModel).not.toHaveBeenCalled();
  });

  it("asks first when the model is in use, and unloads as answered", async () => {
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    await openMenu();
    const item = unload();
    await act(async () => {
      fireEvent.click(item);
    });
    const question = useQuestion.getState().question!;
    expect(question.text).toBe("A reply is being written. Stop it and unload the model?");
    expect(question.choices.map((c) => c.label)).toEqual(["Unload when it ends", "Stop and unload"]);
    expect(ipcMock.unloadModel).not.toHaveBeenCalled();
    await act(async () => answerQuestion(question.id, "now"));
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(false);
  });

  it("is reached from the keyboard: Down past the row's gear, then Enter", async () => {
    await openMenu();
    const row = screen.getByRole("menuitem", { name: "b.gguf" });
    act(() => row.focus());
    fireEvent.keyDown(row, { key: "ArrowDown" });
    await tick();
    const gear = document.activeElement as HTMLElement;
    expect(gear.getAttribute("aria-label")).toBe("Settings for this model: b.gguf");
    fireEvent.keyDown(gear, { key: "ArrowDown" });
    await tick();
    const item = unload();
    expect(document.activeElement).toBe(item);
    act(() => item.focus());
    await act(async () => {
      fireEvent.keyDown(item, { key: "Enter" });
    });
    expect(ipcMock.unloadModel).toHaveBeenCalledTimes(1);
  });

  it("is not where typing its first letters in the menu lands, so a following Enter unloads nothing", async () => {
    await openMenu();
    const row = screen.getByRole("menuitem", { name: "a.gguf" });
    act(() => row.focus());
    for (const key of ["u", "n"]) {
      fireEvent.keyDown(document.activeElement!, { key });
      await tick();
    }
    expect(document.activeElement).not.toBe(unload());
    await act(async () => {
      fireEvent.keyDown(document.activeElement!, { key: "Enter" });
    });
    expect(ipcMock.unloadModel).not.toHaveBeenCalled();
  });

  it("says why when the model did not unload", async () => {
    ipcMock.unloadModel.mockRejectedValue({ code: "busy", message: "The model did not unload.", nextStep: "", details: "" });
    await openMenu();
    const item = unload();
    await act(async () => {
      fireEvent.click(item);
    });
    await tick();
    expect(useApp.getState().error?.message).toBe("The model did not unload.");
  });
});
