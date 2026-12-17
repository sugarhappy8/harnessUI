import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { CatalogSuggestion, FirstRunInfo, ModelBusy, RuntimeStatus } from "../lib/types";

const suggestion = (id: string, tested: boolean, over: Partial<CatalogSuggestion> = {}): CatalogSuggestion => ({
  id,
  name: id,
  repo: `org/${id}`,
  quant: "Q4_K_M",
  capabilities: ["tools"],
  license: "apache-2.0",
  summary: null,
  goodAt: ["coding"],
  totalBytes: 2e9,
  memoryNeeded: 3e9,
  recommendedCtx: 8192,
  tierGb: 8,
  fits: true,
  tested,
  installed: false,
  ...over,
});

let info: FirstRunInfo;

const ipcMock = vi.hoisted(() => ({
  firstRunInfo: vi.fn(async () => info),
  importModel: vi.fn(async (path: string) => ({ id: 7, path })),
  completeFirstRun: vi.fn(async () => undefined),
  modelBusy: vi.fn<() => Promise<ModelBusy>>(async () => ({ chatTurns: 0, modelChecks: 0, otherApps: 0 })),
  loadLocalModel: vi.fn<(path: string, s?: unknown, w?: boolean) => Promise<boolean>>(async () => true),
  setChatModel: vi.fn(async () => undefined),
  createChat: vi.fn(async (modelRef: string | null) => ({ id: 9, modelRef })),
  getChat: vi.fn(async (id: number) => ({ chat: { id, modelRef: null }, messages: [] })),
  listChats: vi.fn(async () => []),
  listModelOptions: vi.fn(async () => []),
}));
vi.mock("../lib/ipc", () => ipcMock);
const dialog = vi.hoisted(() => ({ open: vi.fn<() => Promise<string | null>>(async () => "/files/mine.gguf") }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);

const { FirstRun } = await import("./FirstRun");
const { useApp } = await import("../store/app");

async function show(onDone: () => void = () => undefined) {
  await act(async () => {
    render(<FirstRun onDone={onDone} onOpenEndpoints={() => undefined} onOpenModels={() => undefined} />);
  });
}

function base(pick: string | null, suggestions: CatalogSuggestion[]): FirstRunInfo {
  return {
    done: false,
    hardware: {
      target: "cpu",
      gpuName: null,
      gpuFreeBytes: null,
      ramTotalBytes: 16e9,
      ramAvailableBytes: 12e9,
      usableBytes: 12e9,
      backend: null,
      intelMac: false,
    },
    pick,
    suggestions,
    catalogSequence: 1,
    refreshDisabledReason: null,
  };
}

describe("FirstRun preselection", () => {
  afterEach(cleanup);

  it("preselects nothing when no tested entry fits, even if untested ones do", async () => {
    info = base(null, [suggestion("small-untested", false), suggestion("other-untested", false)]);
    await show();
    const radios = screen.getAllByRole("radio");
    expect(radios).toHaveLength(2);
    expect(radios.some((r) => r.getAttribute("aria-checked") === "true")).toBe(false);
    expect((screen.getByRole("button", { name: "Download" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/none is\s+preselected automatically/)).toBeTruthy();
  });

  it("preselects the tested pick", async () => {
    info = base("tested-one", [suggestion("untested-first", false), suggestion("tested-one", true)]);
    await show();
    const radios = screen.getAllByRole("radio");
    expect(radios.map((r) => r.getAttribute("aria-checked") === "true")).toEqual([false, true]);
    expect(screen.getByRole("button", { name: "Download tested-one" })).toBeTruthy();
  });
});

describe("FirstRun rows", () => {
  afterEach(cleanup);
  const NOTICE = /not yet tested on real hardware/;
  const CARD = /none is\s+preselected automatically/;

  it("a row leads with what the model is good for and its download size", async () => {
    info = base(null, [suggestion("a", false, { goodAt: ["coding", "long-documents"], totalBytes: 12e9 })]);
    await show();
    expect(screen.getByText("Good for coding and long documents · 12.0 GB download")).toBeTruthy();
    expect(screen.queryByText(/Q4_K_M/)).toBeNull();
  });

  it("an entry with no goodAt says it is a chat model", async () => {
    info = base(null, [suggestion("a", false, { goodAt: [] })]);
    await show();
    expect(screen.getByText("A chat model · 2.0 GB download")).toBeTruthy();
  });

  it("B18.3: the details line holds licence in words and fit, and quantization moves into Details on the chosen row", async () => {
    info = base(null, [
      suggestion("a", false),
      suggestion("b", false, { fits: false, installed: true }),
    ]);
    await show();
    expect(screen.queryByText(/needs about/)).toBeNull();
    expect(screen.getByText("Apache 2.0 · fits this computer")).toBeTruthy();
    expect(screen.queryByText("Details")).toBeNull();
    // Selecting row "a" reveals its Details fold with quantization.
    await act(async () => {
      fireEvent.click(screen.getAllByRole("radio")[0]!);
    });
    const summary = screen.getByText("Details");
    expect(summary.closest("details")?.textContent).toContain("Q4_K_M");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Show all suggestions" }));
    });
    expect(screen.getByText("Apache 2.0 · needs about 3.0 GB of memory · already downloaded")).toBeTruthy();
  });

  it("when nothing is tested the notice shows once, not on every row", async () => {
    info = base(null, [suggestion("a", false), suggestion("b", false)]);
    await show();
    expect(screen.queryAllByText(NOTICE)).toHaveLength(0);
    expect(screen.getAllByText(CARD)).toHaveLength(1);
  });

  it("a tested entry makes the other rows say they are untested", async () => {
    info = base("tested-one", [suggestion("tested-one", true), suggestion("other", false)]);
    await show();
    expect(screen.getAllByText(NOTICE)).toHaveLength(1);
    expect(screen.queryByText(CARD)).toBeNull();
  });

  it("no notice when nothing fits", async () => {
    info = base(null, [suggestion("a", false, { fits: false }), suggestion("b", false, { fits: false })]);
    await show();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Show all suggestions" }));
    });
    expect(screen.queryByText(CARD)).toBeNull();
    expect(screen.queryAllByText(NOTICE)).toHaveLength(0);
  });

  it("the selected row's publisher quote shows, an unselected one does not", async () => {
    info = base(null, [suggestion("a", false), suggestion("b", false, { summary: "A quote.​" })]);
    await show();
    expect(screen.queryByText(/A quote\./)).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getAllByRole("radio")[1]!);
    });
    const quote = screen.getByText(/A quote\./);
    expect(quote.textContent).toContain("[U+200B]");
    expect(quote.textContent).not.toContain("​");
    expect(screen.getByText("From the model's publisher")).toBeTruthy();
  });

  it("the radio is in the brand colour", async () => {
    info = base("a", [suggestion("a", true)]);
    await show();
    for (const r of screen.getAllByRole("radio")) {
      expect(r.querySelector(".bg-accent")).toBeTruthy();
    }
  });

  it("B18.3: shows one closing line under the buttons and draws Skip for now as a normal second button", async () => {
    info = base(null, [suggestion("a", false)]);
    await show();
    screen.getByText(
      "Next: chat in Chat, make pictures in Studio, make speech in Voice. Models are always under the Models button.",
    );
    const skip = screen.getByRole("button", { name: "Skip for now" });
    expect(skip.className).toContain("border");
    expect(skip.className).not.toContain("underline");
  });

  // [0.5.0 E1.1] A card taller than the window (the smallest window, or any one at 150%) scrolls from
  // its top. Centred by the scroller's `items-center`, its top lay above the scroller's start, where
  // nothing scrolls to: the heading and the first rows were cut off. Auto margins on the card centre
  // it where it fits and start it at the top where it does not.
  it("centres the card with auto margins, so a card taller than the window scrolls from its top", async () => {
    info = base(null, [suggestion("a", false)]);
    await show();
    const card = screen.getByRole("heading", { level: 1 }).closest("div.enter") as HTMLElement;
    const scroller = card.parentElement as HTMLElement;
    const classes = (el: HTMLElement) => el.className.split(/\s+/);
    expect(classes(scroller)).toContain("overflow-y-auto");
    expect(classes(scroller)).not.toContain("items-center");
    expect(classes(scroller)).not.toContain("justify-center");
    expect(classes(card)).toContain("m-auto");
  });
});

describe("FirstRun hardware line", () => {
  afterEach(cleanup);

  it("says an Intel Mac runs models on the processor", async () => {
    info = base(null, [suggestion("small", false)]);
    info.hardware = { ...info.hardware, backend: "cpu", intelMac: true };
    await show();
    expect(screen.getByText("Intel Mac: models run on the processor, with 12.0 GB of free memory.")).toBeTruthy();
    expect(screen.queryByText(/No supported GPU/)).toBeNull();
  });

  it("keeps the other lines as they were", async () => {
    info = base(null, [suggestion("small", false)]);
    await show();
    expect(
      screen.getByText("No supported GPU found; models will run on the CPU with 12.0 GB of free memory."),
    ).toBeTruthy();
    cleanup();

    info.hardware = { ...info.hardware, target: "apple", gpuName: "Apple M2", usableBytes: 10e9, backend: "metal" };
    await show();
    expect(screen.getByText("Apple silicon; the GPU can use about 10.0 GB.")).toBeTruthy();
    cleanup();

    info.hardware = { ...info.hardware, target: "gpu", gpuName: "Radeon RX", gpuFreeBytes: 15e9, backend: "vulkan" };
    await show();
    expect(screen.getByText("Radeon RX with 15.0 GB free (vulkan).")).toBeTruthy();
  });
});

describe("FirstRun: Use a model file from this computer", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    info = base(null, [suggestion("small", false)]);
  });
  afterEach(cleanup);

  const loaded: RuntimeStatus = {
    state: "ready",
    backend: "cpu",
    device: null,
    modelPath: "/models/other.gguf",
    modelName: "other.gguf",
    progress: 1,
    stage: null,
    nCtx: 4096,
    supportsTools: true,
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
    unloadedPath: null,
    placement: null,
  };

  async function importIt() {
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Use a model file from this computer" }));
    });
  }

  it("loads the file with its own settings and ends first run", async () => {
    useApp.setState({ runtime: null, activeChatId: null, detail: null });
    const onDone = vi.fn();
    await show(onDone);
    await importIt();
    expect(ipcMock.importModel).toHaveBeenCalledWith("/files/mine.gguf");
    expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/files/mine.gguf", null, true);
    expect(ipcMock.completeFirstRun).toHaveBeenCalled();
    expect(onDone).toHaveBeenCalled();
  });

  // Task WW4 (P-10): the banner's button read "Skip for now and open Voice", above the page's own
  // "Skip for now"; it says what it does, and one line says the chat can wait.
  it("a voice model file says what can be done from here: Open Voice instead ends first run on Voice's Get models, and the chat can be set up later (Task WW1, WW4)", async () => {
    useApp.setState({ runtime: null, activeChatId: null, detail: null });
    ipcMock.importModel.mockRejectedValueOnce({ code: "voice_model", message: "This is a voice model.", nextStep: "Get it in Voice.", details: "" });
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-voice", onOpen);
    try {
      const onDone = vi.fn();
      await show(onDone);
      await importIt();
      const banner = within(screen.getByRole("alert"));
      banner.getByText("This is a voice model.");
      banner.getByText("You can set up the chat later in Settings.");
      expect(banner.queryByRole("button", { name: /Skip for now/ })).toBeNull();
      // The page's own Skip for now is still the one way to skip.
      expect(screen.getAllByRole("button", { name: /Skip for now/ })).toHaveLength(1);
      expect(ipcMock.completeFirstRun).not.toHaveBeenCalled();
      await act(async () => {
        fireEvent.click(banner.getByRole("button", { name: "Open Voice instead" }));
      });
      expect(ipcMock.completeFirstRun).toHaveBeenCalled();
      expect(onDone).toHaveBeenCalled();
      expect(opened).toEqual(["models"]);
    } finally {
      window.removeEventListener("app:open-voice", onOpen);
    }
  });

  it("another file the app refuses keeps its words alone, with no Voice button", async () => {
    useApp.setState({ runtime: null, activeChatId: null, detail: null });
    ipcMock.importModel.mockRejectedValueOnce({ code: "not_gguf", message: "This is not a GGUF file.", nextStep: "Pick a .gguf file.", details: "" });
    await show();
    await importIt();
    const banner = within(screen.getByRole("alert"));
    banner.getByText("This is not a GGUF file.");
    banner.getByText("Pick a .gguf file.");
    expect(banner.queryByRole("button", { name: "Open Voice instead" })).toBeNull();
    expect(banner.queryByText("You can set up the chat later in Settings.")).toBeNull();
  });

  it("asks the D3 question when the loaded model is busy: Cancel keeps first run open, Stop and restart ends it", async () => {
    useApp.setState({ runtime: loaded, activeChatId: null, detail: null });
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    const onDone = vi.fn();
    await show(onDone);
    await importIt();
    expect(screen.getByText("A reply is being written. Stop it and restart the model?")).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    });
    expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
    expect(ipcMock.completeFirstRun).not.toHaveBeenCalled();
    expect(onDone).not.toHaveBeenCalled();

    await importIt();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Stop and restart" }));
    });
    expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/files/mine.gguf", null, false);
    expect(ipcMock.completeFirstRun).toHaveBeenCalled();
    expect(onDone).toHaveBeenCalled();
  });
});
