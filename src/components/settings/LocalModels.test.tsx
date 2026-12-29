import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { BackendInfo, EngineSpeedProgress, LocalModelSettings } from "../../lib/types";

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listBackends: vi.fn<(reprobe: boolean) => Promise<BackendInfo[]>>(),
  getLocalModelSettings: vi.fn<() => Promise<LocalModelSettings>>(),
  setLocalModelSettings: vi.fn<(s: LocalModelSettings) => Promise<void>>(async () => undefined),
  listPacks: vi.fn(async () => []),
  onPackProgress: vi.fn(async () => () => undefined),
  listInstalledModels: vi.fn(async () => [
    {
      id: 1,
      path: "/models/qwen.gguf",
      repo: "org/qwen",
      fileName: "qwen.gguf",
      sizeBytes: 5e9,
      source: "download" as const,
      projectorPath: null,
      summary: null,
      architectureSupported: true,
    },
  ]),
  testEngineSpeeds: vi.fn(),
  stopEngineSpeedTest: vi.fn(async () => undefined),
  onEngineSpeedProgress: vi.fn<(h: (p: EngineSpeedProgress) => void) => Promise<() => void>>(async () => () => undefined),
}));
vi.mock("../../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const { LocalModels } = await import("./LocalModels");
const { ENGINE_SPEED } = await import("../../lib/words");

const BACKENDS: BackendInfo[] = [
  {
    kind: "vulkan",
    source: "bundled",
    build: "b1",
    available: true,
    devices: [
      { name: "Vulkan0", description: "AMD Radeon(TM) Graphics", totalMib: 2048, freeMib: 1500 },
      { name: "Vulkan1", description: "AMD Radeon RX 9070 XT", totalMib: 16_384, freeMib: 15_000 },
    ],
    error: null,
  },
  { kind: "rocm", source: "download", build: "b1", available: false, devices: [], error: "not installed" },
  { kind: "cpu", source: "bundled", build: "b1", available: true, devices: [], error: null },
];

const TWO_GPU_BACKENDS: BackendInfo[] = [
  BACKENDS[0]!,
  {
    kind: "rocm",
    source: "download",
    build: "b1",
    available: true,
    devices: [{ name: "ROCm0", description: "AMD Radeon RX 9070 XT", totalMib: 16_384, freeMib: 15_000 }],
    error: null,
  },
  BACKENDS[2]!,
];

function defaults(patch: Partial<LocalModelSettings> = {}): LocalModelSettings {
  return {
    ctx: 8192,
    backend: null,
    device: null,
    contextAuto: true,
    gpu: "all",
    saveMemory: false,
    keepInMemory: false,
    thinkingLimit: "noLimit",
    fasterReplies: false,
    ...patch,
  };
}

async function show(settings: LocalModelSettings, backends = BACKENDS) {
  ipcMock.listBackends.mockResolvedValue(backends);
  ipcMock.getLocalModelSettings.mockResolvedValue(settings);
  await act(async () => {
    render(<LocalModels />);
  });
}

function options(label: string): string[] {
  const box = screen.getByRole("combobox", { name: label });
  fireEvent.pointerDown(box, { button: 0, ctrlKey: false, pointerType: "mouse" });
  const labels = screen.getAllByRole("option").map((o) => o.textContent ?? "");
  fireEvent.keyDown(box, { key: "Escape" });
  return labels;
}

async function choose(label: string, value: string) {
  const box = screen.getByRole("combobox", { name: label });
  fireEvent.pointerDown(box, { button: 0, ctrlKey: false, pointerType: "mouse" });
  const opt = document.querySelector(`[role="option"][data-value="${value}"]`);
  if (!opt) throw new Error(`Option ${value} not found for ${label}`);
  await act(async () => {
    fireEvent.click(opt);
  });
}

describe("Settings → Local models: defaults for all models", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    Object.defineProperty(navigator, "platform", { value: "Win32", configurable: true });
  });
  afterEach(cleanup);

  it("shows the same settings as the panel, in plain words", async () => {
    await show(defaults());
    expect(screen.getByText("Defaults for all models")).toBeTruthy();
    expect(options("Run models on")).toEqual([
      "Automatic (recommended)",
      "Graphics card (Vulkan)",
      "AMD graphics card (ROCm) (not available)",
      "Processor only (slower)",
    ]);
    expect(screen.getByRole("combobox", { name: "How much it can remember" }).getAttribute("data-value")).toBe("auto");
    expect(options("How much it can remember")).toContain("32,768 tokens, about 24,000 words");
    expect(options("Use the graphics card")).toEqual(["All of it", "As much as fits", "Don't use it"]);
    expect(options("Which graphics card")).toEqual([
      "Automatic (recommended)",
      "AMD Radeon(TM) Graphics · 2 GB",
      "AMD Radeon RX 9070 XT · 16 GB",
    ]);
    expect(options("How long it may think")).toEqual(["Default", "Short", "Medium", "Long"]);
    const text = document.body.textContent ?? "";
    expect(text).toContain("older messages are summarised automatically so it can keep going.");
    expect(text).not.toMatch(/\bvulkan\b|Vulkan0|Vulkan1|\bcpu\b/);
  });

  it("saves each change with every other default kept", async () => {
    await show(defaults({ contextAuto: false, ctx: 16_384 }));
    await choose("How much it can remember", "auto");
    expect(ipcMock.setLocalModelSettings).toHaveBeenLastCalledWith(defaults({ contextAuto: true, ctx: 16_384 }));
    await choose("How much it can remember", "4096");
    expect(ipcMock.setLocalModelSettings).toHaveBeenLastCalledWith(defaults({ contextAuto: false, ctx: 4096 }));
    await choose("Save memory", "on");
    await choose("Use the graphics card", "fit");
    await choose("Which graphics card", "Vulkan1");
    await choose("Run models on", "vulkan");
    expect(ipcMock.setLocalModelSettings).toHaveBeenLastCalledWith(
      defaults({ contextAuto: false, ctx: 4096, saveMemory: true, gpu: "fit", device: "Vulkan1", backend: "vulkan" }),
    );
  });

  // [0.5.0 D1.1] Faster replies is chosen per model: no row here, and a default saved for it
  // (by a later release, say) is kept when another default changes.
  it("has no Faster replies row, and keeps what it was sent for it", async () => {
    await show(defaults({ fasterReplies: true }));
    expect(screen.queryByRole("combobox", { name: "Faster replies" })).toBeNull();
    expect(document.body.textContent ?? "").not.toContain("Faster replies");
    await choose("Save memory", "on");
    expect(ipcMock.setLocalModelSettings).toHaveBeenLastCalledWith(defaults({ fasterReplies: true, saveMemory: true }));
  });

  it("shows the one-time upgrade note until a change, and never stores it", async () => {
    await show(defaults({ contextAuto: false, ctx: 16_384, upgradeNote: 16_384 }));
    expect(screen.getByRole("note").textContent).toBe(
      "Every model now uses the size you chose before (16,384 tokens, about 12,000 words). Choose Automatic to let the app pick the largest size that fits.",
    );
    await choose("Keep the model in memory", "on");
    expect(screen.queryByRole("note")).toBeNull();
    const sent = ipcMock.setLocalModelSettings.mock.calls[0]?.[0];
    expect(sent).toBeDefined();
    expect(sent && "upgradeNote" in sent).toBe(false);
  });

  it("says Use Apple graphics on a Mac", async () => {
    Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
    await show(defaults());
    expect(screen.getByRole("combobox", { name: "Use Apple graphics" })).toBeTruthy();
  });

  it("hides Measure each engine when fewer than two graphics engines are usable", async () => {
    await show(defaults(), BACKENDS);
    expect(screen.queryByRole("button", { name: "Measure each engine" })).toBeNull();
  });

  it("shows Measure each engine with two graphics engines, shows verdicts, and only switches on click", async () => {
    ipcMock.testEngineSpeeds.mockResolvedValue({
      path: "/models/qwen.gguf",
      results: [
        { backend: "vulkan", replyTps: 48, promptTps: 410 },
        { backend: "rocm", replyTps: 56, promptTps: 520 },
      ],
      repliesVerdict: { kind: "faster", engine: "rocm", percent: 17 },
      readingVerdict: { kind: "faster", engine: "rocm", percent: 27 },
      stopped: false,
    });
    await show(defaults({ backend: "vulkan" }), TWO_GPU_BACKENDS);
    const btn = screen.getByRole("button", { name: "Measure each engine" });
    await act(async () => {
      fireEvent.click(btn);
    });
    expect(ipcMock.testEngineSpeeds).toHaveBeenCalledWith("/models/qwen.gguf");
    expect(document.body.textContent).toContain("Replies: ROCm is 17% faster.");
    expect(document.body.textContent).toContain("Reading long prompts: ROCm is 27% faster.");
    // Nothing switched automatically!
    expect(ipcMock.setLocalModelSettings).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Use ROCm" }));
    });
    expect(ipcMock.setLocalModelSettings).toHaveBeenCalledWith(defaults({ backend: "rocm" }));
  });

  it("keeps showing a test that runs, with Stop, after the page was left, and then its report", async () => {
    let tell: (p: EngineSpeedProgress) => void = () => undefined;
    ipcMock.onEngineSpeedProgress.mockImplementationOnce(async (h) => {
      tell = h;
      return () => undefined;
    });
    let end: (report: unknown) => void = () => undefined;
    ipcMock.testEngineSpeeds.mockImplementationOnce(() => new Promise((resolve) => (end = resolve)));
    await show(defaults({ backend: "vulkan" }), TWO_GPU_BACKENDS);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Measure each engine" }));
    });
    cleanup();
    act(() => tell({ backend: "rocm", step: 2, total: 2 }));
    await show(defaults({ backend: "vulkan" }), TWO_GPU_BACKENDS);
    expect(document.querySelector("[data-engine-speed-progress]")?.textContent).toContain("ROCm");
    expect(screen.queryByRole("button", { name: "Measure each engine" })).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: ENGINE_SPEED.stop }));
    });
    expect(ipcMock.stopEngineSpeedTest).toHaveBeenCalledTimes(1);
    cleanup();
    await act(async () =>
      end({
        path: "/models/qwen.gguf",
        results: [{ backend: "vulkan", replyTps: 48 }],
        repliesVerdict: { kind: "none" },
        readingVerdict: { kind: "none" },
        stopped: true,
      }),
    );
    await show(defaults({ backend: "vulkan" }), TWO_GPU_BACKENDS);
    expect(document.querySelector("[data-engine-speed-report]")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Measure each engine" })).toBeTruthy();
  });

  it("goes back to what is saved when a change was refused", async () => {
    ipcMock.setLocalModelSettings.mockRejectedValueOnce({ code: "store", message: "It could not be saved.", nextStep: "", details: "" });
    await show(defaults());
    await choose("Save memory", "on");
    expect(screen.getByRole("alert").textContent).toContain("It could not be saved.");
    expect(screen.getByRole("combobox", { name: "Save memory" }).getAttribute("data-value")).toBe("off");
    await choose("Use the graphics card", "fit");
    expect(ipcMock.setLocalModelSettings).toHaveBeenLastCalledWith(defaults({ gpu: "fit" }));
  });

  it("D3.2: renders Unload when not in use and saves the chosen idle minutes", async () => {
    await show(defaults({ unloadAfterMinutes: 0 }));
    const select = screen.getByRole("combobox", { name: "Unload when not in use" });
    expect(select.getAttribute("data-value")).toBe("0");
    await choose("Unload when not in use", "15");
    expect(ipcMock.setLocalModelSettings).toHaveBeenCalledWith(defaults({ unloadAfterMinutes: 15 }));
  });
});
