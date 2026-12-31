import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ChatDetail, LoadFailure, ModelBusy, ModelOption, RuntimeStatus, ShareStatus } from "../lib/types";
import { placement } from "./fine.fixtures";
import { LOCAL_RUN } from "./studio/fixtures/models";

// Radix positions menus with ResizeObserver, which jsdom does not have.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

const IDLE: ModelBusy = { chatTurns: 0, modelChecks: 0, otherApps: 0 };
const SHARE_OFF: ShareStatus = {
  enabled: false,
  port: null,
  listening: false,
  error: null,
  refused: 0,
  inUse: false,
  modelCtx: null,
};

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  modelBusy: vi.fn<() => Promise<ModelBusy>>(),
  shareStatus: vi.fn<() => Promise<ShareStatus>>(),
  reloadLocalModel: vi.fn<(force: boolean, whenIdle: boolean) => Promise<boolean>>(async () => true),
  unloadModel: vi.fn<(whenIdle?: boolean) => Promise<boolean>>(async () => true),
  loadLocalModel: vi.fn<(path: string, s?: unknown, w?: boolean) => Promise<boolean>>(async () => true),
  cancelPendingReload: vi.fn(async () => undefined),
  modelLoadInfo: vi.fn(async () => new Promise(() => undefined)),
  setChatModel: vi.fn(async () => undefined),
  getChat: vi.fn(async (id: number) => ({ chat: { id, modelRef: "local:/models/a.gguf" }, messages: [] })),
  listModelOptions: vi.fn(async () => []),
}));
vi.mock("../lib/ipc", () => ipcMock);
// 0.1.0 Studio: Stop Studio job stops the local run holding the graphics card.
vi.mock("./studio/api");

const { RuntimeIndicator, runtimeNotes, partOnProcessor, compactStatus, chipMeter } = await import("./RuntimeIndicator");
const { useApp } = await import("../store/app");
const { useRestartNote, useWaiting } = await import("../store/modelChange");
const { useApprovalMode } = await import("../lib/approvalMode");
const studioApi = await import("./studio/api");
const { useStudio } = await import("../store/studio");
const { UiProviders } = await import("./ui/UiProviders");

function status(patch: Partial<RuntimeStatus> = {}): RuntimeStatus {
  return {
    state: "ready",
    backend: "vulkan",
    device: "Vulkan0",
    modelPath: "/models/a.gguf",
    modelName: "a.gguf",
    progress: 1,
    stage: null,
    nCtx: 32_768,
    supportsTools: true,
    preserveReasoning: false,
    thinking: true,
    speedTps: 30,
    slow: false,
    vision: false,
    offloadedLayers: null,
    totalLayers: null,
    error: null,
    loadStage: null,
    adjustments: [],
    ctxSource: "automatic",
    settingsChanged: false,
    reloadWaiting: false,
    unloadedPath: null,
    placement: null,
    ...patch,
  };
}

function chat(modelRef: string | null, messages = 0): ChatDetail {
  return {
    chat: {
      id: 3,
      title: "t",
      modelRef,
      systemPrompt: null,
      leafMessageId: null,
      createdAt: 0,
      updatedAt: 0,
      thinking: true,
      workingFolder: null,
    },
    messages: Array.from({ length: messages }, (_, i) => ({ id: i + 1 }) as ChatDetail["messages"][number]),
  };
}

async function show(rt: RuntimeStatus | null, detail: ChatDetail | null = chat("local:/models/a.gguf")) {
  useApp.setState({ runtime: rt, detail, activeChatId: detail?.chat.id ?? null, generation: null, error: null });
  await act(async () => {
    // Under the app's one tooltip provider, as in main.tsx.
    render(
      <UiProviders>
        <RuntimeIndicator />
      </UiProviders>,
    );
  });
}

/** The tooltip that shows once `el` has the keyboard's focus. */
async function tipOf(el: HTMLElement): Promise<string> {
  await act(async () => {
    el.focus();
  });
  return (await screen.findByRole("tooltip")).textContent ?? "";
}

async function openMenu() {
  await act(async () => {
    fireEvent.keyDown(screen.getByRole("button", { name: "Model menu" }), { key: "Enter" });
  });
}

async function click(el: HTMLElement) {
  await act(async () => {
    fireEvent.click(el);
  });
}

const text = () => document.body.textContent ?? "";

describe("RuntimeIndicator: the local model's state in plain words", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null });
    useRestartNote.setState({ shown: false });
  });
  afterEach(cleanup);

  it("shows nothing for a chat with an endpoint model", async () => {
    await show(status(), chat("provider:1:x"));
    expect(text()).toBe("");
  });

  it("words the loading stages, keeping the 'Loading model' start", async () => {
    await show(status({ state: "starting", progress: 0.45, loadStage: { kind: "readingModel" }, stage: "text_model" }));
    expect(text()).toContain("Loading model · Reading the model file 45%");
    expect(text()).not.toMatch(/text.model/);
    cleanup();
    await show(
      status({
        state: "starting",
        progress: null,
        loadStage: { kind: "steppingDown", from: "vulkan", to: "cpu", reason: { code: "out_of_memory" } },
      }),
    );
    expect(text()).toContain("Loading model · The graphics card ran out of memory, so trying the processor…");
  });

  it("shows the ready line with its reason and opens the panel from Change", async () => {
    const opened = vi.fn();
    window.addEventListener("app:open-model-settings", opened);
    await show(status());
    expect(text()).toContain("Remembers about 24,000 words");
    // The reason is in the menu's tooltip, first line whole.
    expect(screen.getByRole("button", { name: "Model menu" }).getAttribute("data-tip")).toContain(
      "Remembers about 24,000 words (Automatic)",
    );
    expect(text()).not.toMatch(/vulkan|Vulkan0|context/);
    // A pointer shortcut (the keyboard and screen readers use the menu's Model settings…).
    const change = screen.getByRole("button", { name: "Change", hidden: true });
    expect(change.tabIndex).toBe(-1);
    await click(change);
    expect((opened.mock.calls[0]?.[0] as CustomEvent).detail).toBe("/models/a.gguf");
    window.removeEventListener("app:open-model-settings", opened);
  });

  it("hosts the settings panel for anything that asks for it, even with an endpoint chat", async () => {
    await show(status(), chat("provider:1:x"));
    await act(async () => {
      window.dispatchEvent(new CustomEvent("app:open-model-settings", { detail: "/models/b.gguf" }));
    });
    expect(screen.getByText("Settings for this model")).toBeTruthy();
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledWith("/models/b.gguf");
  });

  it("has a menu with Reload, Model settings… and Unload to free memory", async () => {
    await show(status());
    // The whole line, reason included, even when a narrow header shortens it.
    expect(screen.getByRole("button", { name: "Model menu" }).getAttribute("data-tip")).toBe(
      "Remembers about 24,000 words (Automatic)\n/models/a.gguf",
    );
    await openMenu();
    expect(text()).toContain("runs on Graphics card (Vulkan)");
    expect(screen.getByRole("menu").textContent).toContain("Remembers about 24,000 words (Automatic)");
    expect(screen.getByRole("menuitem", { name: /Reload/ })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: /Model settings/ })).toBeTruthy();
    await click(screen.getByRole("menuitem", { name: /Reload/ }));
    expect(ipcMock.reloadLocalModel).toHaveBeenCalledWith(true, true);
    await openMenu();
    await click(screen.getByRole("menuitem", { name: /Unload to free memory/ }));
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(true);
  });

  it("asks the D3 question from the menu while a reply is being written", async () => {
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    await show(status());
    await openMenu();
    await click(screen.getByRole("menuitem", { name: /Reload/ }));
    expect(screen.getByText("A reply is being written. Stop it and restart the model?")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Cancel" }));
    expect(ipcMock.reloadLocalModel).not.toHaveBeenCalled();
    await openMenu();
    await click(screen.getByRole("menuitem", { name: /Unload to free memory/ }));
    expect(screen.getByText("A reply is being written. Stop it and unload the model?")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Stop and unload" }));
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(false);
  });

  it("asks the D3 question the same way in Ask first, Allow all and Full access (it is the user's action, not a tool's)", async () => {
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    for (const mode of ["ask", "allowAll", "fullAccess"] as const) {
      vi.clearAllMocks();
      ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
      ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
      useApprovalMode.setState({ modes: { 3: mode }, defaultMode: mode });
      await show(status());
      await openMenu();
      await click(screen.getByRole("menuitem", { name: /Reload/ }));
      expect(screen.getByText("A reply is being written. Stop it and restart the model?"), mode).toBeTruthy();
      expect(ipcMock.reloadLocalModel, mode).not.toHaveBeenCalled();
      await click(screen.getByRole("button", { name: "Restart when it ends" }));
      expect(ipcMock.reloadLocalModel, mode).toHaveBeenCalledWith(true, true);
      cleanup();
    }
    useApprovalMode.setState({ modes: {}, defaultMode: "ask" });
  });

  it("shows the waiting line with Cancel while a change waits", async () => {
    await show(status({ reloadWaiting: true }));
    expect(screen.getByRole("status").textContent).toContain("Restarts when the reply ends");
    await click(screen.getByRole("button", { name: "Cancel" }));
    expect(ipcMock.cancelPendingReload).toHaveBeenCalled();
    expect(ipcMock.modelBusy).toHaveBeenCalled();
    cleanup();
    useWaiting.setState({ change: "unload" });
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 0, modelChecks: 1, otherApps: 0 });
    await show(status({ reloadWaiting: true }));
    expect(screen.getByRole("status").textContent).toContain("Unloads when the model check ends");
  });

  it("words a wait the backend started on its own by the change that runs", async () => {
    // No question was asked (nothing used the model when checked), then a reply started:
    // the backend waits instead of stopping it, and the line names the change.
    useWaiting.setState({ change: null, kind: "switch" });
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    await show(status());
    expect(screen.queryByText(/when the reply ends/)).toBeNull();
    cleanup();
    await show(status({ reloadWaiting: true }));
    expect(screen.getByRole("status").textContent).toContain("Changes the model when the reply ends");
  });

  it("does not poll the busy counts when nothing waits", async () => {
    await show(status());
    expect(ipcMock.modelBusy).not.toHaveBeenCalled();
    expect(ipcMock.shareStatus).toHaveBeenCalled();
  });

  it("says when the settings changed, and Apply and restart restarts without force", async () => {
    await show(status({ settingsChanged: true }));
    expect(screen.getByRole("status").textContent).toContain("Settings changed. Restart the model to use them.");
    await click(screen.getByRole("button", { name: "Apply and restart" }));
    expect(ipcMock.reloadLocalModel).toHaveBeenCalledWith(false, true);
  });

  it("explains a step-down with Reload, and a partial load and slowness with Model settings…", async () => {
    await show(
      status({
        backend: "cpu",
        adjustments: [{ kind: "steppingDown", from: "vulkan", to: "cpu", reason: { code: "out_of_memory" } }],
      }),
    );
    expect(screen.getByRole("status").textContent).toContain(
      "Running on the processor because the graphics card ran out of memory. Reload to try the graphics card again.",
    );
    await click(screen.getByRole("button", { name: "Reload" }));
    expect(ipcMock.reloadLocalModel).toHaveBeenCalledWith(true, true);
    cleanup();
    await show(status({ offloadedLayers: 20, totalLayers: 33 }));
    expect(screen.getByRole("status").textContent).toContain(
      "Part of the model runs on the processor, so replies are slower. Save memory or a smaller memory size lets more fit on the graphics card.",
    );
    expect(screen.getByRole("button", { name: "Model settings…" })).toBeTruthy();
    cleanup();
    await show(status({ slow: true, speedTps: 2.7 }));
    expect(screen.getByRole("status").textContent).toContain("Replies are slow here (about 2 words a second).");
  });

  it("after the whole step-down chain, says where the model runs now, in the specification's words", async () => {
    // What WP1a's supervisor reports for a graphics card that runs out of memory with Save
    // memory on: Save memory off, then As much as fits, then the processor.
    const chain: RuntimeStatus["adjustments"] = [
      { kind: "retryingWithoutSaveMemory", backend: "vulkan" },
      { kind: "retryingWithLessGpu", backend: "vulkan" },
      { kind: "steppingDown", from: "vulkan", to: "cpu", reason: { code: "out_of_memory" } },
    ];
    await show(status({ backend: "cpu", adjustments: chain }));
    expect(screen.getByRole("status").textContent).toBe(
      "Running on the processor because the graphics card ran out of memory. Reload to try the graphics card again.Reload",
    );
    // "Part of the model runs on the processor" is no longer true once all of it does.
    const notes = runtimeNotes(status({ backend: "cpu", adjustments: chain }), { restarted: false, hasMessages: false });
    expect(notes.map((n) => n.text)).toEqual([
      "Running on the processor because the graphics card ran out of memory. Reload to try the graphics card again.",
      "Save memory doesn't work with this graphics card, so it was turned off for this load.",
    ]);
    expect(notes.map((n) => n.action)).toEqual(["reload", "settings"]);
    await click(screen.getByRole("button", { name: "Reload" }));
    expect(ipcMock.reloadLocalModel).toHaveBeenCalledWith(true, true);

    // Two step-downs: only the last says where it runs now; the slow part-on-the-processor
    // line comes back when the lower graphics backend runs only part of the model.
    const twice = runtimeNotes(
      status({
        backend: "vulkan",
        offloadedLayers: 12,
        totalLayers: 30,
        adjustments: [
          { kind: "retryingWithLessGpu", backend: "rocm" },
          { kind: "steppingDown", from: "rocm", to: "vulkan", reason: { code: "out_of_memory" } },
        ],
      }),
      { restarted: false, hasMessages: false },
    );
    expect(twice.map((n) => n.text)).toEqual([
      "Running on the graphics card because the AMD graphics card ran out of memory. Reload to try the AMD graphics card again.",
      "Part of the model runs on the processor, so replies are slower. Save memory or a smaller memory size lets more fit on the graphics card.",
    ]);
    const chained = runtimeNotes(
      status({
        backend: "cpu",
        adjustments: [
          { kind: "steppingDown", from: "rocm", to: "vulkan", reason: { code: "missing_runtime_dll" } },
          { kind: "steppingDown", from: "vulkan", to: "cpu", reason: { code: "out_of_memory" } },
        ],
      }),
      { restarted: false, hasMessages: false },
    );
    expect(chained.map((n) => n.text)).toEqual([
      "Running on the processor because the graphics card ran out of memory. Reload to try the graphics card again.",
    ]);
  });

  it("[0.0.7] says the model loaded without its image file, and Learn more opens Models → Installed", async () => {
    const without = status({ vision: false, adjustments: [{ kind: "retryingWithoutImageFile" }] });
    expect(runtimeNotes(without, { restarted: false, hasMessages: false })).toEqual([
      {
        text: "Loaded without image input: the image file next to this model couldn't be read.",
        action: "installed",
      },
    ]);
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-models", onOpen);
    try {
      await show(without);
      expect(screen.getByRole("status").textContent).toBe(
        "Loaded without image input: the image file next to this model couldn't be read.Learn more",
      );
      await click(screen.getByRole("button", { name: "Learn more" }));
      expect(opened).toEqual(["installed"]);
      expect(ipcMock.reloadLocalModel).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("app:open-models", onOpen);
    }
    // With a step-down too, the step-down comes first and the image file note stays.
    const both = runtimeNotes(
      status({
        backend: "cpu",
        adjustments: [
          { kind: "retryingWithoutImageFile" },
          { kind: "steppingDown", from: "vulkan", to: "cpu", reason: { code: "out_of_memory" } },
        ],
      }),
      { restarted: false, hasMessages: false },
    );
    expect(both.map((n) => n.action)).toEqual(["reload", "installed"]);
    // [P2 review m11] Left out for memory: Model settings can make room; Installed has nothing to add.
    const memory = status({ vision: false, adjustments: [{ kind: "retryingWithoutImageFile", memory: true }] });
    expect(runtimeNotes(memory, { restarted: false, hasMessages: false })).toEqual([
      {
        text: "Loaded without image input: there wasn't enough memory for the image file too.",
        action: "settings",
      },
    ]);
  });

  it("lists every note in order, most important first", () => {
    const notes = runtimeNotes(
      status({
        settingsChanged: true,
        offloadedLayers: 10,
        totalLayers: 20,
        slow: true,
        speedTps: 4,
        adjustments: [{ kind: "retryingWithoutSaveMemory", backend: "vulkan" }],
      }),
      { restarted: true, hasMessages: true },
    );
    expect(notes.map((n) => n.action)).toEqual(["apply", "settings", "settings", "settings", null]);
    expect(notes[1]?.text).toBe("Save memory doesn't work with this graphics card, so it was turned off for this load.");
    expect(notes[4]?.text).toBe("The first reply after a restart takes longer while the model rereads the chat.");
    expect(runtimeNotes(status(), { restarted: true, hasMessages: false })).toEqual([]);
  });

  it("offers the action that can help after a step-down: Model settings… for a missing card, none for an unreadable model", () => {
    const down = (reason: LoadFailure) =>
      runtimeNotes(status({ backend: "cpu", adjustments: [{ kind: "steppingDown", from: "vulkan", to: "cpu", reason }] }), {
        restarted: false,
        hasMessages: false,
      });
    expect(down({ code: "invalid_device", device: "Vulkan1" })).toEqual([
      {
        text: "Running on the processor because the chosen graphics card was not found. Choose another in Model settings.",
        action: "settings",
      },
    ]);
    expect(down({ code: "model_file_invalid" })).toEqual([
      { text: "Running on the processor because the graphics card could not load this model.", action: null },
    ]);
    expect(down({ code: "out_of_memory" })[0]?.action).toBe("reload");
  });

  it("notes the slower first reply after a restart until a reply ends", async () => {
    useRestartNote.setState({ shown: true });
    await show(status(), chat("local:/models/a.gguf", 2));
    expect(screen.getByRole("status").textContent).toContain("The first reply after a restart takes longer");
    await act(async () => {
      useApp.setState({ generation: { chatId: 3 } as never });
    });
    await act(async () => {
      useApp.setState({ generation: null });
    });
    expect(useRestartNote.getState().shown).toBe(false);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("says Used by another app from the sharing status, also in the tooltip and the menu", async () => {
    ipcMock.shareStatus.mockResolvedValue({ ...SHARE_OFF, enabled: true, port: 51234, listening: true, inUse: true });
    await show(status());
    expect(text()).toContain("Used by another app");
    const button = screen.getByRole("button", { name: "Model menu" });
    expect(button.getAttribute("data-tip")).toBe("Remembers about 24,000 words (Automatic)\nUsed by another app\n/models/a.gguf");
    await openMenu();
    expect(screen.getByRole("menu").textContent).toContain("Used by another app");
  });

  it("names a loaded catalog model by the catalog in the model menu (0.4.0)", async () => {
    const { useApp } = await import("../store/app");
    useApp.setState({ modelOptions: [{ ref: "local:/models/a.gguf", label: "a.gguf", source: "local", contextLength: null, friendlyName: "Fancy 4B" }] });
    await show(status(), chat("local:/models/a.gguf"));
    await openMenu();
    expect(screen.getByRole("menu").textContent).toContain("Fancy 4B · runs on Graphics card (Vulkan)");
    useApp.setState({ modelOptions: [] });
  });

  it("shows the model file name and path with hidden and right-to-left characters as codes", async () => {
    const path = "/models/X-\u202Efuug.Q4_K_M.gguf\u200B";
    await show(status({ modelName: "X-\u202Efuug.Q4_K_M.gguf\u200B", modelPath: path }), chat(`local:${path}`));
    const button = screen.getByRole("button", { name: "Model menu" });
    expect(button.getAttribute("data-tip")).toBe("Remembers about 24,000 words (Automatic)\n/models/X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B}");
    await openMenu();
    const menu = screen.getByRole("menu");
    expect(menu.textContent).toContain("X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B} · runs on Graphics card (Vulkan)");
    expect(menu.querySelector('bdi[dir="ltr"]')?.textContent).toBe("X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B}");
    expect(new XMLSerializer().serializeToString(document.body)).not.toMatch(/[\u202E\u200B]/);
  });

  it("shortens the ready line by whole phrases only, never inside a word (header-layout)", async () => {
    // With a note under it the line says its words; alone it is the menu's button.
    await show(status({ settingsChanged: true }));
    const button = screen.getByRole("button", { name: "Model menu" });
    const piece = (name: string) => button.querySelector(`[data-ready="${name}"]`) as HTMLElement;
    // Which form shows is up to the room the line gets (a container query on it), each with the
    // number whole: "Remembers about …" with its reason, "About …", then the number in words.
    expect(piece("remembers").textContent).toBe("Remembers about 24,000 words");
    expect(piece("reason").textContent).toBe(" (Automatic)");
    expect(piece("about").textContent).toBe("About 24,000 words");
    expect(piece("words").textContent).toBe("24,000 words");
    expect(button.closest(".\\@container\\/ready")).not.toBeNull();
    // The reason goes with "Remembers about …" only and drops whole: both sit on a row one line
    // high that moves what does not fit onto a hidden second line. Nothing is cut with an
    // ellipsis.
    const row = piece("reason").parentElement as HTMLElement;
    expect(row.contains(piece("remembers"))).toBe(true);
    for (const c of ["flex-wrap", "overflow-hidden", "h-4"]) expect(row.className.split(" ")).toContain(c);
    for (const name of ["remembers", "reason", "about", "words"]) {
      expect(piece(name).className).not.toMatch(/truncate|text-ellipsis/);
    }
    // "· Change" (and "· Used by another app") drop whole the same way, before the reason.
    const line = button.closest("[data-ready-line]") as HTMLElement;
    for (const c of ["flex-wrap", "overflow-hidden", "h-4"]) expect(line.className.split(" ")).toContain(c);
    expect(line.firstElementChild?.contains(button)).toBe(true);
    expect(line.lastElementChild?.textContent).toBe("·Change");
    // The whole line stays in the tooltip and the menu.
    expect((button.getAttribute("data-tip") ?? "").split("\n")[0]).toBe("Remembers about 24,000 words (Automatic)");
  });

  // [0.3.0 C4 fix 1] The model chip beside the line has the one green dot while its model is
  // ready (it says the model's state in every state), so the ready line has none of its own: two
  // green dots side by side said one thing twice. Its words are exactly as they were.
  it("says the model is ready in words alone, beside the chip's own dot, and is one button where they do not fit", async () => {
    await show(status());
    const button = screen.getByRole("button", { name: "Model menu" });
    const line = button.closest("[data-ready-line]") as HTMLElement;
    expect(line.querySelector(".rounded-full")).toBeNull();
    expect(line.querySelector(".bg-success")).toBeNull();
    expect(line.textContent).toBe("Remembers about 24,000 words·Change");
    // By the header's width alone: the words from 78rem, else the "more" mark, in a box a pointer
    // can hit that nothing cuts off.
    expect(button.querySelector("svg")?.getAttribute("class")).toContain("@min-[78rem]/header:hidden");
    expect(button.querySelector("span")?.className).toBe("hidden @min-[78rem]/header:inline");
    for (const c of ["h-6", "min-w-6"]) expect(button.className.split(" ")).toContain(c);
    expect(line.className.split(" ")).toContain("h-6");
  });

  it("keeps 'Loading model' whole and drops the stage whole when the header is crowded (header-layout)", async () => {
    await show(status({ state: "starting", progress: 0.45, loadStage: { kind: "readingModel" } }));
    const line = document.querySelector("[data-loading-line]") as HTMLElement;
    // The whole line is its tooltip.
    expect(line.getAttribute("data-tip")).toBe("Loading model · Reading the model file 45%");
    const piece = (name: string) => line.querySelector(`[data-loading="${name}"]`) as HTMLElement;
    expect(piece("start").textContent).toBe("Loading model");
    expect(piece("stage").textContent).toBe(" · Reading the model file");
    expect(piece("progress").textContent).toBe(" 45%");
    const row = piece("stage").parentElement as HTMLElement;
    for (const c of ["flex-wrap", "overflow-hidden", "h-4"]) expect(row.className.split(" ")).toContain(c);
    for (const name of ["start", "stage", "progress"]) expect(piece(name).className).not.toMatch(/truncate|text-ellipsis/);
    expect(line.closest(".\\@container\\/loading")).not.toBeNull();
    // Without a percentage the line ends in "…".
    cleanup();
    await show(status({ state: "starting", progress: null, loadStage: null }));
    expect((document.querySelector("[data-loading-line]") as HTMLElement).getAttribute("data-tip")).toBe("Loading model…");
  });

  it("keeps both actions of a failed load in sight, never on a hidden line (header-layout r2)", async () => {
    await show(
      status({
        state: "failed",
        error: { code: "load_failed", message: "Could not read /models/a-very-long-name.gguf", nextStep: "", details: "" },
      }),
    );
    const box = document.querySelector("[data-header-state='failed']") as HTMLElement;
    // The line asks the header for "Didn't load · Model settings…" (jsdom has no layout: the
    // e2e scenario header-layout measures it at 720 pixels).
    expect(box.className.split(" ")).toContain("min-w-[10.5rem]");
    const settings = screen.getByRole("button", { name: "Model settings…" });
    const again = screen.getByRole("button", { name: "Try again" });
    const first = box.querySelector("[data-failed-line]") as HTMLElement;
    expect(first.textContent).toBe("Didn't load·Model settings…");
    expect(first.contains(settings)).toBe(true);
    // No row that clips what does not fit: nothing focusable can sit where it cannot be seen.
    for (const c of ["overflow-hidden", "h-4", "flex-wrap"]) expect(first.className.split(" ")).not.toContain(c);
    // Try again follows the reason on the second line, like a note's action.
    const reason = screen.getByRole("status");
    expect(reason.textContent).toBe("Could not read /models/a-very-long-name.gguf");
    expect(reason.parentElement).toBe(again.parentElement);
    expect(again.className.split(" ")).toContain("shrink-0");
    for (const b of [settings, again]) {
      expect(b.tabIndex).toBe(0);
      expect(b.closest(".overflow-hidden")).toBeNull();
    }
  });

  // [0.3.0 C4 fix 1] Beside the chip (32 pixels high, at the top of the header's row while the
  // state has lines under its first line, `data-lines-below`: ChatView.test.tsx), "Didn't load ·
  // Model settings…" sits on the chip's centre line, level with the name and the buttons, and the
  // reason runs under it: a first line 16 pixels high, 8 pixels down. Under 22.25rem the lines go
  // under the chip and need no such room.
  it("centres a failed load's two lines in the bar", async () => {
    await show(
      status({
        state: "failed",
        error: { code: "load_failed", message: "The model file could not be read.", nextStep: "", details: "" },
      }),
    );
    const box = document.querySelector("[data-header-state='failed']") as HTMLElement;
    expect(box.hasAttribute("data-lines-below")).toBe(true);
    expect(box.className.split(" ")).toContain("justify-center");
    expect(box.className).not.toMatch(/pt-/);
    const first = box.querySelector("[data-failed-line]") as HTMLElement;
    expect(first.className.split(" ")).toContain("min-h-4");
    expect(first.textContent).toBe("Didn't load·Model settings…");
    expect(screen.getByRole("status").textContent).toBe("The model file could not be read.");
  });

  // [0.3.0 C4 fix 1] The same for the ready line with a note under it: the ready line (16 pixels
  // high) sits 8 pixels down, on the chip's centre line, and the note runs under it. Without a
  // note the line is one line, centred beside the chip as before.
  it("centres the ready line and the note under it in the bar", async () => {
    await show(status({ settingsChanged: true }));
    const box = document.querySelector("[data-header-state='ready']") as HTMLElement;
    expect(screen.getByRole("status").textContent).toContain("Settings changed. Restart the model to use them.");
    expect(box.hasAttribute("data-lines-below")).toBe(true);
    expect(box.className.split(" ")).toContain("justify-center");
    expect((box.querySelector("[data-ready-line]") as HTMLElement).className.split(" ")).toContain("h-4");
    cleanup();
    await show(status());
    const plain = document.querySelector("[data-header-state='ready']") as HTMLElement;
    expect(plain.hasAttribute("data-lines-below")).toBe(false);
    expect(plain.className).not.toMatch(/pt-2/);
  });

  it("offers Model settings… after a failed load, and Load after Unload", async () => {
    await show(
      status({
        state: "failed",
        error: { code: "load_failed", message: "This model doesn't fit.", nextStep: "", details: "" },
      }),
    );
    expect(text()).toContain("Didn't load");
    // The reason is visible text, not only a tooltip.
    expect(screen.getByRole("status").textContent).toBe("This model doesn't fit.");
    expect(screen.getByRole("button", { name: "Model settings…" })).toBeTruthy();
    await click(screen.getByRole("button", { name: "Try again" }));
    expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/a.gguf", null, true);
    cleanup();
    vi.clearAllMocks();
    await show(status({ state: "stopped", modelPath: null, modelName: null, nCtx: null, unloadedPath: "/models/a.gguf" }));
    expect(text()).toContain("Unloaded to free memory");
    await click(screen.getByRole("button", { name: "Load" }));
    expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/a.gguf", null, true);
  });

  // D2: "Try again" after a load the model runner refused for what the file is repeated a
  // failure that is certain. The header says why in the words of the model's own page, and
  // offers the way out instead.
  describe("after a load that no second try can pass", () => {
    const failedWith = (code: LoadFailure["code"], message: string) =>
      status({
        state: "failed",
        loadFailure: { code } as LoadFailure,
        error: { code: "load_failed", message, nextStep: "", details: "" },
      });
    const options = (patch: Partial<ModelOption>) =>
      useApp.setState({
        modelOptions: [{ ref: "local:/models/a.gguf", label: "a.gguf", source: "local", contextLength: null, ...patch }],
      });
    afterEach(() => useApp.setState({ modelOptions: [] }));

    for (const [why, sentence] of [
      ["layout", "This file is in an early layout"],
      ["speech", "This is a speech or sound model"],
      ["voice", "This is a voice model"],
      ["picture", "This is a picture or video model"],
      [undefined, "This version can't open this model yet"],
    ] as const) {
      it(`says what the model's page says and offers Choose another model (${why ?? "a kind it has not learned"})`, async () => {
        options({ cantOpen: true, cantOpenWhy: why });
        await show(failedWith("model_file_invalid", "The model file couldn't be read. It may be incomplete or damaged."));
        expect(text()).toContain("Didn't load");
        expect(screen.getByRole("status").textContent).toBe(sentence);
        expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
        // Model settings… stays: the model's settings say the same, at length.
        expect(screen.getByRole("button", { name: "Model settings…" })).toBeTruthy();
        const asked = vi.fn();
        window.addEventListener("app:choose-model", asked);
        await click(screen.getByRole("button", { name: "Choose another model" }));
        window.removeEventListener("app:choose-model", asked);
        expect(asked).toHaveBeenCalledTimes(1);
        expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
      });
    }

    // 0.3.0 Voice: a voice model's header sends the person to Voice too, failed or not loaded.
    it("offers Open Voice for a voice model, and for no other", async () => {
      const opened = vi.fn();
      window.addEventListener("app:open-voice", opened);
      options({ cantOpen: true, cantOpenWhy: "voice" });
      await show(failedWith("model_file_invalid", "The model file couldn't be read."));
      await click(screen.getByRole("button", { name: "Open Voice" }));
      expect(screen.getByRole("button", { name: "Choose another model" })).toBeTruthy();
      cleanup();
      await show(status({ state: "stopped", modelPath: null, modelName: null, nCtx: null }));
      expect(text()).toContain("This is a voice model");
      await click(screen.getByRole("button", { name: "Open Voice" }));
      window.removeEventListener("app:open-voice", opened);
      expect(opened).toHaveBeenCalledTimes(2);
      expect(opened.mock.calls.map((c) => (c[0] as CustomEvent).detail)).toEqual(["models", "models"]);
      cleanup();
      options({ cantOpen: true, cantOpenWhy: "speech" });
      await show(status({ state: "stopped", modelPath: null, modelName: null, nCtx: null }));
      expect(screen.queryByRole("button", { name: "Open Voice" })).toBeNull();
    });

    it("offers no second try for a kind the runner said it does not know, whatever the list says", async () => {
      // A development build's runner, or the ROCm download: the list could not say beforehand.
      options({});
      await show(failedWith("unknown_architecture", "This version can't open this kind of model yet."));
      expect(screen.getByRole("status").textContent).toBe("This version can't open this model yet");
      expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
      expect(screen.getByRole("button", { name: "Choose another model" })).toBeTruthy();
    });

    // Fix round 1: the failure's own sentence is long, and the header cut it at two lines
    // ("… not a GGU…"). The header says it in the page's short words, which fit, and keeps the
    // whole sentence as the tooltip (the error banner and Model settings… have it too).
    it("offers no second try for a file that could not be read, in short words that fit", async () => {
      options({});
      const words =
        "The model file couldn't be read. It may be incomplete or damaged, not a GGUF model, or made in an early or unusual layout.";
      await show(failedWith("model_file_invalid", words));
      const reason = screen.getByRole("status");
      expect(reason.textContent).toBe("Can't be read");
      expect(reason.getAttribute("title")).toBe(words);
      expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
      expect(screen.getByRole("button", { name: "Choose another model" })).toBeTruthy();
    });

    it("keeps Try again for a failure that can pass the next time", async () => {
      options({});
      for (const code of ["out_of_memory", "context_too_large", "port_in_use", "unknown"] as const) {
        await show(failedWith(code, "This model needs more memory than is free."));
        expect(screen.getByRole("status").textContent).toBe("This model needs more memory than is free.");
        expect(screen.queryByRole("button", { name: "Choose another model" })).toBeNull();
        await click(screen.getByRole("button", { name: "Try again" }));
        expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/a.gguf", null, true);
        cleanup();
        vi.clearAllMocks();
      }
      // A status without the failure's code (nothing says a second try cannot work).
      await show(status({ state: "failed", error: { code: "load_failed", message: "x", nextStep: "", details: "" } }));
      expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    });

    it("says it in place of Load when the app refused the load before anything was stopped", async () => {
      // The chat is on a file the picker dims; another model (or none) is loaded.
      options({ cantOpen: true, cantOpenWhy: "speech" });
      await show(status({ state: "stopped", modelPath: null, modelName: null, nCtx: null }));
      expect(text()).toContain("This is a speech or sound model");
      expect(text()).not.toContain("Not loaded");
      expect(screen.queryByRole("button", { name: "Load" })).toBeNull();
      const asked = vi.fn();
      window.addEventListener("app:choose-model", asked);
      await click(screen.getByRole("button", { name: "Choose another model" }));
      window.removeEventListener("app:choose-model", asked);
      expect(asked).toHaveBeenCalledTimes(1);
      expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
      cleanup();
      // A model the list does not dim keeps Load.
      options({});
      await show(status({ state: "stopped", modelPath: null, modelName: null, nCtx: null }));
      expect(text()).toContain("Not loaded");
      expect(screen.getByRole("button", { name: "Load" })).toBeTruthy();
    });
  });

  it("says only Load in the narrowest header, where the usage icons keep their room (0.0.6 item 6)", async () => {
    // jsdom has no layout: the classes are checked here, the real widths in the fine-control e2e.
    for (const [unloadedPath, words] of [
      ["/models/a.gguf", "Unloaded to free memory"],
      [null, "Not loaded"],
    ] as const) {
      await show(status({ state: "stopped", modelPath: null, modelName: null, nCtx: null, unloadedPath }));
      const load = screen.getByRole("button", { name: "Load" });
      const line = load.parentElement as HTMLElement;
      expect(line.getAttribute("data-model-state")).toBe("unloaded");
      const shown = screen.getByText(words);
      expect(shown.className).toContain("@max-xl:hidden");
      expect((shown.nextElementSibling as HTMLElement).className).toContain("@max-xl:hidden");
      expect(load.className.split(" ").filter((c) => c === "hidden" || c.endsWith(":hidden"))).toEqual([]);
      cleanup();
    }
  });
});

describe("RuntimeIndicator: where the model went (0.0.6 item 6)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null });
    useRestartNote.setState({ shown: false });
  });
  afterEach(cleanup);

  const PARTIAL =
    "Part of the model runs on the processor, so replies are slower. Save memory or a smaller memory size lets more fit on the graphics card.";
  const notes = (patch: Partial<RuntimeStatus>) =>
    runtimeNotes(status(patch), { restarted: false, hasMessages: false }).map((n) => n.text);

  it("says part of the model runs on the processor from the ready line's report, expert parts included", async () => {
    // As much as fits left 11 of 41 layers on the processor.
    expect(notes({ placement: placement({ custom: false, layersAbout: true }) })).toEqual([PARTIAL]);
    // All layers on the card, but the expert parts of some on the processor.
    expect(notes({ placement: placement({ custom: false, layersOnGraphics: 41, expertLayersOnProcessor: 19 }) })).toEqual([PARTIAL]);
    // Only amounts known after As much as fits: the rest is on the processor.
    expect(notes({ placement: placement({ custom: false, layersAbout: true, layersOnGraphics: null }) })).toEqual([PARTIAL]);
    expect(notes({ placement: placement({ custom: false, layersAbout: true, layersOnGraphics: null, units: null }) })).toEqual([
      PARTIAL,
    ]);
    // Everything on the card: no note.
    expect(notes({ placement: placement({ custom: false, layersOnGraphics: 41 }) })).toEqual([]);
    // The report wins over the old layer counts.
    expect(notes({ offloadedLayers: 10, totalLayers: 20, placement: placement({ custom: false, layersOnGraphics: 41 }) })).toEqual([]);
    await show(status({ placement: placement({ custom: false, layersAbout: true }) }));
    expect(screen.getByRole("status").textContent).toContain(PARTIAL);
    expect(screen.getByRole("button", { name: "Model settings…" })).toBeTruthy();
  });

  it("says nothing of the kind for a placement chosen in Fine control, or with nothing on the card", () => {
    expect(notes({ placement: placement({ custom: true }) })).toEqual([]);
    expect(notes({ placement: placement({ custom: true, layersOnGraphics: 41, expertLayersOnProcessor: 20 }) })).toEqual([]);
    expect(notes({ placement: placement({ custom: false, graphics: null, layersOnGraphics: 0 }) })).toEqual([]);
    // Only amounts known: All of it puts every layer on the card, so no note...
    expect(notes({ placement: placement({ custom: false, layersOnGraphics: null }) })).toEqual([]);
    expect(partOnProcessor(status({ backend: "cpu", placement: placement({ custom: false, layersAbout: true }) }))).toBe(true);
    // Without a report (a backend without item 6) the old layer counts still work.
    const old = status({ offloadedLayers: 10, totalLayers: 20 }) as Partial<RuntimeStatus>;
    delete old.placement;
    expect(partOnProcessor(old as RuntimeStatus)).toBe(true);
  });

  it("words the two new retries in the loading line and after the load", async () => {
    await show(status({ state: "starting", progress: null, loadStage: { kind: "retryingWithoutFastAttention", backend: "vulkan" } }));
    expect(document.body.textContent).toContain("Loading model · Trying again without Fast attention");
    cleanup();
    expect(
      notes({ adjustments: [{ kind: "retryingWithLessGpu", backend: "vulkan", custom: true, chosenLayers: 40 }], placement: placement({ custom: false, layersAbout: true }) }),
    ).toEqual([
      "The 40 layers you chose didn't fit on the graphics card, so As much as fits was used for this load. Choose fewer layers in Fine control.",
    ]);
    const after = runtimeNotes(status({ adjustments: [{ kind: "retryingWithoutFastAttention", backend: "vulkan" }] }), {
      restarted: false,
      hasMessages: false,
    });
    expect(after.map((n) => [n.text, n.action])).toEqual([
      ["Fast attention doesn't work with this graphics card, so it was turned off for this load.", "settings"],
    ]);
  });
});

describe("RuntimeIndicator: a chat load waits while Studio uses the graphics card (0.1.0)", () => {
  const WAITING = "Studio is using the graphics card. The chat model loads when it finishes.";
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null });
    useRestartNote.setState({ shown: false });
    useStudio.setState({ live: {} });
  });
  afterEach(cleanup);

  it("a chat load waiting for Studio says so and can stop the Studio job", async () => {
    vi.mocked(studioApi.studioCancel).mockResolvedValue({ ...LOCAL_RUN, status: "cancelled", seq: LOCAL_RUN.seq + 1 });
    useStudio.setState({
      live: {
        done: { ...LOCAL_RUN, id: "done" },
        "local-run": { ...LOCAL_RUN, status: "running", outputs: [] },
      },
    });
    // Studio unloaded the chat model to make room; loading it again waits.
    await show(status({ state: "stopped", unloadedPath: "/models/a.gguf", waitingForStudio: true }));
    screen.getByText(WAITING);
    expect(screen.queryByRole("button", { name: "Load" })).toBeNull();
    await click(screen.getByRole("button", { name: "Stop Studio job" }));
    expect(studioApi.studioCancel).toHaveBeenCalledWith("local-run");
    expect(useStudio.getState().live["local-run"]?.status).toBe("cancelled");
  });

  it("under the ready line of the model loaded now, and without a job to stop when none is known", async () => {
    await show(status({ waitingForStudio: true }));
    expect(document.querySelector("[data-ready-line]")).not.toBeNull();
    screen.getByText(WAITING);
    expect(screen.queryByRole("button", { name: "Stop Studio job" })).toBeNull();
  });

  it("says nothing of Studio while no load waits for it", async () => {
    useStudio.setState({ live: { "local-run": { ...LOCAL_RUN, status: "running" } } });
    await show(status());
    expect(screen.queryByText(WAITING)).toBeNull();
  });
});

// [0.3.0 F2] One local model is loaded at a time, and each chat remembers its own. The header of
// a chat on model B showed model A's state under B's name: its ready line, how much it
// remembers and its menu, or its load. The state is the chat's only when the model is.
describe("RuntimeIndicator: a chat whose model is not the one loaded (0.3.0)", () => {
  const B = "local:/models/b.gguf";
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
    useStudio.setState({ live: {} });
  });
  afterEach(cleanup);

  it("says Not loaded while another model is ready, and Load loads the chat's own", async () => {
    await show(status({ settingsChanged: true }), chat(B));
    // Nothing of model A: its ready line, its memory, its notes.
    expect(document.querySelector("[data-ready-line]")).toBeNull();
    expect(text()).not.toMatch(/Remembers|24,000|Change|Settings changed/);
    expect(ipcMock.shareStatus).not.toHaveBeenCalled();
    const load = screen.getByRole("button", { name: "Load" });
    expect((load.parentElement as HTMLElement).getAttribute("data-model-state")).toBe("unloaded");
    expect(text()).toContain("Not loaded");
    await click(load);
    await vi.waitFor(() => expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/b.gguf", null, true));
  });

  it("does not show another model's load, or why it failed", async () => {
    await show(status({ state: "starting", progress: 0.45, loadStage: { kind: "readingModel" } }), chat(B));
    expect(document.querySelector("[data-loading-line]")).toBeNull();
    expect(text()).not.toContain("Loading model");
    expect(screen.getByRole("button", { name: "Load" })).toBeTruthy();
    cleanup();
    await show(
      status({
        state: "failed",
        error: { code: "load_failed", message: "This model doesn't fit.", nextStep: "", details: "" },
      }),
      chat(B),
    );
    expect(text()).not.toMatch(/Didn't load|This model doesn't fit\./);
    // Try again and Model settings… there are model A's.
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Model settings…" })).toBeNull();
    expect(text()).toContain("Not loaded");
    await click(screen.getByRole("button", { name: "Load" }));
    await vi.waitFor(() => expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/b.gguf", null, true));
  });

  it("keeps the waiting line and its Cancel while a change waits for the loaded model", async () => {
    // The chat picked model B while a reply was written with model A: B loads when it ends.
    useWaiting.setState({ change: "switch", kind: "switch" });
    await show(status({ reloadWaiting: true }), chat(B));
    expect(document.querySelector("[data-ready-line]")).toBeNull();
    expect(text()).toContain("Not loaded");
    expect(screen.getByRole("button", { name: "Load" })).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("Changes the model when the reply ends");
    expect(ipcMock.modelBusy).toHaveBeenCalled();
    await click(screen.getByRole("button", { name: "Cancel" }));
    expect(ipcMock.cancelPendingReload).toHaveBeenCalled();
  });

  it("says a load waits for Studio without the other model's ready line", async () => {
    await show(status({ waitingForStudio: true }), chat(B));
    expect(document.querySelector("[data-ready-line]")).toBeNull();
    expect(text()).not.toMatch(/Remembers|24,000/);
    screen.getByText("Studio is using the graphics card. The chat model loads when it finishes.");
  });

  it("still shows its own model's states", async () => {
    await show(status({ modelPath: "/models/b.gguf", modelName: "b.gguf" }), chat(B));
    expect(text()).toContain("Remembers about 24,000 words");
    cleanup();
    await show(status({ modelPath: "/models/b.gguf", modelName: "b.gguf", state: "starting", progress: null }), chat(B));
    expect(text()).toContain("Loading model…");
    cleanup();
    await show(status({ modelPath: "/models/b.gguf", modelName: "b.gguf", state: "failed" }), chat(B));
    expect(text()).toContain("Didn't load");
  });
});

// [0.3.0 F2, fix round 1] A pick gives the chat its model and then asks for the load: until
// the app started it, the header said "Not loaded · Load" over a load that was already on
// its way. The store now says which model a running switch loads.
describe("RuntimeIndicator: a switch to this chat's model runs (0.3.0)", () => {
  const B = "local:/models/b.gguf";
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
    useStudio.setState({ live: {} });
  });
  afterEach(() => {
    cleanup();
    useWaiting.setState({ change: null, kind: null, path: null });
  });

  it.each([
    ["is still ready", status()],
    ["is being unloaded", status({ state: "stopping" })],
    ["has just been unloaded", status({ state: "stopped", modelPath: null, modelName: null, nCtx: null })],
    ["failed to load before", status({ state: "failed" })],
  ])("says the model loads, in the words of its own load, while the other model %s", async (_what, runtime) => {
    useWaiting.setState({ change: null, kind: "switch", path: "/models/b.gguf" });
    await show(runtime, chat(B));
    const line = document.querySelector("[data-loading-line]") as HTMLElement;
    expect(line.getAttribute("data-tip")).toBe("Loading model…");
    expect(line.getAttribute("data-header-state")).toBe("loading");
    expect((line.querySelector("[data-loading='start']") as HTMLElement).textContent).toBe("Loading model");
    // Nothing to click twice, and nothing of the other model.
    expect(screen.queryByRole("button", { name: "Load" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Model menu" })).toBeNull();
    expect(text()).not.toMatch(/Not loaded|Unloading|Didn't load|Remembers/);
  });

  it("goes on to the load's own stage and percentage once the app starts it", async () => {
    useWaiting.setState({ change: null, kind: "switch", path: "/models/b.gguf" });
    await show(
      status({ modelPath: "/models/b.gguf", modelName: "b.gguf", state: "starting", progress: 0.45, loadStage: { kind: "readingModel" } }),
      chat(B),
    );
    expect((document.querySelector("[data-loading-line]") as HTMLElement).getAttribute("data-tip")).toBe(
      "Loading model · Reading the model file 45%",
    );
  });

  it("leaves this chat's header alone when the switch loads another chat's model", async () => {
    useWaiting.setState({ change: null, kind: "switch", path: "/models/c.gguf" });
    await show(status(), chat(B));
    expect(document.querySelector("[data-loading-line]")).toBeNull();
    expect(text()).toContain("Not loaded");
    expect(screen.getByRole("button", { name: "Load" })).toBeTruthy();
    cleanup();
    // Nor a chat on the loaded model: its ready line stays.
    await show(status(), chat("local:/models/a.gguf"));
    expect(document.querySelector("[data-loading-line]")).toBeNull();
    expect(text()).toContain("Remembers about 24,000 words");
  });

  it("says the switch waits, with Cancel, while it waits for the reply to end", async () => {
    // "Restart when it ends": the model that is loaded goes on writing the reply.
    useWaiting.setState({ change: "switch", kind: "switch", path: "/models/b.gguf" });
    await show(status({ reloadWaiting: true }), chat(B));
    expect(document.querySelector("[data-loading-line]")).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("Changes the model when the reply ends");
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
    cleanup();
    // A wait the backend started on its own (something began to use the model after the check).
    useWaiting.setState({ change: null, kind: "switch", path: "/models/b.gguf" });
    await show(status({ reloadWaiting: true }), chat(B));
    expect(document.querySelector("[data-loading-line]")).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("Changes the model when the reply ends");
  });

  it("says a load waits for Studio rather than that it loads", async () => {
    useWaiting.setState({ change: null, kind: "switch", path: "/models/b.gguf" });
    await show(status({ waitingForStudio: true }), chat(B));
    expect(document.querySelector("[data-loading-line]")).toBeNull();
    screen.getByText("Studio is using the graphics card. The chat model loads when it finishes.");
  });
});

// [0.3.0 F2, fix round 1] "Unload to free memory" was only in the ready line's menu, which a
// chat on another model no longer shows: a person in a chat on model B could not free model
// A's memory. The not-loaded line keeps the Model menu while another model is ready.
describe("RuntimeIndicator: freeing the loaded model's memory from a chat on another model (0.3.0)", () => {
  const B = "local:/models/b.gguf";
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
    useStudio.setState({ live: {} });
  });
  afterEach(cleanup);

  it("has a Model menu with one item, which names the loaded model and unloads it", async () => {
    await show(status(), chat(B));
    await openMenu();
    const items = screen.getAllByRole("menuitem");
    expect(items.map((i) => i.textContent?.trim())).toEqual(["Unload a.gguf to free memory"]);
    // Reload and Model settings… there would be model A's, in a chat on model B.
    expect(screen.queryByRole("menuitem", { name: /Reload/ })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: /Model settings/ })).toBeNull();
    expect(screen.getByRole("menu").textContent).not.toMatch(/Remembers|runs on/);
    await click(items[0] as HTMLElement);
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(true);
    expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
  });

  it("asks first when the loaded model is busy, as Unload to free memory does", async () => {
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    await show(status(), chat(B));
    await openMenu();
    await click(screen.getByRole("menuitem", { name: "Unload a.gguf to free memory" }));
    expect(screen.getByText("A reply is being written. Stop it and unload the model?")).toBeTruthy();
    expect(ipcMock.unloadModel).not.toHaveBeenCalled();
    await click(screen.getByRole("button", { name: "Stop and unload" }));
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(false);
  });

  it("shows the loaded model's file name with hidden and right-to-left characters as codes", async () => {
    await show(status({ modelName: "X-\u202Efuug.Q4_K_M.gguf\u200B", modelPath: "/models/X-\u202Efuug.Q4_K_M.gguf\u200B" }), chat(B));
    await openMenu();
    const item = screen.getByRole("menuitem");
    expect(item.textContent?.trim()).toBe("Unload X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B} to free memory");
    expect(item.querySelector('bdi[dir="ltr"]')?.textContent).toBe("X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B}");
    expect(new XMLSerializer().serializeToString(document.body)).not.toMatch(/[\u202E\u200B]/);
  });

  it("keeps the not-loaded line as it was: the state, then Load, and only Load in the narrowest header", async () => {
    await show(status(), chat(B));
    const load = screen.getByRole("button", { name: "Load" });
    const line = load.parentElement as HTMLElement;
    expect(line.getAttribute("data-model-state")).toBe("unloaded");
    const menu = screen.getByRole("button", { name: "Model menu" });
    expect(line.firstElementChild).toBe(menu);
    // The menu's button is the state's words; the words and the dot before Load go in the
    // narrowest header, the button stays (its mark) so the memory can be freed at any width.
    const words = screen.getByText("Not loaded");
    expect(menu.contains(words)).toBe(true);
    expect(words.className).toContain("@max-xl:hidden");
    // (No class that hides the button at some width; `overflow-hidden` clips, it does not hide.)
    expect(menu.className.split(" ").filter((c) => c === "hidden" || c.endsWith(":hidden"))).toEqual([]);
    // [0.3.0 C4] A menu button at every width: the app's "more" mark (three dots, as Studio's
    // menu) before the words, in a box a pointer can hit (jsdom has no layout: 24 pixels high
    // and at least as wide in the browser, measured in the preview harness; 24 by 24 alone in
    // the narrowest header), which says it can be pressed, and takes the one focus ring.
    for (const c of ["h-6", "min-w-6", "hover:bg-bg-muted", "focus-visible:ring-2", "@max-xl:size-6", "@max-xl:justify-center"]) {
      expect(menu.className.split(" "), c).toContain(c);
    }
    const mark = menu.firstElementChild as Element;
    expect(mark.tagName.toLowerCase()).toBe("svg");
    expect(mark.classList.contains("lucide-ellipsis")).toBe(true);
    expect(mark.getAttribute("aria-hidden")).toBe("true");
    expect([...mark.classList].filter((c) => c === "hidden" || c.endsWith(":hidden"))).toEqual([]);
    expect(mark.nextElementSibling).toBe(words);
    // The grey dot it replaces is gone: the model's own dot is on its name now.
    expect(menu.querySelector(".rounded-full")).toBeNull();
    expect(menu.getAttribute("aria-label")).toBe("Model menu");
    expect(load.className.split(" ").filter((c) => c === "hidden" || c.endsWith(":hidden"))).toEqual([]);
    expect((load.previousElementSibling as HTMLElement).className).toContain("@max-xl:hidden");
  });

  it("is offered only while another model is ready", async () => {
    for (const runtime of [
      status({ state: "starting" }),
      status({ state: "failed" }),
      status({ state: "stopped", modelPath: null, modelName: null, nCtx: null }),
      status({ state: "stopped", modelPath: null, modelName: null, nCtx: null, unloadedPath: "/models/a.gguf" }),
    ]) {
      await show(runtime, chat(B));
      expect(screen.getByRole("button", { name: "Load" }), runtime.state).toBeTruthy();
      expect(screen.queryByRole("button", { name: "Model menu" }), runtime.state).toBeNull();
      cleanup();
    }
  });

  it("leaves the menu of the chat's own loaded model as it was", async () => {
    await show(status());
    await openMenu();
    expect(screen.getAllByRole("menuitem").map((i) => i.textContent?.trim())).toEqual([
      "Reload",
      "Model settings…",
      "Unload to free memory",
    ]);
  });
});

// [0.3.0 P1 item 12] The waiting line and Studio's wait in the header. Their first line sits on
// the chip's centre line (`data-lines-below` and a top padding that puts it 16 pixels down), and
// they keep the header inside the e2e limit of 112 pixels at 720 pixels wide. Under 42rem the
// ready line already sits on a header of 109 pixels, and any line 8 pixels down would make it
// 117: there the ready line and the line under it take the chip's height, centred on it as a
// pair, and the line under it is one line.
describe("RuntimeIndicator: the waiting states' lines (0.3.0 P1)", () => {
  const B = "local:/models/b.gguf";
  const WAITING = "Studio is using the graphics card. The chat model loads when it finishes.";
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
    useStudio.setState({ live: {} });
  });
  afterEach(() => {
    cleanup();
    useWaiting.setState({ change: null, kind: null, path: null });
  });
  const classes = (el: Element | null) => (el as HTMLElement).className.split(" ");

  it("centres the ready line with the waiting line under it", async () => {
    await show(status({ reloadWaiting: true }));
    const box = document.querySelector("[data-header-state='ready']") as HTMLElement;
    expect(box.hasAttribute("data-lines-below")).toBe(true);
    expect(classes(box)).toContain("justify-center");
    // The words whole in a tooltip, where the line is cut.
    const words = screen.getByRole("status").querySelector("span") as HTMLElement;
    expect(words.textContent).toBe("Restarts when the reply ends");
    expect(words.getAttribute("data-tip")).toBe("Restarts when the reply ends");
    expect(classes(words)).toContain("truncate");
  });

  it("puts Studio's wait under the ready line in one line", async () => {
    useStudio.setState({ live: { "local-run": { ...LOCAL_RUN, status: "running", outputs: [] } } });
    await show(status({ waitingForStudio: true }));
    const box = document.querySelector("[data-header-state='ready']") as HTMLElement;
    expect(box.hasAttribute("data-lines-below")).toBe(true);
    expect(classes(box)).toContain("justify-center");
    const sentence = screen.getByText(WAITING);
    // [Task M1] Whole in its tooltip, on hover and on keyboard focus.
    expect(await tipOf(sentence)).toBe(WAITING);
    expect(classes(sentence)).toContain("truncate");
    expect(classes(sentence)).not.toContain("line-clamp-2");
    expect(screen.getByRole("button", { name: "Stop Studio job" })).toBeTruthy();
  });

  it("puts the waiting line under a not-loaded state", async () => {
    useWaiting.setState({ change: "switch", kind: "switch" });
    await show(status({ reloadWaiting: true }), chat(B));
    const load = screen.getByRole("button", { name: "Load" });
    const box = load.closest("[data-lines-below]") as HTMLElement;
    expect(box).not.toBeNull();
    expect(box.contains(screen.getByRole("status"))).toBe(true);
    expect(classes(box)).toContain("justify-center");
    expect(classes(load.parentElement)).toContain("min-h-6");
    cleanup();
    useApp.setState({ runtime: status({ reloadWaiting: true }), detail: chat(B), modelOptions: [] });
    render(<RuntimeIndicator quiet />);
    const quietBox = document.querySelector("[data-lines-below]") as HTMLElement;
    expect(quietBox.contains(screen.getByRole("status"))).toBe(true);
  });

  it("puts Studio's wait beside a chat whose model is not loaded, Stop on its first line", async () => {
    useStudio.setState({ live: { "local-run": { ...LOCAL_RUN, status: "running", outputs: [] } } });
    await show(status({ state: "stopped", unloadedPath: "/models/a.gguf", waitingForStudio: true }));
    const box = document.querySelector("[data-header-state='waiting-for-studio']") as HTMLElement;
    expect(box.hasAttribute("data-lines-below")).toBe(true);
    expect(classes(box)).toContain("justify-center");
    const row = screen.getByRole("status");
    for (const c of ["items-start", "leading-4"]) expect(classes(row)).toContain(c);
    expect(classes(row)).not.toContain("items-center");
    const sentence = screen.getByText(WAITING);
    expect(classes(sentence)).toContain("line-clamp-2");
    expect(await tipOf(sentence)).toBe(WAITING);
    expect(row.contains(screen.getByRole("button", { name: "Stop Studio job" }))).toBe(true);
  });

  // Task M1 (Task P1's minor): the sentence is cut (one line under the ready line, two in place of
  // the state), and its second half was only in a tooltip a pointer opens. Wrapped whole it makes
  // the header 150 pixels high at 720 pixels wide, past the limit of 112, so it stays cut and the
  // keyboard reaches it: its tooltip shows on focus, and a screen reader reads it whole.
  it("lets the keyboard reach Studio's wait sentence, which then shows whole and is read whole", async () => {
    useStudio.setState({ live: { "local-run": { ...LOCAL_RUN, status: "running", outputs: [] } } });
    for (const rt of [status({ waitingForStudio: true }), status({ state: "stopped", unloadedPath: "/models/a.gguf", waitingForStudio: true })]) {
      await show(rt);
      const sentence = screen.getByText(WAITING);
      // In the Tab order, between the chat's model and Stop Studio job.
      expect(sentence.tabIndex).toBe(0);
      expect(await tipOf(sentence)).toBe(WAITING);
      expect(document.activeElement).toBe(sentence);
      // Its words are the whole sentence (the page only hides the end), and it is described by it.
      expect(sentence.textContent).toBe(WAITING);
      const described = sentence.getAttribute("aria-describedby");
      expect(described && document.getElementById(described)?.textContent).toBe(WAITING);
      // The browser's own tooltip would show beside the app's on hover.
      expect(sentence.hasAttribute("title")).toBe(false);
      cleanup();
    }
  });
});

describe("RuntimeIndicator: compact status chip (0.5.0 B1.1)", () => {
  const A = "local:/models/a.gguf";
  const B = "local:/models/b.gguf";
  const CLOUD = "provider:2:anthropic/claude-sonnet-4.5";

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
    useStudio.setState({ live: {} });
  });
  afterEach(() => {
    cleanup();
    useApp.setState({ generation: null, detail: null, runtime: null, modelOptions: [] });
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
  });

  it("B1: compactStatus gives each state its dot, word and name", () => {
    const base = {
      runtime: status(),
      modelRef: A,
      waiting: false,
      switchPath: null,
      cantOpen: false,
      hasNotes: false,
      hasExtra: false,
    };
    // ready, nothing under it (including no usage number)
    expect(compactStatus(base)).toEqual({ kind: "ready", dot: null, word: null, label: "Model ready" });
    // ready with a note
    expect(compactStatus({ ...base, hasNotes: true })).toEqual({
      kind: "readyNote",
      dot: "amber",
      word: null,
      label: "Model ready, with a note",
    });
    // loading with percentage and before percentage
    expect(compactStatus({ ...base, runtime: status({ state: "starting", progress: 0.45 }) })).toEqual({
      kind: "loading",
      dot: "spinner",
      word: "45%",
      label: "Loading the model, 45%",
    });
    expect(compactStatus({ ...base, runtime: status({ state: "starting", progress: null }) })).toEqual({
      kind: "loading",
      dot: "spinner",
      word: "Loading",
      label: "Loading the model",
    });
    // failed
    expect(compactStatus({ ...base, runtime: status({ state: "failed" }) })).toEqual({
      kind: "failed",
      dot: "red",
      word: "Didn't load",
      label: "Didn't load",
    });
    // can't open
    expect(compactStatus({ ...base, modelRef: B, cantOpen: true })).toEqual({
      kind: "cantOpen",
      dot: "red",
      word: "Can't open",
      label: "Can't open",
    });
    // not loaded (another chat's model ready)
    expect(compactStatus({ ...base, modelRef: B })).toEqual({
      kind: "notLoaded",
      dot: null,
      word: "Not loaded",
      label: "Not loaded",
    });
    // unloading
    expect(compactStatus({ ...base, runtime: status({ state: "stopping" }) })).toEqual({
      kind: "unloading",
      dot: "spinner",
      word: "Unloading",
      label: "Unloading",
    });
    // waiting wins over ready, ready with a note, and not loaded
    expect(compactStatus({ ...base, waiting: true })).toEqual({
      kind: "waiting",
      dot: "amber",
      word: "Waiting",
      label: "Waiting",
    });
    expect(compactStatus({ ...base, hasNotes: true, waiting: true })).toEqual({
      kind: "waiting",
      dot: "amber",
      word: "Waiting",
      label: "Waiting",
    });
    expect(compactStatus({ ...base, modelRef: B, waiting: true })).toEqual({
      kind: "waiting",
      dot: "amber",
      word: "Waiting",
      label: "Waiting",
    });
    // waiting for Studio
    expect(compactStatus({ ...base, modelRef: B, runtime: status({ waitingForStudio: true }) })).toEqual({
      kind: "waiting",
      dot: "amber",
      word: "Waiting",
      label: "Waiting",
    });
    // endpoint chat with/without extra
    expect(compactStatus({ ...base, modelRef: CLOUD, hasExtra: true })).toEqual({
      kind: "endpoint",
      dot: null,
      word: null,
      label: "How much it can remember",
    });
    expect(compactStatus({ ...base, modelRef: CLOUD, hasExtra: false })).toBeNull();
  });

  it("B1: the chip draws the bar only with both a usage number and a context size; otherwise the empty track or the Gauge icon, never an empty button", () => {
    expect(chipMeter(4000, 16000)).toEqual({ kind: "bar", pct: 25, tone: "bg-accent" });
    expect(chipMeter(12000, 16000)).toEqual({ kind: "bar", pct: 75, tone: "bg-warning" });
    expect(chipMeter(15000, 16000)).toEqual({ kind: "bar", pct: 94, tone: "bg-danger" });
    expect(chipMeter(null, 16000)).toEqual({ kind: "empty" });
    expect(chipMeter(4000, null)).toEqual({ kind: "gauge" });
    expect(chipMeter(null, null)).toEqual({ kind: "gauge" });

    // Drawn chip: used + nCtx -> bar
    useApp.setState({ runtime: status(), detail: chat(A), modelOptions: [] });
    const { rerender } = render(
      <RuntimeIndicator compact used={4000} nCtx={16000} meterTitle="How much it can remember: 4,000 of 16,000 tokens used" />,
    );
    let btn = screen.getByRole("button", { name: "Model ready" });
    expect(btn.querySelector("[data-chip-meter='bar']")).toBeTruthy();

    // used null + nCtx known -> empty track
    rerender(<RuntimeIndicator compact used={null} nCtx={16000} meterTitle={null} />);
    btn = screen.getByRole("button", { name: "Model ready" });
    expect(btn.querySelector("[data-chip-meter='empty']")).toBeTruthy();

    // used known + nCtx null -> Gauge, tooltip, no "tokens" text
    rerender(
      <RuntimeIndicator compact used={4000} nCtx={null} meterTitle="How much it can remember: 4,000 tokens used (about 3,000 words)" />,
    );
    btn = screen.getByRole("button", { name: "Model ready" });
    expect(btn.querySelector("[data-chip-meter='gauge']")).toBeTruthy();
    expect(btn.getAttribute("data-tip")).toBe("How much it can remember: 4,000 tokens used (about 3,000 words)");
    expect(btn.textContent).not.toContain("tokens");

    // both null -> Gauge
    rerender(<RuntimeIndicator compact used={null} nCtx={null} meterTitle={null} />);
    btn = screen.getByRole("button", { name: "Model ready" });
    expect(btn.querySelector("[data-chip-meter='gauge']")).toBeTruthy();

    // endpoint chat with used known and nCtx null -> Gauge named "How much it can remember"
    act(() => {
      useApp.setState({ runtime: status(), detail: chat(CLOUD), modelOptions: [] });
    });
    rerender(
      <RuntimeIndicator
        compact
        extra={<span>4,000 tokens</span>}
        used={4000}
        nCtx={null}
        meterTitle="How much it can remember: 4,000 tokens used"
      />,
    );
    const ep = screen.getByRole("button", { name: "How much it can remember" });
    expect(ep.querySelector("[data-chip-meter='gauge']")).toBeTruthy();
    expect(ep.textContent).not.toContain("tokens");
  });

  it("B1: the compact chip keeps the model settings host mounted while its popover is closed", async () => {
    const { openModelSettings } = await import("./ModelSettings");
    useApp.setState({ runtime: status(), detail: chat(A), modelOptions: [] });
    render(<RuntimeIndicator compact used={null} nCtx={16000} />);
    expect(screen.queryByRole("dialog")).toBeNull();
    await act(async () => {
      openModelSettings("/models/a.gguf");
    });
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledWith("/models/a.gguf");
  });

  it("B1: after a restart the chip shows its note, and once a reply ends the note and the amber dot go with the popover closed", () => {
    const withMsg: ChatDetail = {
      ...chat(A),
      messages: [
        {
          id: 1,
          parentId: null,
          role: "user",
          text: "hi",
          reasoning: null,
          status: "complete",
          modelRef: null,
          promptTokens: null,
          completionTokens: null,
          tokensPerSecond: null,
          error: null,
          createdAt: 0,
          siblingIds: [1],
          imageIds: [],
          documents: [],
          toolCalls: [],
          toolResult: null,
        },
      ],
    };
    useRestartNote.setState({ shown: true });
    useApp.setState({ runtime: status(), detail: withMsg, modelOptions: [], generation: null });
    render(<RuntimeIndicator compact used={1000} nCtx={32768} />);
    expect(document.querySelector("[data-header-status='readyNote']")).toBeTruthy();

    // Start then finish a generation without ever opening the popover.
    act(() => {
      useApp.setState({
        generation: {
          chatId: 1,
          text: "hello",
          reasoning: "",
          tools: [],
          notes: [],
          step: 0,
          since: null,
          contextUsed: null,
          promptTokens: null,
          completionTokens: null,
          nCtx: null,
          tokensPerSecond: null,
        },
      });
    });
    act(() => {
      useApp.setState({ generation: null });
    });
    expect(useRestartNote.getState().shown).toBe(false);
    expect(document.querySelector("[data-header-status='ready']")).toBeTruthy();
    expect(document.querySelector("[data-header-status='readyNote']")).toBeNull();
  });

  it("B3: quiet, the not-loaded line shows no words and no Load, keeps its title, and keeps the Model menu", async () => {
    useApp.setState({ runtime: status(), detail: chat(B), modelOptions: [] });
    render(<RuntimeIndicator quiet />);
    expect(screen.queryByRole("button", { name: "Load" })).toBeNull();
    const quietEl = document.querySelector("[data-header-quiet]") as HTMLElement;
    expect(quietEl).toBeTruthy();
    expect(quietEl.getAttribute("data-model-state")).toBe("unloaded");
    // Only sr-only text, no visible words.
    const srOnly = quietEl.querySelector(".sr-only");
    expect(srOnly?.textContent).toBe("Not loaded");
    const menuBtn = screen.getByRole("button", { name: "Model menu" });
    expect(menuBtn.textContent?.trim()).toBe("");
    await openMenu();
    const unloadItem = screen.getByRole("menuitem", { name: /Unload a\.gguf to free memory/ });
    await click(unloadItem);
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(true);

    // Nothing loaded: no button at all.
    cleanup();
    useApp.setState({
      runtime: status({ state: "stopped", modelPath: null, modelName: null, nCtx: null }),
      detail: chat(B),
      modelOptions: [],
    });
    render(<RuntimeIndicator quiet />);
    expect(screen.queryAllByRole("button")).toHaveLength(0);
    expect(document.querySelector("[data-model-state='unloaded']")).toBeTruthy();
  });

  it("B3: quiet with a change waiting keeps the waiting line and its Cancel", async () => {
    useWaiting.setState({ change: "switch", kind: "switch" });
    useApp.setState({ runtime: status({ reloadWaiting: true }), detail: chat(B), modelOptions: [] });
    await act(async () => {
      render(<RuntimeIndicator quiet />);
    });
    expect(screen.queryByRole("button", { name: "Load" })).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("Changes the model when the reply ends");
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });

  it("B3: compact and quiet, the header draws the quiet line in place of the status chip; a waiting change keeps the Waiting chip", async () => {
    useApp.setState({ runtime: status(), detail: chat(B), modelOptions: [] });
    render(<RuntimeIndicator compact quiet />);
    expect(document.querySelector("[data-header-status]")).toBeNull();
    expect(document.querySelector("[data-header-quiet]")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Model menu" })).toBeTruthy();
    cleanup();

    // Waiting change keeps the Waiting chip, whose popover renders Status quiet + waiting line.
    useWaiting.setState({ change: "switch", kind: "switch" });
    useApp.setState({ runtime: status({ reloadWaiting: true }), detail: chat(B), modelOptions: [] });
    render(<RuntimeIndicator compact quiet />);
    const chip = screen.getByRole("button", { name: "Waiting" });
    expect(chip.getAttribute("data-header-status")).toBe("waiting");
    await click(chip);
    expect(screen.queryByRole("button", { name: "Load" })).toBeNull();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });

  it("B2: Load in the not-loaded line is a bordered button", async () => {
    const { HEADER_CONTROL } = await import("./ui/styles");
    const pickModel = vi.fn(async () => undefined);
    useApp.setState({ runtime: status(), detail: chat(B), modelOptions: [], pickModel });
    render(<RuntimeIndicator />);
    const load = screen.getByRole("button", { name: "Load" });
    const cls = load.className.split(" ");
    for (const c of [...HEADER_CONTROL.split(" "), "border", "border-border", "bg-surface", "px-2.5"]) {
      expect(cls, c).toContain(c);
    }
    expect(cls).not.toContain("underline");
    expect(load.closest("[data-model-state='unloaded']")).toBeTruthy();
    await click(load);
    expect(pickModel).toHaveBeenCalledWith(B);
  });

  it("B2: Choose another model for a file this version can't open is the same bordered button, and Open Voice stays a link", async () => {
    const { HEADER_CONTROL } = await import("./ui/styles");
    useApp.setState({
      runtime: status(),
      detail: chat(B),
      modelOptions: [{ ref: B, label: "b.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "voice" }],
    });
    render(<RuntimeIndicator />);
    const choose = screen.getByRole("button", { name: "Choose another model" });
    const cls = choose.className.split(" ");
    for (const c of [...HEADER_CONTROL.split(" "), "border", "border-border", "bg-surface", "px-2.5"]) {
      expect(cls, c).toContain(c);
    }
    expect(cls).not.toContain("underline");
    const voice = screen.getByRole("button", { name: "Open Voice" });
    expect(voice.className.split(" ")).toContain("underline");
  });

  it("D3.2: shows idle unload minutes (full and short) with Load, and keeps manual unload wording", async () => {
    const idleRt = status({
      state: "stopped",
      modelPath: null,
      modelName: null,
      unloadedPath: "/models/a.gguf",
      unloadReason: { kind: "idle", minutes: 15 },
    });
    useApp.setState({ runtime: idleRt, detail: chat("local:/models/a.gguf"), modelOptions: [] });
    render(<RuntimeIndicator />);
    expect(screen.getByText("Unloaded: not used for 15 minutes")).toBeTruthy();
    expect(screen.getByText("Unloaded · 15 min")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Load" })).toBeTruthy();
    cleanup();

    const userRt = status({
      state: "stopped",
      modelPath: null,
      modelName: null,
      unloadedPath: "/models/a.gguf",
      unloadReason: { kind: "user" },
    });
    useApp.setState({ runtime: userRt, detail: chat("local:/models/a.gguf"), modelOptions: [] });
    render(<RuntimeIndicator />);
    expect(screen.getByText("Unloaded to free memory")).toBeTruthy();
    expect(screen.queryByText(/not used for/)).toBeNull();
  });
});

// [1.1.0 V5] An Enter or Space held down presses nothing in the header's Model menus. The one that
// opens a menu repeats on its first row (Reload, or Unload), and the one that picks a row repeats on
// the button the focus goes back to. A browser's first keydown has `repeat` false, the repeats true.
describe("RuntimeIndicator: a held Enter or Space on the Model menu (1.1.0 V5)", () => {
  const A = "local:/models/a.gguf";
  const B = "local:/models/b.gguf";

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.modelBusy.mockResolvedValue(IDLE);
    ipcMock.shareStatus.mockResolvedValue(SHARE_OFF);
    useWaiting.setState({ change: null, kind: null, path: null });
    useRestartNote.setState({ shown: false });
    useStudio.setState({ live: {} });
  });
  afterEach(() => {
    cleanup();
    useApp.setState({ detail: null, runtime: null });
  });

  const press = (el: Element, key: string, repeat = false) =>
    act(async () => void fireEvent.keyDown(el, { key, repeat }));
  /** A menu gives the focus back to its button a moment after it closes. */
  const settle = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 0))));

  it.each([
    ["the ready line", "wide", A, ipcMock.reloadLocalModel],
    ["the ready line", "narrow", A, ipcMock.reloadLocalModel],
    ["a chat on another model", "wide", B, ipcMock.unloadModel],
    ["a chat on another model", "narrow", B, ipcMock.unloadModel],
    ["that chat's quiet line", "wide", B, ipcMock.unloadModel],
  ])("picks only with a press of its own: %s, %s header", async (where, header, chatRef, change) => {
    for (const key of ["Enter", " "]) {
      useApp.setState({ runtime: status(), detail: chat(chatRef), modelOptions: [], generation: null, error: null });
      await act(async () =>
        void render(
          <UiProviders>
            <RuntimeIndicator compact={header === "narrow"} quiet={where.endsWith("quiet line")} />
          </UiProviders>,
        ),
      );
      if (header === "narrow") {
        await click(screen.getByRole("button", { name: chatRef === A ? "Model ready" : "Not loaded" }));
      }
      const button = screen.getByRole("button", { name: "Model menu" });
      // The narrow header's popover gives this button the focus: a key held on its chip lands here.
      if (header === "narrow") expect(document.activeElement).toBe(button);

      // The press opens the menu; its repeats land on the first row, which has the focus.
      await press(button, key);
      const first = screen.getAllByRole("menuitem")[0]!;
      expect(document.activeElement, key).toBe(first);
      await press(first, key, true);
      await press(first, key, true);
      expect(change, key).not.toHaveBeenCalled();
      expect(screen.getByRole("menu"), key).toBeTruthy();

      // A new press picks at once. Its repeats on the button the focus goes back to open nothing,
      // and another press opens the menu.
      await press(first, key);
      expect(change, key).toHaveBeenCalledTimes(1);
      await settle();
      expect(document.activeElement, key).toBe(button);
      await press(button, key, true);
      expect(screen.queryByRole("menu"), key).toBeNull();
      await press(button, key);
      expect(screen.getByRole("menu"), key).toBeTruthy();
      cleanup();
      vi.clearAllMocks();
    }
  });

  // The dialog's Close has its first focus, and the key that chose the row repeats on it. A browser
  // clicks it on a repeat of Enter, or as Space is let go after one, unless the repeat is prevented.
  it("closes no dialog with the key that chose Model settings…", async () => {
    for (const key of ["Enter", " "]) {
      await show(status(), chat(A));
      await press(screen.getByRole("button", { name: "Model menu" }), key);
      await press(screen.getByRole("menuitem", { name: "Model settings…" }), key);
      await settle();
      const close = screen.getByRole("dialog", { name: "Settings for this model" }).querySelector('[aria-label="Close"]')!;
      expect(document.activeElement, key).toBe(close);
      expect(fireEvent.keyDown(close, { key, repeat: true }), key).toBe(false);
      expect(fireEvent.keyDown(close, { key, repeat: true }), key).toBe(false);
      // Let go, or pressed anew, it closes the dialog.
      fireEvent.keyUp(close, { key });
      expect(fireEvent.keyDown(close, { key }), key).toBe(true);
      cleanup();
    }
  });

  // With nothing loaded, the popover gives Load the focus, so a key held on the chip repeats on
  // Load. A browser clicks a button on a repeat of Enter; jsdom does not, so what is checked is
  // that the repeat's default action (that click) is prevented.
  it("presses no Load with a held key: the narrow header's popover after an idle unload", async () => {
    useApp.setState({
      runtime: status({
        state: "stopped",
        modelPath: null,
        modelName: null,
        unloadedPath: "/models/a.gguf",
        unloadReason: { kind: "idle", minutes: 15 },
      }),
      detail: chat(A),
      modelOptions: [],
      generation: null,
      error: null,
    });
    await act(async () =>
      void render(
        <UiProviders>
          <RuntimeIndicator compact />
        </UiProviders>,
      ),
    );
    await click(screen.getByRole("button", { name: "Not loaded" }));
    const load = screen.getByRole("button", { name: "Load" });
    expect(document.activeElement).toBe(load);
    for (const key of ["Enter", " "]) {
      expect(fireEvent.keyDown(load, { key, repeat: true }), key).toBe(false);
      // A press of its own is not stopped.
      expect(fireEvent.keyDown(load, { key }), key).toBe(true);
    }
  });
});
