import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type {
  DownloadGroup,
  ImageFileOffer,
  InstalledModel,
  ModelBusy,
  ModelLoadInfo,
  ModelOption,
  RuntimeStatus,
  UpdateStatus,
} from "../../lib/types";
import { FINE_LAUNCH_NONE, fineFacts, processorPicture } from "../fine.fixtures";
import type { LocalModels } from "../studio/types";
import { LOCAL } from "../studio/fixtures/models";
import { formatBytes } from "../../lib/format";

const ipcMock = vi.hoisted(() => ({
  isTauri: () => false,
  listInstalledModels: vi.fn<() => Promise<InstalledModel[]>>(),
  diskUsage: vi.fn(async () => ({ modelsDir: "/models", totalBytes: 2_000_000_000 })),
  modelLoadInfo: vi.fn<(path: string) => Promise<ModelLoadInfo>>(),
  modelBusy: vi.fn<() => Promise<ModelBusy>>(async () => ({ chatTurns: 0, modelChecks: 0, otherApps: 0 })),
  loadLocalModel: vi.fn<(path: string, s?: unknown, w?: boolean) => Promise<boolean>>(async () => true),
  unloadModel: vi.fn<(w?: boolean) => Promise<boolean>>(async () => true),
  deleteModel: vi.fn<(id: number, files: boolean) => Promise<string | null | void>>(async () => undefined),
  getLocalModelSettings: vi.fn(async () => {
    throw new Error("Use must not pass the defaults for all models");
  }),
  setChatModel: vi.fn(async () => undefined),
  getChat: vi.fn(async (id: number) => ({ chat: { id, modelRef: null }, messages: [] })),
  listModelOptions: vi.fn(async () => []),
  // [0.0.7 P2] The image file line of a row with a repository and no image file.
  imageFileOffer: vi.fn<(path: string) => Promise<ImageFileOffer>>(async () => ({ kind: "none" })),
  downloadImageFile: vi.fn<(path: string) => Promise<string>>(async () => "group"),
  onDownloadProgress: vi.fn<(h: (g: DownloadGroup) => void) => Promise<() => void>>(async () => () => undefined),
  // A model this version can't open yet: its row's "Check for updates".
  checkForUpdate: vi.fn<() => Promise<unknown>>(async () => null),
  updateStatus: vi.fn<() => Promise<UpdateStatus>>(),
  onUpdateState: vi.fn(async () => () => undefined),
}));
vi.mock("../../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
// 0.1.0 Studio: the picture and video models installed here, for the line that opens Studio.
const studioApi = vi.hoisted(() => ({ studioLocalModels: vi.fn<() => Promise<LocalModels>>() }));
vi.mock("../studio/api", () => studioApi);

const { Installed } = await import("./Installed");
const { QuestionHost } = await import("../ModelSettings");
const { useApp } = await import("../../store/app");
const { useCompare } = await import("../../store/compare");

function model(id: number, name: string): InstalledModel {
  return {
    id,
    path: `/models/${name}`,
    repo: null,
    fileName: name,
    sizeBytes: 1_000_000_000,
    source: "download",
    projectorPath: null,
    summary: null,
    architectureSupported: true,
  };
}

function info(path: string, patch: Partial<ModelLoadInfo> = {}): ModelLoadInfo {
  return {
    path,
    fileName: path.split("/").pop() ?? path,
    sizeBytes: 1_000_000_000,
    trainedCtx: 40_960,
    thinking: false,
    vision: false,
    overrides: {
      context: "default",
      gpu: "default",
      saveMemory: "default",
      keepInMemory: "default",
      device: "default",
      thinkingLimit: "default",
      fasterReplies: "default",
    },
    defaults: {
      ctx: 8192,
      backend: null,
      device: null,
      contextAuto: true,
      gpu: "all",
      saveMemory: false,
      keepInMemory: false,
      thinkingLimit: "noLimit",
      fasterReplies: false,
    },
    resolved: {
      ctx: 24_576,
      ctxChoice: "auto",
      ctxSource: "automatic",
      gpu: "all",
      saveMemory: false,
      keepInMemory: false,
      thinkingLimit: "noLimit",
      backend: null,
      device: null,
      mmproj: null,
      fine: FINE_LAUNCH_NONE,
      speculation: { kind: "none" },
    },
    fit: "green",
    tooLarge: false,
    contextOptions: [{ choice: "auto", tokens: 24_576, fit: "green" }],
    gpuOptions: [],
    devices: [],
    loaded: false,
    olderSettingsLoaded: false,
    autoCtx: null,
    fineFacts: fineFacts(),
    picture: processorPicture(),
    ...patch,
  };
}

function readyOn(path: string): RuntimeStatus {
  return {
    state: "ready",
    backend: "cpu",
    device: null,
    modelPath: path,
    modelName: path.split("/").pop() ?? null,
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
}

const SMALL = model(1, "small.gguf");
const BIG = model(2, "big.gguf");

async function show(onClose = vi.fn()) {
  await act(async () => {
    render(
      <>
        <Installed onClose={onClose} />
        <QuestionHost />
      </>,
    );
  });
  return onClose;
}

function useButtons(): HTMLButtonElement[] {
  return screen.getAllByRole("button", { name: "Use" }) as HTMLButtonElement[];
}

async function click(el: HTMLElement) {
  await act(async () => {
    fireEvent.click(el);
  });
}

/** The row (`li`) whose title is exactly `title`. [0.5.0 B18.1] A file name is under every row's
 *  Details too, so a row is found by its title, not by the first place its name is written. */
function rowTitled(title: string): HTMLElement {
  const name = Array.from(document.querySelectorAll("[data-model-name]")).find((el) => el.textContent === title);
  const row = name?.closest("li");
  if (!row) throw new Error(`no row titled ${title}`);
  return row;
}

/** What a row says about its model: its size, what it can do (chips beside its name), the rest. */
function badgesOf(row: HTMLElement): (string | null)[] {
  const badges = row.querySelector("[data-model-badges]");
  if (!badges) throw new Error("the row has no badges");
  const skills = Array.from(row.querySelectorAll("[data-model-title] .chip")).map((b) => b.textContent);
  const [size = null, ...rest] = Array.from(badges.children).map((b) => b.textContent);
  return [size, ...skills, ...rest];
}

describe("Models → Installed", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listInstalledModels.mockResolvedValue([SMALL, BIG]);
    ipcMock.modelLoadInfo.mockImplementation(async (path) =>
      path === BIG.path ? info(path, { fit: "red" }) : info(path),
    );
    useApp.setState({ runtime: null, activeChatId: 3, detail: null, error: null });
    useCompare.setState({ entries: [] });
    studioApi.studioLocalModels.mockResolvedValue(LOCAL);
  });
  afterEach(cleanup);

  it("shows each model's fit at its own settings", async () => {
    await show();
    expect(screen.getByText("Fits")).toBeTruthy();
    expect(screen.getByText("Too large")).toBeTruthy();
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledWith(SMALL.path);
    expect(ipcMock.modelLoadInfo).toHaveBeenCalledWith(BIG.path);
  });

  it("keeps the newest list when an older read answers later", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(true as never);
    await show();
    const answers: ((list: InstalledModel[]) => void)[] = [];
    ipcMock.listInstalledModels.mockImplementation(() => new Promise((resolve) => answers.push(resolve)));
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    await click(screen.getByRole("button", { name: "Delete big.gguf" }));
    expect(answers).toHaveLength(2);
    await act(async () => answers[1]!([]));
    await act(async () => answers[0]!([BIG]));
    expect(document.querySelectorAll("[data-model-name]")).toHaveLength(0);
    confirm.mockRestore();
  });

  it("Use loads with the model's own settings and closes the dialog", async () => {
    const onClose = await show();
    await click(useButtons()[0] as HTMLButtonElement);
    expect(ipcMock.getLocalModelSettings).not.toHaveBeenCalled();
    expect(ipcMock.setChatModel).toHaveBeenCalledWith(3, "local:/models/small.gguf");
    expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/small.gguf", null, true);
    expect(onClose).toHaveBeenCalled();
    expect(useApp.getState().error).toBeNull();
  });

  it("asks before loading a model marked Too large", async () => {
    const onClose = await show();
    await click(useButtons()[1] as HTMLButtonElement);
    expect(screen.getByText("This model probably needs more memory than this computer has. Load it anyway?")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Cancel" }));
    expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    await click(useButtons()[1] as HTMLButtonElement);
    await click(screen.getByRole("button", { name: "Load anyway" }));
    expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/big.gguf", null, true);
    expect(onClose).toHaveBeenCalled();
  });

  it("asks the D3 question when the loaded model is busy, and stays open after Cancel", async () => {
    const loaded: RuntimeStatus = {
      state: "ready",
      backend: "cpu",
      device: null,
      modelPath: BIG.path,
      modelName: "big.gguf",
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
    useApp.setState({ runtime: loaded });
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 0, modelChecks: 1, otherApps: 0 });
    const onClose = await show();
    await click(useButtons()[0] as HTMLButtonElement);
    expect(screen.getByText("A model check is running. Stop it and restart the model?")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).not.toHaveBeenCalled();
    expect(ipcMock.loadLocalModel).not.toHaveBeenCalled();
    await click(useButtons()[0] as HTMLButtonElement);
    await click(screen.getByRole("button", { name: "Restart when it ends" }));
    expect(ipcMock.loadLocalModel).toHaveBeenCalledWith("/models/small.gguf", null, true);
  });

  it("asks the D3 question before deleting the loaded model while it is busy, and unloads it first", async () => {
    useApp.setState({ runtime: readyOn(SMALL.path) });
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 1, modelChecks: 0, otherApps: 0 });
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    await show();
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    expect(confirm.mock.calls[0]?.[0]).toMatch(/^Delete small\.gguf\? This removes .+ from disk\.$/);
    expect(screen.getByText("A reply is being written. Stop it and restart the model?")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Cancel" }));
    expect(ipcMock.unloadModel).not.toHaveBeenCalled();
    expect(ipcMock.deleteModel).not.toHaveBeenCalled();

    // Restart when it ends: the unload waits for the reply; a cancelled wait deletes nothing.
    ipcMock.unloadModel.mockResolvedValueOnce(false);
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    await click(screen.getByRole("button", { name: "Restart when it ends" }));
    expect(ipcMock.unloadModel).toHaveBeenLastCalledWith(true);
    expect(ipcMock.deleteModel).not.toHaveBeenCalled();

    const order: string[] = [];
    ipcMock.unloadModel.mockImplementationOnce(async () => {
      order.push("unload");
      return true;
    });
    ipcMock.deleteModel.mockImplementationOnce(async () => {
      order.push("delete");
    });
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    await click(screen.getByRole("button", { name: "Stop and restart" }));
    expect(ipcMock.unloadModel).toHaveBeenLastCalledWith(false);
    expect(order).toEqual(["unload", "delete"]);
    expect(ipcMock.deleteModel).toHaveBeenCalledWith(1, true);
    confirm.mockRestore();
  });

  it("deletes a model that is not loaded without asking about the loaded one", async () => {
    useApp.setState({ runtime: readyOn(BIG.path) });
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    await show();
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    expect(ipcMock.modelBusy).not.toHaveBeenCalled();
    expect(ipcMock.unloadModel).not.toHaveBeenCalled();
    expect(ipcMock.deleteModel).toHaveBeenCalledWith(1, true);
    // The loaded model while nothing uses it: unloaded (told to wait, which acts at once), then deleted.
    ipcMock.modelBusy.mockResolvedValue({ chatTurns: 0, modelChecks: 0, otherApps: 0 });
    await click(screen.getByRole("button", { name: "Delete big.gguf" }));
    expect(ipcMock.unloadModel).toHaveBeenCalledWith(true);
    expect(ipcMock.deleteModel).toHaveBeenLastCalledWith(2, true);
    // Cancel on the delete question itself does nothing at all.
    confirm.mockReturnValue(false);
    ipcMock.deleteModel.mockClear();
    await click(screen.getByRole("button", { name: "Delete big.gguf" }));
    expect(ipcMock.deleteModel).not.toHaveBeenCalled();
    confirm.mockRestore();
  });

  // In the app the box is tauri-plugin-dialog's: window.confirm returns a Promise of the
  // answer, not the answer. Delete waits for it.
  it("deletes nothing when the app's confirm box is answered Cancel", async () => {
    useApp.setState({ runtime: readyOn(SMALL.path) });
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(false);
    await show();
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(ipcMock.unloadModel).not.toHaveBeenCalled();
    expect(ipcMock.deleteModel).not.toHaveBeenCalled();
    confirm.mockRestore();
  });

  it("deletes once when the app's confirm box is answered OK", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(true);
    await show();
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(ipcMock.deleteModel).toHaveBeenCalledTimes(1);
    expect(ipcMock.deleteModel).toHaveBeenCalledWith(1, true);
    confirm.mockRestore();
  });

  it("[0.0.7 P6] says when Delete left a model's files in place, and the model leaves the list", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    await show();
    const note = "Removed from the list. Its file is outside the models folder, so it was left where it is.";
    ipcMock.deleteModel.mockResolvedValueOnce(note);
    ipcMock.listInstalledModels.mockResolvedValue([BIG]);
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    expect(ipcMock.deleteModel).toHaveBeenCalledWith(1, true);
    expect(screen.getByText(note)).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Delete small.gguf" })).toBeNull();
    // The next Delete says nothing more.
    ipcMock.deleteModel.mockResolvedValueOnce(null);
    ipcMock.listInstalledModels.mockResolvedValue([]);
    await click(screen.getByRole("button", { name: "Delete big.gguf" }));
    expect(screen.queryByText(note)).toBeNull();
    confirm.mockRestore();
  });

  it("[0.0.7 P6b] asks about what Delete really removes: its image file too, and not files outside the folder", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    ipcMock.listInstalledModels.mockResolvedValue([
      { ...SMALL, deleteBytes: 1_300_000_000, keptOutside: 0 },
      { ...BIG, deleteBytes: 1_000_000_000, keptOutside: 1 },
      { ...model(3, "away.gguf"), deleteBytes: 0, keptOutside: 2 },
      { ...model(4, "gone.gguf"), deleteBytes: 0, keptOutside: 0 },
      { ...model(5, "far.gguf"), deleteBytes: 0, keptOutside: 1 },
      { ...model(6, "lone.gguf"), deleteBytes: 0, keptOutside: 1, onlyImageOutside: true },
      { ...model(7, "twin.gguf"), deleteBytes: 0, keptOutside: 0, keptInUse: 1 },
      { ...model(8, "parts.gguf"), deleteBytes: 0, keptOutside: 0, keptInUse: 2 },
    ]);
    await show();
    await click(screen.getByRole("button", { name: "Delete small.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith("Delete small.gguf? This removes 1.3 GB from disk.");
    await click(screen.getByRole("button", { name: "Delete big.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith(
      "Delete big.gguf? This removes 1.0 GB from disk. Files outside the models folder stay where they are.",
    );
    await click(screen.getByRole("button", { name: "Delete away.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith(
      "Remove away.gguf from the list? Its files are outside the models folder, so they stay where they are.",
    );
    await click(screen.getByRole("button", { name: "Delete gone.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith("Remove gone.gguf from the list? Its file is no longer on disk.");
    await click(screen.getByRole("button", { name: "Delete far.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith(
      "Remove far.gguf from the list? Its file is outside the models folder, so it stays where it is.",
    );
    // Round 2: as the note after Delete says it, and never "no longer on disk" for a file
    // another model on the list uses.
    await click(screen.getByRole("button", { name: "Delete lone.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith(
      "Remove lone.gguf from the list? Its image file is outside the models folder, so it stays where it is.",
    );
    await click(screen.getByRole("button", { name: "Delete twin.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith(
      "Remove twin.gguf from the list? Another model on the list uses its file, so it stays where it is.",
    );
    await click(screen.getByRole("button", { name: "Delete parts.gguf" }));
    expect(confirm).toHaveBeenLastCalledWith(
      "Remove parts.gguf from the list? Another model on the list uses its files, so they stay where they are.",
    );
    expect(ipcMock.deleteModel).not.toHaveBeenCalled();
    confirm.mockRestore();
  });

  it("says what the model was made for in plain words: tokens with words, no jargon badges", async () => {
    ipcMock.listInstalledModels.mockResolvedValue([
      {
        ...SMALL,
        summary: {
          architecture: "qwen3moe",
          quantization: "Q4_K_M",
          sizeLabel: null,
          contextLength: 40_960,
          templateTools: true,
          templateThinking: false,
          isMoe: true,
        },
      },
    ]);
    await show();
    // [0.5.0 B18.1] Beside the size, what it can do, in words; the exact count and the
    // part-at-a-time line are under Details.
    expect(screen.getByText("remembers about 30,000 words")).toBeTruthy();
    const details = document.querySelector("[data-model-details]") as HTMLElement;
    expect(within(details).getByText("40,960 tokens, about 30,000 words")).toBeTruthy();
    expect(within(details).getByText("uses part of itself at a time")).toBeTruthy();
    expect(document.body.textContent).not.toMatch(/\bcontext\b|MoE|40k/);
  });

  it("[0.0.7] marks vision only for an image file the model can read, and says when it couldn't be read", async () => {
    const seeing = { ...model(3, "seeing.gguf"), projectorPath: "/models/mmproj-seeing-F16.gguf" };
    const broken = { ...model(4, "broken.gguf"), projectorPath: null, imageFileUnreadable: true };
    ipcMock.listInstalledModels.mockResolvedValue([seeing, broken]);
    await show();
    expect(screen.getAllByText("vision")).toHaveLength(1);
    expect(screen.getByText("The image file couldn't be read, so this model can't see images.")).toBeTruthy();
    // No repository: nothing to ask Hugging Face.
    expect(ipcMock.imageFileOffer).not.toHaveBeenCalled();
  });

  it("[0.0.7] downloads the image file from the row and reads the list again when it is done", async () => {
    // [P2 review M2] What its repository offers was saved when it was downloaded: nothing is asked.
    const fromHub: InstalledModel = {
      ...model(5, "hub.gguf"),
      repo: "someone/Hub-GGUF",
      imageFileOffer: { kind: "available", file: "mmproj-F16.gguf", sizeBytes: 800_000_000 },
    };
    ipcMock.listInstalledModels.mockResolvedValue([fromHub]);
    const listener: { progress: ((g: DownloadGroup) => void) | null } = { progress: null };
    ipcMock.onDownloadProgress.mockImplementation(async (h) => {
      listener.progress = h;
      return () => undefined;
    });
    await show();
    await click(screen.getByRole("button", { name: "Download the image file (800 MB)" }));
    expect(ipcMock.downloadImageFile).toHaveBeenCalledWith("/models/hub.gguf");
    expect(ipcMock.imageFileOffer).not.toHaveBeenCalled();
    const reads = ipcMock.listInstalledModels.mock.calls.length;
    await act(async () => {
      listener.progress?.({
        id: "group",
        repo: "someone/Hub-GGUF",
        label: "Image file",
        fileCount: 1,
        status: "done",
        bytesDone: 800_000_000,
        bytesTotal: 800_000_000,
        error: null,
        bytesPerSecond: null,
        unverified: false,
      });
    });
    expect(ipcMock.listInstalledModels.mock.calls.length).toBe(reads + 1);
    // Not the model loaded now (P2 review m7).
    expect(screen.getByText("Image file downloaded. It will be used the next time the model loads.")).toBeTruthy();
  });

  // 0.3.0 F7: the banner's gated sentence names Settings → Hugging Face; the page is one click away.
  it("gives a gated model's error Open Settings, which opens Settings on its Hugging Face page", async () => {
    ipcMock.listInstalledModels.mockRejectedValueOnce({
      code: "hf_needs_token",
      message: "This model is gated.",
      nextStep: "Add a Hugging Face token in Settings → Hugging Face.",
      details: "",
    });
    await show();
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-settings", onOpen);
    try {
      fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
      expect(opened).toEqual(["huggingface"]);
    } finally {
      window.removeEventListener("app:open-settings", onOpen);
    }
  });

  it("opens the model's settings from its gear", async () => {
    await show();
    await click(screen.getByRole("button", { name: "Settings for this model: small.gguf" }));
    expect(screen.getByText("Settings for this model")).toBeTruthy();
    expect(screen.getByLabelText("How much it can remember")).toBeTruthy();
  });

  it("adds and removes a model for comparison, up to four", async () => {
    await show();
    await click(screen.getByRole("button", { name: "Add to comparison: small.gguf" }));
    expect(useCompare.getState().entries).toEqual([{ installedPath: "/models/small.gguf" }]);
    await click(screen.getByRole("button", { name: "Remove from comparison: small.gguf" }));
    expect(useCompare.getState().entries).toEqual([]);
    await act(async () => {
      useCompare.setState({ entries: [{ catalogId: "a" }, { catalogId: "b" }, { catalogId: "c" }, { catalogId: "d" }] });
    });
    const add = screen.getByRole("button", { name: "Add to comparison: big.gguf" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    expect(add.getAttribute("data-tip")).toBe("You can compare up to 4 models. Remove one first.");
    // Also as visible text, once for the list, not only as a tooltip.
    expect(screen.getAllByText("You can compare up to 4 models. Remove one first.")).toHaveLength(1);
  });

  it("shows file names, folders and repos with hidden and right-to-left characters as codes", async () => {
    const odd = { ...model(3, "X-\u202Efuug.Q4_K_M.gguf"), repo: "someone/\u202Eevil-GGUF" };
    ipcMock.listInstalledModels.mockResolvedValue([odd]);
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    await show();
    // No catalog name for it, so the title is the file name; the file name is under Details too.
    // Both are isolated left-to-right text, with the hidden characters as codes.
    const names = screen.getAllByText("X-\\u{202E}fuug.Q4_K_M.gguf");
    expect(names).toHaveLength(2);
    for (const name of names) {
      expect(name.tagName).toBe("BDI");
      expect(name.getAttribute("dir")).toBe("ltr");
    }
    // [0.5.0 B18.1] The title has no tooltip with the path any more: the file name is under Details.
    const title = document.querySelector("[data-model-name]") as HTMLElement;
    expect(title.getAttribute("title")).toBeNull();
    expect(screen.queryByTitle("/models/X-\\u{202E}fuug.Q4_K_M.gguf")).toBeNull();
    const details = document.querySelector("[data-model-details]") as HTMLElement;
    expect(within(details).getByText("someone/\\u{202E}evil-GGUF")).toBeTruthy();
    expect(within(details).getAllByText("X-\\u{202E}fuug.Q4_K_M.gguf")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Settings for this model: X-\\u{202E}fuug.Q4_K_M.gguf" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add to comparison: X-\\u{202E}fuug.Q4_K_M.gguf" })).toBeTruthy();
    await click(screen.getByRole("button", { name: "Delete X-\\u{202E}fuug.Q4_K_M.gguf" }));
    expect(confirm).toHaveBeenCalledWith("Delete X-\\u{202E}fuug.Q4_K_M.gguf? This removes 1.0 GB from disk.");
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
    confirm.mockRestore();
  });

  it("shows the models folder with hidden and right-to-left characters as codes", async () => {
    ipcMock.diskUsage.mockResolvedValueOnce({ modelsDir: "/home/u/X-\u202Esledom", totalBytes: 2_000_000_000 });
    await show();
    const folder = screen.getByText("/home/u/X-\\u{202E}sledom");
    expect(folder.tagName).toBe("BDI");
    expect(folder.getAttribute("dir")).toBe("ltr");
    expect(folder.parentElement?.textContent).toBe("2.0 GB in /home/u/X-\\u{202E}sledom");
    expect(folder.parentElement?.getAttribute("title")).toBe("/home/u/X-\\u{202E}sledom");
    expect(new XMLSerializer().serializeToString(document.body)).not.toContain("\u202E");
  });

  it("Installed has one line for picture and video models that opens Studio", async () => {
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-studio", onOpen);
    try {
      const onClose = await show();
      const line = screen.getByText(/^Picture and video models:/);
      expect(line.textContent).toBe(
        `Picture and video models: ${LOCAL.installed.length} (${formatBytes(LOCAL.installedBytes)}) · Manage in Studio`,
      );
      // The list never offers Use for them: its rows are the chat models.
      expect(useButtons()).toHaveLength(2);
      await click(screen.getByRole("button", { name: "Manage in Studio" }));
      expect(opened).toEqual(["local"]);
      expect(onClose).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:open-studio", onOpen);
    }
  });

  it("with no picture or video model installed, the Studio line says none yet and still opens Studio", async () => {
    studioApi.studioLocalModels.mockResolvedValue({ ...LOCAL, installed: [], installedBytes: 0 });
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-studio", onOpen);
    try {
      const onClose = await show();
      const line = screen.getByText(/^Picture and video models:/);
      expect(line.textContent).toBe("Picture and video models: none yet · Manage in Studio");
      await click(screen.getByRole("button", { name: "Manage in Studio" }));
      expect(opened).toEqual(["local"]);
      expect(onClose).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("app:open-studio", onOpen);
    }
  });

  it("has no Studio line when Studio's models could not be read (Studio says why)", async () => {
    studioApi.studioLocalModels.mockRejectedValue({ code: "io", message: "x", nextStep: "", details: "" });
    await show();
    expect(screen.queryByText(/^Picture and video models:/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Manage in Studio" })).toBeNull();
  });
});

// ---- The row's name, what the model can do, and Details (0.5.0 B18.1) -----------------------
//
// A catalog model's row is titled by its catalog name, as the header, the sidebar and the chat's
// model list name it. Beside its size sit only what it can do; the file's own facts (its file
// name, repository, quantization and exact token count) are under a Details fold.

const QWEN_FILE = "Qwen3-8B-Q4_K_M.gguf";
const QWEN: InstalledModel = {
  ...model(20, QWEN_FILE),
  repo: "Qwen/Qwen3-8B-GGUF",
  sizeBytes: 5_027_783_488,
  projectorPath: "/models/mmproj-Qwen3-8B-F16.gguf",
  summary: {
    architecture: "qwen3",
    quantization: "Q4_K_M",
    sizeLabel: "8B",
    contextLength: 8192,
    templateTools: true,
    templateThinking: false,
    isMoe: false,
  },
};

/** The chat's model list as the app builds it: the file's name as the label, and for a catalog
 *  model its catalog name. */
function listed(m: InstalledModel, friendlyName?: string): ModelOption {
  return { ref: `local:${m.path}`, label: m.fileName, source: "local", contextLength: null, friendlyName };
}

function detailsOf(row: HTMLElement): HTMLDetailsElement {
  const details = row.querySelector<HTMLDetailsElement>("[data-model-details]");
  if (!details) throw new Error("the row has no Details");
  return details;
}

describe("Models → Installed: names, what each model can do, and Details", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listInstalledModels.mockResolvedValue([QWEN]);
    ipcMock.modelLoadInfo.mockImplementation(async (path) => info(path));
    useApp.setState({ runtime: null, activeChatId: 3, detail: null, error: null, modelOptions: [listed(QWEN, "Qwen3 8B")] });
    useCompare.setState({ entries: [] });
    studioApi.studioLocalModels.mockResolvedValue(LOCAL);
  });
  afterEach(() => {
    cleanup();
    useApp.setState({ modelOptions: [] });
  });

  it("titles a catalog model by its friendly name", async () => {
    await show();
    const row = rowTitled("Qwen3 8B");
    const title = row.querySelector("[data-model-name]") as HTMLElement;
    expect(title.textContent).toBe("Qwen3 8B");
    // Still isolated as left-to-right text, as the file name was.
    expect(title.querySelector("bdi")?.getAttribute("dir")).toBe("ltr");
    // The file name is no longer the title, and not a tooltip on it either: it is under Details.
    expect(title.textContent).not.toContain(QWEN_FILE);
    expect(title.getAttribute("title")).toBeNull();
    expect(title.querySelector("[title]")).toBeNull();
    expect(screen.queryByTitle(QWEN.path)).toBeNull();
    expect(within(detailsOf(row)).getByText(QWEN_FILE)).toBeTruthy();
  });

  it("titles a model by the chat list's label when that is all the list says about it", async () => {
    useApp.setState({ modelOptions: [{ ...listed(QWEN), label: "Qwen3 8B" }] });
    await show();
    expect(rowTitled("Qwen3 8B").querySelector("[data-model-name]")?.textContent).toBe("Qwen3 8B");
  });

  it("keeps the file name as the title for a model the catalog has no name for, and for two files with one catalog name", async () => {
    // Not in the catalog: nothing listed for it.
    useApp.setState({ modelOptions: [] });
    await show();
    expect(rowTitled(QWEN_FILE).querySelector("[data-model-name]")?.textContent).toBe(QWEN_FILE);
    cleanup();
    // Two files that are both "Qwen3 8B": each is told apart by its file name.
    const other: InstalledModel = { ...QWEN, id: 21, path: "/models/Qwen3-8B-Q8_0.gguf", fileName: "Qwen3-8B-Q8_0.gguf" };
    ipcMock.listInstalledModels.mockResolvedValue([QWEN, other]);
    useApp.setState({ modelOptions: [listed(QWEN, "Qwen3 8B"), listed(other, "Qwen3 8B")] });
    await show();
    expect(Array.from(document.querySelectorAll("[data-model-name]")).map((n) => n.textContent)).toEqual([
      QWEN_FILE,
      "Qwen3-8B-Q8_0.gguf",
    ]);
  });

  it("keeps the file name, quantization and token count under Details", async () => {
    await show();
    const row = rowTitled("Qwen3 8B");
    const details = detailsOf(row);
    // A fold that starts shut, called Details.
    expect(details.tagName).toBe("DETAILS");
    expect(details.open).toBe(false);
    expect(details.querySelector("summary")?.textContent).toBe("Details");
    // The quantization is not among the badges, nor anywhere else outside Details.
    expect(badgesOf(row).join(" ")).not.toContain("Q4_K_M");
    const outside = row.cloneNode(true) as HTMLElement;
    outside.querySelector("[data-model-details]")?.remove();
    expect(outside.textContent).not.toContain("Q4_K_M");
    expect(outside.textContent).not.toContain(".gguf");
    // Inside: the file name, the quantization, the exact count and the repository.
    const inside = within(details);
    expect(inside.getByText(QWEN_FILE)).toBeTruthy();
    expect(inside.getByText("Q4_K_M")).toBeTruthy();
    expect(inside.getByText("8,192 tokens, about 6,000 words")).toBeTruthy();
    expect(inside.getByText("Qwen/Qwen3-8B-GGUF")).toBeTruthy();
    // It opens from its summary, with the keyboard or the pointer.
    await click(details.querySelector("summary") as HTMLElement);
    expect(details.open).toBe(true);
  });

  it("says what the model can do beside its size", async () => {
    await show();
    // Size first, then tools, vision (it has an image file), and how much it remembers in words.
    expect(badgesOf(rowTitled("Qwen3 8B"))).toEqual([formatBytes(QWEN.sizeBytes), "tools", "vision", "remembers about 6,000 words"]);
    // Thinking sits between tools and vision.
    cleanup();
    const thinker: InstalledModel = {
      ...QWEN,
      id: 22,
      path: "/models/think.gguf",
      fileName: "think.gguf",
      summary: { ...QWEN.summary!, templateThinking: true, contextLength: 40_960 },
    };
    ipcMock.listInstalledModels.mockResolvedValue([thinker]);
    useApp.setState({ modelOptions: [] });
    await show();
    expect(badgesOf(rowTitled("think.gguf"))).toEqual([
      formatBytes(thinker.sizeBytes),
      "tools",
      "thinking",
      "vision",
      "remembers about 30,000 words",
    ]);
  });

  it("keeps the repository, the part-at-a-time line and imported under Details, not beside the size", async () => {
    const moe: InstalledModel = {
      ...model(23, "Qwen3-30B-A3B-Q6_K.gguf"),
      repo: "someone/Moe-GGUF",
      source: "import",
      summary: {
        architecture: "qwen3moe",
        quantization: "Q6_K",
        sizeLabel: null,
        contextLength: 40_960,
        templateTools: true,
        templateThinking: false,
        isMoe: true,
      },
    };
    ipcMock.listInstalledModels.mockResolvedValue([moe]);
    useApp.setState({ modelOptions: [listed(moe, "Qwen3 30B-A3B")] });
    await show();
    const row = rowTitled("Qwen3 30B-A3B");
    expect(badgesOf(row)).toEqual([formatBytes(moe.sizeBytes), "tools", "remembers about 30,000 words"]);
    const inside = within(detailsOf(row));
    for (const fact of [
      "Qwen3-30B-A3B-Q6_K.gguf",
      "someone/Moe-GGUF",
      "Q6_K",
      "40,960 tokens, about 30,000 words",
      "uses part of itself at a time",
      "imported",
    ]) {
      expect(inside.getByText(fact), fact).toBeTruthy();
    }
    // None of those is said a second time outside the fold.
    const outside = row.cloneNode(true) as HTMLElement;
    outside.querySelector("[data-model-details]")?.remove();
    expect(outside.textContent).not.toMatch(/someone\/Moe|Q6_K|40,960|part of itself|imported/);
  });

  it("has only the file name under Details for a model whose file said nothing about itself", async () => {
    ipcMock.listInstalledModels.mockResolvedValue([SMALL]);
    useApp.setState({ modelOptions: [] });
    await show();
    const row = rowTitled("small.gguf");
    expect(badgesOf(row)).toEqual([formatBytes(SMALL.sizeBytes)]);
    const details = detailsOf(row);
    expect(within(details).getByText("small.gguf")).toBeTruthy();
    expect(details.textContent).not.toMatch(/tokens|undefined|null/);
  });
});

// ---- A model this version can't open yet ---------------------------------------------
//
// The owner's Installed row said "The bundled llama.cpp cannot load inkling2_loop." in red,
// then, in the same row, "Fits with limits", an enabled "Download the image file (639 MB)" and
// "Use" dimmed with no word of why.

const FUTURE: InstalledModel = {
  id: 7,
  path: "/models/someone/inkling-next-GGUF/next-Q6_K.gguf",
  repo: "someone/inkling-next-GGUF",
  fileName: "next-Q6_K.gguf",
  sizeBytes: 23_490_083_680,
  source: "download",
  projectorPath: null,
  summary: {
    architecture: "futurearch",
    quantization: "Q6_K",
    sizeLabel: "26B",
    contextLength: 1_048_576,
    templateTools: true,
    templateThinking: false,
    isMoe: true,
  },
  architectureSupported: false,
  imageFileOffer: { kind: "available", file: "mmproj-F16.gguf", sizeBytes: 639_348_160 },
};

const UPDATES: UpdateStatus = {
  configured: true,
  autoCheck: true,
  currentVersion: "0.2.1",
  checking: false,
  checked: true,
  downloading: null,
  available: null,
  ready: null,
  error: null,
};

async function rowOf(m: InstalledModel) {
  await show();
  return rowTitled(m.fileName);
}

describe("Models → Installed: a model this version can't open yet", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listInstalledModels.mockResolvedValue([SMALL, FUTURE]);
    // What the memory check says is a guess for a kind it does not know: yellow here.
    ipcMock.modelLoadInfo.mockImplementation(async (path) =>
      path === FUTURE.path ? info(path, { fit: "yellow" }) : info(path),
    );
    ipcMock.updateStatus.mockResolvedValue(UPDATES);
    useApp.setState({ runtime: null, activeChatId: 3, detail: null, error: null });
    useCompare.setState({ entries: [] });
    studioApi.studioLocalModels.mockResolvedValue(LOCAL);
  });
  afterEach(cleanup);

  it("says in plain words that it can't open yet, and that a newer version may", async () => {
    const row = await rowOf(FUTURE);
    expect(row.textContent).toContain(
      "Can't open yet: this version of harnessUI does not know the “futurearch” kind of model. A newer version may open it.",
    );
    expect(row.textContent).not.toMatch(/llama|architecture|bundled/i);
  });

  it("gives no memory verdict for it, and keeps the verdict of the model that can open", async () => {
    const row = await rowOf(FUTURE);
    expect(row.textContent).not.toMatch(/Fits|Too large/);
    expect(screen.getAllByText("Fits")).toHaveLength(1);
  });

  it("offers no image file for it, not even one its repository has", async () => {
    const row = await rowOf(FUTURE);
    expect(row.textContent).not.toMatch(/image file/i);
    expect(ipcMock.imageFileOffer).not.toHaveBeenCalled();
    expect(ipcMock.downloadImageFile).not.toHaveBeenCalled();
  });

  it("turns Use off with the reason beside it, readable by a screen reader", async () => {
    const row = await rowOf(FUTURE);
    const use = Array.from(row.querySelectorAll("button")).find((b) => b.textContent === "Use") as HTMLButtonElement;
    expect(use.disabled).toBe(true);
    expect(use.getAttribute("data-tip")).toBe("This version can't open this model yet");
    const why = row.querySelector(`[id="${use.getAttribute("aria-describedby")}"]`);
    expect(why?.textContent).toContain("Can't open yet: this version of harnessUI");
    // The model that can open keeps a plain Use.
    const other = rowTitled("small.gguf");
    const useOther = Array.from(other.querySelectorAll("button")).find((b) => b.textContent === "Use") as HTMLButtonElement;
    expect(useOther.disabled).toBe(false);
    expect(useOther.getAttribute("aria-describedby")).toBeNull();
  });

  it("keeps Add to comparison, Settings and Delete, so a model can be compared or removed", async () => {
    const row = await rowOf(FUTURE);
    for (const name of [`Add to comparison: ${FUTURE.fileName}`, `Settings for this model: ${FUTURE.fileName}`, `Delete ${FUTURE.fileName}`]) {
      const b = row.querySelector(`button[aria-label="${name}"]`) as HTMLButtonElement | null;
      expect(b, name).not.toBeNull();
      expect(b!.disabled).toBe(false);
    }
  });

  it("checks for updates from the row, and says what it found", async () => {
    const row = await rowOf(FUTURE);
    const link = Array.from(row.querySelectorAll("button")).find((b) => b.textContent === "Check for updates")!;
    await click(link);
    expect(ipcMock.checkForUpdate).toHaveBeenCalledTimes(1);
    expect(row.textContent).toContain("You have the latest version (0.2.1). It can't open this model yet, so check again later.");
  });

  it("says plainly when the file names no kind, with no update to wait for", async () => {
    const kindless = { ...FUTURE, summary: { ...FUTURE.summary!, architecture: "unknown" } };
    ipcMock.listInstalledModels.mockResolvedValue([kindless]);
    const row = await rowOf(kindless);
    expect(row.textContent).toContain("This file does not say what kind of model it is, so this version can't open it.");
    expect(row.textContent).not.toContain("A newer version may open it");
    expect(Array.from(row.querySelectorAll("button")).some((b) => b.textContent === "Check for updates")).toBe(false);
  });

  it("shows the kind's own text with its invisible characters made visible", async () => {
    const odd = { ...FUTURE, summary: { ...FUTURE.summary!, architecture: "fu\u202Eture" } };
    ipcMock.listInstalledModels.mockResolvedValue([odd]);
    const row = await rowOf(odd);
    expect(row.textContent).toContain("the “fu[U+202E]ture” kind of model");
  });

  // D6: an installed speech or picture file, or one in an early layout (installed before the
  // app refused them), read as fine on its row and failed when it was loaded. The row now says
  // what the model's own page says, and promises no update: none would change it.
  for (const [why, kind, words] of [
    ["speech", "whisper", "This is a speech or sound model. It can't chat, and nothing in this app uses it."],
    ["voice", "kokoro", "This is a voice model. Get it in Voice."],
    ["picture", "flux", "This is a picture or video model. It can't chat. Add it in Studio → Get models."],
    [
      "layout",
      "inkling2",
      "This file is in an early layout. Its maker uploaded it before the format was final, so this version can't read it, and an update won't change that. Look for a newer upload of the same model.",
    ],
  ] as const) {
    it(`says what its page says for a file that is not for an update to fix (${why})`, async () => {
      const file: InstalledModel = {
        ...FUTURE,
        fileName: `${kind}.gguf`,
        path: `/models/${kind}.gguf`,
        summary: { ...FUTURE.summary!, architecture: kind },
        cantOpenWhy: why,
      };
      ipcMock.listInstalledModels.mockResolvedValue([SMALL, file]);
      const row = await rowOf(file);
      expect(row.textContent).toContain(words);
      // No update is promised, and none is offered.
      expect(row.textContent).not.toMatch(/Can't open yet|A newer version may open it/);
      expect(Array.from(row.querySelectorAll("button")).some((b) => b.textContent === "Check for updates")).toBe(false);
      // No verdict, no image file offer, and Use is off with that line as its reason.
      expect(row.textContent).not.toMatch(/Fits|Too large|image file/i);
      const use = Array.from(row.querySelectorAll("button")).find((b) => b.textContent === "Use") as HTMLButtonElement;
      expect(use.disabled).toBe(true);
      expect(use.getAttribute("data-tip")).toBe(words.slice(0, words.indexOf(".")));
      expect(row.querySelector(`[id="${use.getAttribute("aria-describedby")}"]`)?.textContent).toBe(words);
    });
  }

  // 0.3.0 Voice: a voice model's row sends the person to Voice, beside its line.
  it("offers Open Voice on a voice model's row, which opens Voice's Get models", async () => {
    const file: InstalledModel = {
      ...FUTURE,
      fileName: "kokoro.gguf",
      path: "/models/kokoro.gguf",
      summary: { ...FUTURE.summary!, architecture: "kokoro" },
      cantOpenWhy: "voice",
    };
    ipcMock.listInstalledModels.mockResolvedValue([SMALL, file]);
    const row = await rowOf(file);
    const asked = vi.fn();
    window.addEventListener("app:open-voice", asked);
    const button = Array.from(row.querySelectorAll("button")).find((b) => b.textContent === "Open Voice");
    expect(button).toBeTruthy();
    await act(async () => {
      button!.click();
    });
    window.removeEventListener("app:open-voice", asked);
    expect(asked).toHaveBeenCalledTimes(1);
    expect((asked.mock.calls[0]![0] as CustomEvent).detail).toBe("models");
    // A speech model Voice can't run offers nothing of the kind.
    cleanup();
    const other = { ...file, fileName: "whisper.gguf", path: "/models/whisper.gguf", cantOpenWhy: "speech" as const };
    ipcMock.listInstalledModels.mockResolvedValue([SMALL, other]);
    const plain = await rowOf(other);
    expect(Array.from(plain.querySelectorAll("button")).some((b) => b.textContent === "Open Voice")).toBe(false);
  });

  it("leaves a row whose kind nobody knows (null) as it was", async () => {
    const unknown = { ...FUTURE, architectureSupported: null, fileName: "maybe.gguf" };
    ipcMock.listInstalledModels.mockResolvedValue([unknown]);
    const row = await rowOf(unknown);
    expect(row.textContent).not.toContain("Can't open yet");
    const use = Array.from(row.querySelectorAll("button")).find((b) => b.textContent === "Use") as HTMLButtonElement;
    expect(use.disabled).toBe(false);
  });

  it("D1.5 & D5.2b: shows speed-up file availability and measured speed per engine", async () => {
    const withSpeedupAndSpeed: InstalledModel = {
      ...SMALL,
      speedupOffer: { repoPath: "mtp-small.gguf", fileName: "mtp-small.gguf", size: 500_000_000 },
      speedupPath: null,
      speedupUnreadable: false,
      measuredSpeed: {
        entries: [
          { backend: "rocm", replyTps: 56, promptTps: 520, stale: false },
          { backend: "vulkan", replyTps: 48, promptTps: 410, stale: false },
        ],
        stale: true,
      },
    };
    ipcMock.listInstalledModels.mockResolvedValue([withSpeedupAndSpeed]);
    const row = await rowOf(withSpeedupAndSpeed);
    expect(row.textContent).toContain("This model has a speed-up file for Faster replies");
    expect(row.textContent).toContain("with ROCm");
    expect(row.textContent).toContain("with Vulkan");
    expect(row.textContent).toContain("Measured before a settings change");
  });

  it("0.6.6: offers a Browse models to download CTA in the empty state", async () => {
    ipcMock.listInstalledModels.mockResolvedValue([]);
    const onBrowse = vi.fn();
    await act(async () => {
      render(
        <>
          <Installed onClose={() => undefined} onBrowse={onBrowse} />
          <QuestionHost />
        </>,
      );
    });
    const cta = screen.getByRole("button", { name: "Browse models to download" });
    await click(cta);
    expect(onBrowse).toHaveBeenCalledTimes(1);
  });

  it("shows a Loaded pill and one-click Unload button on the active loaded model", async () => {
    const active = model(42, "loaded-model.gguf");
    ipcMock.listInstalledModels.mockResolvedValue([active]);
    ipcMock.unloadModel.mockClear();
    useApp.setState({
      runtime: {
        state: "ready",
        modelPath: active.path,
        modelName: "Loaded Model",
        backend: "vulkan",
        progress: 1,
        error: null,
        adjustments: [],
      } as unknown as RuntimeStatus,
    });
    const row = await rowOf(active);
    expect(row.querySelector("[data-model-loaded]")?.textContent).toContain("Loaded");
    const unload = within(row).getByRole("button", { name: `Unload ${active.fileName}` });
    await click(unload);
    expect(ipcMock.unloadModel).toHaveBeenCalledTimes(1);
    useApp.setState({ runtime: null });
  });
});
