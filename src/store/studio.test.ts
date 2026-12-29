// Studio's store (0.1.0 Task B1): which view is shown, the runs still working as the backend
// reports them, and the notice for a video that finished while the chat was shown.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LOCAL, LOCAL_RUN, MODELS, RUN } from "../components/studio/fixtures/models";
import { settingsParts } from "../components/studio/settingsLine";
import type { InstalledLocal, LocalModels, Lora, Run, StudioEndpoint, StudioPrefs, Upscaler } from "../components/studio/types";
import type { DownloadGroup } from "../lib/types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
}));
vi.mock("../lib/ipc", () => ipc);
vi.mock("../components/studio/api");

const api = await import("../components/studio/api");
const { canPick, followStudio, followStudioDownloads, runningCount, useStudio } = await import("./studio");
const { useDownloads } = await import("./downloads");

const INITIAL = useStudio.getState();

function run(patch: Partial<Run>): Run {
  return { ...RUN, ...patch };
}

async function flush() {
  for (let i = 0; i < 5; i++) await Promise.resolve();
}

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(INITIAL, true);
});

describe("the view", () => {
  it("opens Studio on the tab asked for, else on the last one, and goes back to the chat", () => {
    useStudio.getState().showStudio("video");
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video" });
    useStudio.getState().showChat();
    useStudio.getState().showStudio();
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video" });
    useStudio.getState().showChat();
    expect(useStudio.getState().view).toBe("chat");
  });

  it("a tab asked for closes Get models; opened without one, Studio keeps it", () => {
    useStudio.getState().showStudio();
    useStudio.getState().showLocalModels(true);
    useStudio.getState().showChat();
    // Ctrl/⌘ G, the sidebar: Studio as it was left.
    useStudio.getState().showStudio();
    expect(useStudio.getState()).toMatchObject({ view: "studio", localView: true });
    useStudio.getState().showChat();
    // Open in Studio, a finished video's Open: the tab's cards, not Get models.
    useStudio.getState().showStudio("video");
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video", localView: false });
  });

  it("showing the chat closes the viewer", () => {
    useStudio.getState().showStudio();
    useStudio.getState().openViewer("o1");
    useStudio.getState().showChat();
    expect(useStudio.getState()).toMatchObject({ view: "chat", viewer: null });
  });

  // 0.3.0 Voice: the third section, shown in place of the chat or Studio.
  it("shows Voice, closing Studio's viewer, and goes back to Studio as it was left or to the chat", () => {
    useStudio.getState().showStudio("video");
    useStudio.getState().openViewer("o1");
    useStudio.getState().showVoice();
    expect(useStudio.getState()).toMatchObject({ view: "voice", viewer: null, tab: "video" });
    useStudio.getState().showStudio();
    expect(useStudio.getState()).toMatchObject({ view: "studio", tab: "video" });
    useStudio.getState().showVoice();
    useStudio.getState().showChat();
    expect(useStudio.getState().view).toBe("chat");
  });
});

describe("progress", () => {
  it("keeps each run's newest state by its id", () => {
    useStudio.getState().applyProgress(run({ id: "a", status: "sending", seq: 1 }));
    useStudio.getState().applyProgress(run({ id: "b", status: "queued", seq: 2 }));
    useStudio.getState().applyProgress(run({ id: "a", status: "done", seq: 3 }));
    const live = useStudio.getState().live;
    expect(Object.keys(live).sort()).toEqual(["a", "b"]);
    expect(live.a?.status).toBe("done");
  });

  it("an older copy of a run that comes later is dropped, wherever it comes from", () => {
    useStudio.getState().applyProgress(run({ id: "a", status: "running", seq: 7 }));
    // A command's answer read before the event was sent, arriving after it.
    useStudio.getState().applyProgress(run({ id: "a", status: "queued", seq: 5 }));
    expect(useStudio.getState().live.a?.status).toBe("running");
    expect(useStudio.getState().recentRuns.find((r) => r.id === "a")?.status).toBe("running");
    // The same copy twice changes nothing either.
    useStudio.getState().applyProgress(run({ id: "a", status: "queued", seq: 7 }));
    expect(useStudio.getState().live.a?.status).toBe("running");
    useStudio.getState().applyProgress(run({ id: "a", status: "done", seq: 8 }));
    expect(useStudio.getState().live.a?.status).toBe("done");
  });

  it("a video that finishes while the chat is shown raises the ready notice", () => {
    useStudio.getState().applyProgress(run({ id: "v", kind: "video", status: "done" }));
    expect(useStudio.getState().readyNotice).toBe("v");
  });

  it("a finished picture, or a video finished in Studio, raises no notice", () => {
    useStudio.getState().applyProgress(run({ id: "p", kind: "image", status: "done" }));
    useStudio.getState().applyProgress(run({ id: "v", kind: "video", status: "failed" }));
    expect(useStudio.getState().readyNotice).toBeNull();
    useStudio.getState().showStudio();
    useStudio.getState().applyProgress(run({ id: "w", kind: "video", status: "done" }));
    expect(useStudio.getState().readyNotice).toBeNull();
  });

  it("a video that finishes while Voice is shown raises the notice too, for the chat to show", () => {
    useStudio.getState().showVoice();
    useStudio.getState().applyProgress(run({ id: "v", kind: "video", status: "done" }));
    expect(useStudio.getState().readyNotice).toBe("v");
  });

  it("raises the notice once, not again for the same finished video", () => {
    useStudio.getState().applyProgress(run({ id: "v", kind: "video", status: "done" }));
    useStudio.setState({ readyNotice: null });
    useStudio.getState().applyProgress(run({ id: "v", kind: "video", status: "done" }));
    expect(useStudio.getState().readyNotice).toBeNull();
  });

  it("runningCount ignores stopped and stale runs and counts a local run", () => {
    const live = {
      a: run({ status: "sending" }),
      b: run({ status: "waiting", watching: true }),
      c: run({ status: "waiting", watching: false, stale: true }),
      d: run({ status: "cancelled" }),
      e: run({ status: "done" }),
      f: { ...LOCAL_RUN, id: "f", status: "running" as const },
    };
    expect(runningCount({ ...useStudio.getState(), live })).toBe(3);
  });
});

describe("following the backend", () => {
  type Handler = (run: Run) => void;
  let heard: Handler[] = [];
  const unlisten = vi.fn();
  afterEach(() => {
    heard = [];
  });

  function listen() {
    vi.mocked(api.onStudioProgress).mockImplementation(async (handler: Handler) => {
      heard.push(handler);
      return unlisten;
    });
  }

  it("applies each studio-progress and reads the runs still working once", async () => {
    listen();
    vi.mocked(api.studioLive).mockResolvedValue([run({ id: "a", status: "waiting", watching: true, seq: 1 })]);
    const stop = followStudio();
    await flush();
    expect(api.studioLive).toHaveBeenCalledTimes(1);
    expect(useStudio.getState().live.a?.status).toBe("waiting");
    heard[0]!(run({ id: "a", status: "downloading", seq: 2 }));
    expect(useStudio.getState().live.a?.status).toBe("downloading");
    stop();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it("a failed read of the runs still working leaves a warning", async () => {
    listen();
    const failure = new Error("database is locked");
    vi.mocked(api.studioLive).mockRejectedValue(failure);
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    try {
      const stop = followStudio();
      await flush();
      expect(warn).toHaveBeenCalledTimes(1);
      expect(warn).toHaveBeenCalledWith(expect.stringContaining("Studio"), failure);
      stop();
    } finally {
      warn.mockRestore();
    }
  });

  it("keeps what an event said over an older answer of the read at start", async () => {
    listen();
    let answer: (runs: Run[]) => void = () => undefined;
    vi.mocked(api.studioLive).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const stop = followStudio();
    await flush();
    heard[0]!(run({ id: "a", status: "downloading", seq: 4 }));
    answer([run({ id: "a", status: "sending", seq: 3 }), run({ id: "b", status: "queued", seq: 3 })]);
    await flush();
    expect(useStudio.getState().live.a?.status).toBe("downloading");
    expect(useStudio.getState().live.b?.status).toBe("queued");
    stop();
  });
});

describe("Studio's downloads (Task U7)", () => {
  /** A download group as the download manager reports it. */
  function download(patch: Partial<DownloadGroup>): DownloadGroup {
    return {
      id: "g1",
      repo: "leejet/Z-Image-Turbo-GGUF",
      label: "Z-Image Turbo",
      fileCount: 3,
      bytesDone: 0,
      bytesTotal: 6e9,
      status: "downloading",
      error: null,
      bytesPerSecond: null,
      unverified: false,
      ...patch,
    };
  }

  /** `LOCAL` with a picture model `id` installed (and `patch` on its row). */
  function installed(id: string, patch: Partial<InstalledLocal> = {}): LocalModels {
    const row = LOCAL.installed[0]!;
    return { ...LOCAL, installed: [{ ...row, id, name: id, model: { ...row.model, id, displayName: id }, ...patch }, ...LOCAL.installed] };
  }

  let heard: (g: DownloadGroup) => void = () => undefined;
  beforeEach(() => {
    useDownloads.setState({ groups: [] });
    ipc.listDownloads.mockResolvedValue([]);
    ipc.onDownloadProgress.mockImplementation(async (handler) => {
      heard = handler;
      return () => undefined;
    });
  });

  it("a model's download that is done reads the local models again and is listed as finished; a LoRA's reads the LoRAs", async () => {
    useStudio.setState({ local: LOCAL, loaded: true });
    const stop = followStudioDownloads();
    await flush();
    expect(ipc.listDownloads).toHaveBeenCalledTimes(1);
    vi.mocked(api.studioLocalModels).mockResolvedValue(installed("z-image-turbo-q4"));
    heard(download({ genModelId: "z-image-turbo-q4", generatorKind: "image" }));
    // Running: kept, nothing read again.
    expect(useDownloads.getState().groups).toHaveLength(1);
    expect(api.studioLocalModels).not.toHaveBeenCalled();
    heard(download({ genModelId: "z-image-turbo-q4", generatorKind: "image", status: "done" }));
    await flush();
    expect(api.studioLocalModels).toHaveBeenCalledTimes(1);
    expect(useStudio.getState().local?.installed[0]?.id).toBe("z-image-turbo-q4");
    expect(useStudio.getState().doneDownloads).toEqual(["g1"]);
    // The same event again lists it once.
    heard(download({ genModelId: "z-image-turbo-q4", generatorKind: "image", status: "done" }));
    expect(useStudio.getState().doneDownloads).toEqual(["g1"]);
    // A LoRA's: the LoRAs, Get models' copy too, and not the local models.
    const lora: Lora = { ...LOCAL.loras[0]!, id: "hf:o/r:anime.safetensors", name: "anime" };
    vi.mocked(api.studioLoras).mockResolvedValue([lora]);
    vi.mocked(api.studioLocalModels).mockClear();
    heard(download({ id: "g2", loraId: lora.id, status: "done" }));
    await flush();
    expect(api.studioLoras).toHaveBeenCalledTimes(1);
    expect(api.studioLocalModels).not.toHaveBeenCalled();
    expect(useStudio.getState().loras).toEqual([lora]);
    expect(useStudio.getState().local?.loras).toEqual([lora]);
    expect(useStudio.getState().doneDownloads).toEqual(["g2", "g1"]);
    // A chat model's download is not Studio's.
    heard(download({ id: "g3", status: "done" }));
    expect(useStudio.getState().doneDownloads).toEqual(["g2", "g1"]);
    useStudio.getState().clearDoneDownloads();
    expect(useStudio.getState().doneDownloads).toEqual([]);
    stop();
  });

  it("before Studio has read what is saved, a model that is done is left to that first read", async () => {
    const stop = followStudioDownloads();
    await flush();
    heard(download({ genModelId: "z-image-turbo-q4", status: "done" }));
    await flush();
    expect(api.studioLocalModels).not.toHaveBeenCalled();
    expect(useStudio.getState().doneDownloads).toEqual(["g1"]);
    stop();
  });

  it("Use it picks the model on its kind's tab, whatever its fit, and closes Get models and its panel", () => {
    const wan = LOCAL.installed.find((m) => m.kind === "video")!;
    useStudio.setState({ local: { ...LOCAL, installed: LOCAL.installed.map((m) => (m.id === wan.id ? { ...m, fit: { ...m.fit, word: "notHere" as const } } : m)) }, loaded: true, doneDownloads: ["g1", "g2"] });
    useDownloads.setState({ groups: [download({ id: "g1", genModelId: wan.id, status: "done" }), download({ id: "g2", loraId: "x", status: "done" })] });
    useStudio.getState().showLocalModels(true);
    void useStudio.getState().openDetail({ entryId: "x" });
    expect(canPick(useStudio.getState().local, wan.id)).toBe(true);
    useStudio.getState().pickNewModel(wan.id);
    expect(useStudio.getState()).toMatchObject({ tab: "video", localView: false, detail: null, doneDownloads: ["g2"] });
    expect(useStudio.getState().drafts.video).toMatchObject({ target: "thisComputer", model: wan.model.id });
    // Opened from Remix, it is the composer all the same, not Remix again.
    useStudio.setState({ remixView: true });
    useStudio.getState().pickNewModel(wan.id);
    expect(useStudio.getState()).toMatchObject({ localView: false, remixView: false });
  });

  it("Use it is not offered for a model that is not installed, or that its tab cannot use", () => {
    expect(canPick(LOCAL, "nothing-here")).toBe(false);
    const unreadable = installed("old", { model: { ...LOCAL.installed[0]!.model, id: "old", usable: "This version cannot read it." } });
    expect(canPick(unreadable, "old")).toBe(false);
    // One that needs setting up can be chosen: its files are chosen there.
    const mystery = LOCAL.installed.find((m) => m.needsSetup)!;
    expect(canPick(LOCAL, mystery.id)).toBe(true);
    // Video on a computer that runs models on the processor is offered, with a warning.
    const wan = LOCAL.installed.find((m) => m.kind === "video")!;
    expect(canPick({ ...LOCAL, videoOnProcessor: true }, wan.id)).toBe(true);
    useStudio.setState({ local: LOCAL, tab: "image" });
    const before = useStudio.getState().drafts;
    useStudio.getState().pickNewModel("nothing-here");
    expect(useStudio.getState().drafts).toBe(before);
  });
});

describe("the installed upscalers", () => {
  const esrgan: Upscaler = { id: "hf:o/up:4x.pth", name: "4x", scale: 4, sizeBytes: 67_000_000, missing: false };

  it("are read as Studio opens, and again once an upscaler's download is done", async () => {
    vi.mocked(api.studioUpscalers).mockResolvedValue([esrgan]);
    vi.mocked(api.studioRuns).mockResolvedValue({ runs: [], next: null });
    vi.mocked(api.studioLive).mockResolvedValue([]);
    vi.mocked(api.studioModels).mockResolvedValue({ endpoints: [] });
    vi.mocked(api.studioLocalModels).mockResolvedValue(LOCAL);
    vi.mocked(api.studioGetPrefs).mockResolvedValue({ lastModel: {} } as unknown as StudioPrefs);
    await useStudio.getState().load();
    await flush();
    expect(useStudio.getState().upscalers).toEqual([esrgan]);

    let heard: (g: DownloadGroup) => void = () => undefined;
    ipc.listDownloads.mockResolvedValue([]);
    ipc.onDownloadProgress.mockImplementation(async (handler) => {
      heard = handler;
      return () => undefined;
    });
    const stop = followStudioDownloads();
    await flush();
    const second = { ...esrgan, id: "hf:o/up:2x.pth", name: "2x", scale: 2 };
    vi.mocked(api.studioUpscalers).mockResolvedValue([second, esrgan]);
    // Its group names no model and no LoRA.
    heard({ id: "u1", repo: "o/up", label: "2x", fileCount: 1, bytesDone: 1, bytesTotal: 1, status: "done", error: null, bytesPerSecond: null, unverified: false });
    await flush();
    expect(useStudio.getState().upscalers).toEqual([second, esrgan]);
    stop();
  });
});

describe("Again on a Make bigger run", () => {
  it("makes the same picture bigger once more, and never starts a run of the composer's", async () => {
    const bigger = run({
      id: "up",
      runsOn: "local",
      providerId: null,
      model: "hf:o/up:4x.pth",
      params: { mode: "upscale", scale: 4, sourceOutput: "o1", sourceName: "fox.png", upscaler: "hf:o/up:4x.pth" },
    });
    vi.mocked(api.studioUpscale).mockResolvedValue({ ...bigger, id: "up2", status: "queued", outputs: [] });
    await useStudio.getState().again(bigger);
    expect(api.studioUpscale).toHaveBeenCalledWith("o1", 4, "hf:o/up:4x.pth");
    expect(api.studioStart).not.toHaveBeenCalled();
  });
});

describe("an installed local model deleted", () => {
  it("is off the list at once, and a failed read afterwards only leaves a trace (the files are gone)", async () => {
    const id = LOCAL.installed[0]!.id;
    useStudio.setState({ local: LOCAL });
    vi.mocked(api.studioLocalDelete).mockResolvedValue(undefined);
    vi.mocked(api.studioLocalModels).mockRejectedValue(new Error("database is locked"));
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    try {
      await expect(useStudio.getState().deleteLocal(id)).resolves.toBeUndefined();
      expect(useStudio.getState().local?.installed.map((m) => m.id)).not.toContain(id);
      expect(warn).toHaveBeenCalledWith(expect.stringContaining("Studio"), expect.any(Error));
    } finally {
      warn.mockRestore();
    }
  });

  it("is no longer listed as a finished download, so it can be downloaded again", async () => {
    const id = LOCAL.installed[0]!.id;
    const group = (gid: string, genModelId: string): DownloadGroup => ({
      id: gid, repo: "o/r", label: gid, fileCount: 1, bytesDone: 1, bytesTotal: 1, status: "done",
      error: null, bytesPerSecond: null, unverified: false, genModelId,
    });
    useDownloads.setState({ groups: [group("g1", id), group("g2", "another")] });
    useStudio.setState({ local: LOCAL, doneDownloads: ["g2", "g1"] });
    vi.mocked(api.studioLocalDelete).mockResolvedValue(undefined);
    vi.mocked(api.studioLocalModels).mockResolvedValue({ ...LOCAL, installed: LOCAL.installed.slice(1) });
    await useStudio.getState().deleteLocal(id);
    expect(useStudio.getState().doneDownloads).toEqual(["g2"]);
  });
});

describe("why a press was refused, and the model it was for", () => {
  const endpoint: StudioEndpoint = {
    providerId: 1,
    name: "OpenRouter",
    company: "openrouter",
    host: "openrouter.ai",
    cloud: true,
    hasKey: true,
    fetchedAt: 1794900000000,
    models: MODELS,
  };
  const limit = { code: "studio_daily_limit", message: "Today's limit is reached.", nextStep: "Raise it.", details: "" };
  const refused = () => useStudio.getState().refusal.image;

  beforeEach(() => {
    vi.mocked(api.studioModelPrice).mockImplementation(async (_, id) => MODELS.find((m) => m.id === id)!);
    useStudio.setState({ local: LOCAL, endpoints: [endpoint] });
    useStudio.getState().chooseModel("image", { endpoint: 1 }, "openai/gpt-image-2.6-flare");
    useStudio.setState({ refusal: { image: limit, video: null } });
  });

  it("goes when another model is picked (a local one included)", () => {
    useStudio.getState().chooseModel("image", "thisComputer", LOCAL.installed[0]!.model.id);
    expect(refused()).toBeNull();
  });

  it("goes when a run is reused, or the tab starts again on its first model", () => {
    expect(useStudio.getState().reuse(RUN, true)).toBeNull();
    expect(refused()).toBeNull();
    useStudio.setState({ refusal: { image: limit, video: null } });
    useStudio.getState().selectInitialModel("image");
    expect(refused()).toBeNull();
  });

  it("stays while the same model is picked again", () => {
    useStudio.getState().chooseModel("image", { endpoint: 1 }, "openai/gpt-image-2.6-flare");
    expect(refused()).toEqual(limit);
  });
});

// 0.2.0 (design 9.2): Create no longer waits on a price. Pressed while extra settings wait for
// the model's price, it finishes that request first, then sends; when the request fails, it
// sends without them and says so.
describe("Create while extra settings wait for the model's price", () => {
  const endpoint: StudioEndpoint = {
    providerId: 1,
    name: "OpenRouter",
    company: "openrouter",
    host: "openrouter.ai",
    cloud: true,
    hasKey: true,
    fetchedAt: 1794900000000,
    models: MODELS,
  };
  const flare = MODELS.find((m) => m.id === "openai/gpt-image-2.6-flare")!;
  const nano = MODELS.find((m) => m.id === "google/gemini-nano-banana-2.1")!;
  /** Nano Banana's answer from OpenRouter's endpoints: priced, with an Extra field. */
  const nanoAnswered = {
    ...nano,
    priceFetchedAt: 1794909600000,
    params: [
      ...nano.params,
      { ...flare.params.find((p) => p.kind.type === "extra")!, kind: { type: "extra" as const, allowedKeys: ["moderation"] } },
    ],
  };
  const unreachable = { code: "network", message: "OpenRouter could not be reached.", nextStep: "Try again.", details: "" };

  beforeEach(() => {
    vi.mocked(api.studioUsage).mockResolvedValue({ spentTodayUsd: 0, pendingUsd: 0, limitUsd: 10, folder: "", bytes: 0, pictures: 0, videos: 0 });
    vi.mocked(api.studioGetPrefs).mockResolvedValue({ lastModel: {} } as unknown as StudioPrefs);
    vi.mocked(api.studioSetPrefs).mockResolvedValue({ lastModel: {} } as unknown as StudioPrefs);
    vi.mocked(api.studioStart).mockResolvedValue(run({ id: "new", status: "queued" }));
    useStudio.setState({ local: LOCAL, endpoints: [endpoint] });
    // On Flare (its price saved), with an extra setting and a prompt.
    useStudio.getState().chooseModel("image", { endpoint: 1 }, flare.id);
    useStudio.setState((s) => ({
      drafts: { ...s.drafts, image: { ...s.drafts.image, prompt: "a fox", extra: { moderation: "low" } } },
    }));
  });

  it("Create while a price is pending waits for it, then sends with the extras", async () => {
    let answer: (m: typeof nanoAnswered) => void = () => undefined;
    vi.mocked(api.studioModelPrice).mockReturnValue(new Promise((resolve) => (answer = resolve)));
    useStudio.getState().chooseModel("image", { endpoint: 1 }, nano.id);
    expect(useStudio.getState().holding.image).toBe(true);
    const pressed = useStudio.getState().start("image", false);
    await flush();
    // Waiting for the price: nothing sent yet, and another press does nothing.
    expect(api.studioStart).not.toHaveBeenCalled();
    expect(useStudio.getState().starting).toBe(true);
    expect(await useStudio.getState().start("image", false)).toBeNull();
    answer(nanoAnswered);
    expect((await pressed)?.id).toBe("new");
    expect(api.studioModelPrice).toHaveBeenCalledTimes(1);
    expect(api.studioStart).toHaveBeenCalledTimes(1);
    expect(api.studioStart).toHaveBeenCalledWith(
      expect.objectContaining({ model: nano.id, prompt: "a fox", extra: { moderation: "low" } }),
      false,
    );
    expect(useStudio.getState().holding.image).toBe(false);
    expect(useStudio.getState().drafts.image.note).toBeNull();
    expect(useStudio.getState().starting).toBe(false);
  });

  it("Create sends without extras when the price request fails, and says so", async () => {
    let fail: (e: unknown) => void = () => undefined;
    vi.mocked(api.studioModelPrice).mockReturnValue(new Promise((_, reject) => (fail = reject)));
    useStudio.getState().chooseModel("image", { endpoint: 1 }, nano.id);
    const pressed = useStudio.getState().start("image", false);
    await flush();
    fail(unreachable);
    expect((await pressed)?.id).toBe("new");
    expect(api.studioModelPrice).toHaveBeenCalledTimes(1);
    expect(api.studioStart).toHaveBeenCalledWith(expect.objectContaining({ model: nano.id, extra: {} }), false);
    expect(useStudio.getState().drafts.image.note).toBe("Sent without the extra settings: their price couldn't be read.");
    // They stay held, for Get the price; the failure is shown where it asks again.
    expect(useStudio.getState().holding.image).toBe(true);
    expect(useStudio.getState().priceError.image).toEqual(unreachable);
    // A later press asks for the price again.
    vi.mocked(api.studioModelPrice).mockResolvedValue(nanoAnswered);
    await useStudio.getState().start("image", false);
    expect(api.studioModelPrice).toHaveBeenCalledTimes(2);
    expect(api.studioStart).toHaveBeenLastCalledWith(expect.objectContaining({ extra: { moderation: "low" } }), false);
    expect(useStudio.getState().holding.image).toBe(false);
  });
});

// A command's answer is read before the run's task goes on, so the task's own event can come
// first: the copy the backend numbered higher stays, whichever comes last.
describe("a command's answer and a newer event", () => {
  /** A command whose answer (`answer`, numbered 5) waits until the event (numbered 6) is in. */
  async function eventFirst(command: () => Promise<unknown>, mock: { mockImplementation(f: () => Promise<Run>): unknown }) {
    let answer: (run: Run) => void = () => undefined;
    mock.mockImplementation(() => new Promise<Run>((resolve) => (answer = resolve)));
    const pressed = command();
    await flush();
    useStudio.getState().applyProgress(run({ id: "a", status: "running", seq: 6 }));
    answer(run({ id: "a", status: "queued", seq: 5 }));
    await pressed;
    expect(useStudio.getState().live.a?.status).toBe("running");
  }

  it("Cancel", async () => {
    await eventFirst(() => useStudio.getState().cancel("a"), vi.mocked(api.studioCancel));
  });

  it("Get it anyway", async () => {
    await eventFirst(() => useStudio.getState().fetchAnyway("a"), vi.mocked(api.studioFetchAnyway));
  });

  it("the answer to Unload the chat model?", async () => {
    await eventFirst(() => useStudio.getState().answerUnload("a", true), vi.mocked(api.studioAnswerUnload));
  });

  it("Make bigger", async () => {
    await eventFirst(() => useStudio.getState().upscale("o1", 2, null), vi.mocked(api.studioUpscale));
  });

  it("a press of Create, Again or Run again", async () => {
    vi.mocked(api.studioUsage).mockResolvedValue({ spentTodayUsd: 0, pendingUsd: 0, limitUsd: 10, folder: "", bytes: 0, pictures: 0, videos: 0 });
    vi.mocked(api.studioGetPrefs).mockResolvedValue({ lastModel: {} } as unknown as StudioPrefs);
    vi.mocked(api.studioSetPrefs).mockResolvedValue({ lastModel: {} } as unknown as StudioPrefs);
    await eventFirst(() => useStudio.getState().again(run({ id: "old", status: "done" })), vi.mocked(api.studioStart));
  });
});

// Task B2: what Studio has saved, read once when it opens, and the drafts it starts with.
describe("what is saved", () => {
  const openrouter: StudioEndpoint = {
    providerId: 1,
    name: "OpenRouter",
    company: "openrouter",
    host: "openrouter.ai",
    cloud: true,
    hasKey: true,
    fetchedAt: 1794900000000,
    models: MODELS,
  };
  const prefs = { lastModel: {}, suggestionDismissed: true } as unknown as StudioPrefs;

  function saved(local = LOCAL, endpoints: StudioEndpoint[] = []) {
    vi.mocked(api.studioModels).mockResolvedValue({ endpoints });
    vi.mocked(api.studioLocalModels).mockResolvedValue(local);
    vi.mocked(api.studioRuns).mockResolvedValue({ runs: [], next: null });
    vi.mocked(api.studioLive).mockResolvedValue([]);
    vi.mocked(api.studioGetPrefs).mockResolvedValue(prefs);
    vi.mocked(api.studioUsage).mockResolvedValue({ spentTodayUsd: 0, pendingUsd: 0, limitUsd: 10, folder: "", bytes: 0, pictures: 0, videos: 0 });
  }

  it("reads the Studio engine's state again into the local models, and a failed read leaves them", async () => {
    useStudio.setState({ local: LOCAL });
    const removed = { ...LOCAL.engine, state: "notInstalled" as const, downloadBytes: 30_303_000 };
    vi.mocked(api.studioEngineStatus).mockResolvedValue(removed);
    await useStudio.getState().refreshEngine();
    expect(useStudio.getState().local).toEqual({ ...LOCAL, engine: removed });
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    vi.mocked(api.studioEngineStatus).mockRejectedValue(new Error("gone"));
    await useStudio.getState().refreshEngine();
    expect(useStudio.getState().local?.engine).toEqual(removed);
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
    // Before the local models were read there is nothing to put it in.
    useStudio.setState({ local: null });
    vi.mocked(api.studioEngineStatus).mockResolvedValue(removed);
    await useStudio.getState().refreshEngine();
    expect(useStudio.getState().local).toBeNull();
  });

  it("reads each saved thing once, even when asked twice at once", async () => {
    saved();
    // The grid on All: its first page is the newest runs too.
    useStudio.setState({ grid: true });
    await Promise.all([useStudio.getState().load(), useStudio.getState().load()]);
    for (const read of [api.studioModels, api.studioLocalModels, api.studioRuns, api.studioLive, api.studioGetPrefs, api.studioUsage]) {
      expect(read).toHaveBeenCalledTimes(1);
    }
    expect(useStudio.getState().loaded).toBe(true);
  });

  it("the cards read the tab's own gallery, and the newest runs of both kinds besides", async () => {
    saved();
    useStudio.getState().showStudio("video");
    await useStudio.getState().load();
    expect(api.studioRuns).toHaveBeenCalledTimes(2);
    expect(api.studioRuns).toHaveBeenCalledWith({ kind: "video" }, null, 60);
    expect(api.studioRuns).toHaveBeenCalledWith({}, null, 50);
    expect(useStudio.getState().filter).toEqual({ kind: "video" });
    // Leaving the grid goes back to the tab's own gallery; the grid opens on All.
    await useStudio.getState().setGrid(true);
    expect(api.studioRuns).toHaveBeenLastCalledWith({ kind: null }, null, 60);
    await useStudio.getState().setGrid(false);
    expect(api.studioRuns).toHaveBeenLastCalledWith({ kind: "video", since: null }, null, 60);
  });

  it("the runs still working are kept as live", async () => {
    saved();
    vi.mocked(api.studioLive).mockResolvedValue([run({ id: "a", status: "running" })]);
    await useStudio.getState().load();
    expect(useStudio.getState().live.a?.status).toBe("running");
  });

  it("an event heard while the saved things are read is not overwritten by the older read of the runs working", async () => {
    saved();
    vi.mocked(api.studioLive).mockResolvedValue([run({ id: "a", status: "queued", seq: 4 })]);
    // The local models take longer to read than the runs still working.
    let localRead: (local: typeof LOCAL) => void = () => undefined;
    vi.mocked(api.studioLocalModels).mockImplementation(() => new Promise((resolve) => (localRead = resolve)));
    const loading = useStudio.getState().load();
    await flush();
    useStudio.getState().applyProgress(run({ id: "a", status: "running", seq: 6 }));
    localRead(LOCAL);
    await loading;
    expect(useStudio.getState().live.a?.status).toBe("running");
  });

  it("a model got later fills a tab that had none, and a chosen model stays", async () => {
    saved({ ...LOCAL, installed: [] });
    await useStudio.getState().load();
    expect(useStudio.getState().drafts.image.model).toBeNull();
    useStudio.getState().setPrompt("image", "lighthouse");
    vi.mocked(api.studioLocalModels).mockResolvedValue(LOCAL);
    await useStudio.getState().refreshLocal();
    expect(useStudio.getState().drafts.image).toMatchObject({ target: "thisComputer", model: "flux2-klein-4b-q4", prompt: "lighthouse" });
    expect(useStudio.getState().drafts.video).toMatchObject({ target: "thisComputer", model: "wan22-ti2v-5b-fast-q6" });
    // A local video model starts at 2 s and 480p (its Simple fields' starting values only).
    expect(useStudio.getState().drafts.video.values).toEqual({ resolution: "480p", duration: 2 });
    vi.mocked(api.studioRefreshModels).mockResolvedValue({ endpoints: [openrouter] });
    await useStudio.getState().refreshModels(1);
    expect(api.studioRefreshModels).toHaveBeenCalledWith(1);
    expect(useStudio.getState().endpoints).toEqual([openrouter]);
    expect(useStudio.getState().drafts.image).toMatchObject({ target: "thisComputer", model: "flux2-klein-4b-q4" });
  });

  it("reading again takes the lists, local models, preferences and spending, not the gallery's pages", async () => {
    saved({ ...LOCAL, installed: [] });
    await useStudio.getState().load();
    expect(useStudio.getState().drafts.image.model).toBeNull();
    useStudio.setState({ runs: [RUN, LOCAL_RUN] }); // more pages read since
    useStudio.getState().setPrompt("image", "lighthouse");
    // OpenRouter was added in Settings, and something was spent in the meantime.
    vi.mocked(api.studioModels).mockResolvedValue({ endpoints: [openrouter] });
    vi.mocked(api.studioUsage).mockResolvedValue({ spentTodayUsd: 0.5, pendingUsd: 0, limitUsd: 10, folder: "", bytes: 0, pictures: 0, videos: 0 });
    const pages = vi.mocked(api.studioRuns).mock.calls.length;
    await useStudio.getState().reread();
    for (const read of [api.studioModels, api.studioLocalModels, api.studioGetPrefs, api.studioUsage]) {
      expect(read).toHaveBeenCalledTimes(2);
    }
    expect(api.studioRuns).toHaveBeenCalledTimes(pages);
    expect(api.studioLive).toHaveBeenCalledTimes(1);
    expect(api.studioRefreshModels).not.toHaveBeenCalled();
    expect(useStudio.getState()).toMatchObject({ endpoints: [openrouter], runs: [RUN, LOCAL_RUN], usage: { spentTodayUsd: 0.5 } });
    expect(useStudio.getState().drafts.image).toMatchObject({ target: { endpoint: 1 }, model: "openai/gpt-image-2.6-flare", prompt: "lighthouse" });
    // A model chosen stays when a local one turns up later.
    vi.mocked(api.studioLocalModels).mockResolvedValue(LOCAL);
    await useStudio.getState().reread();
    expect(useStudio.getState().local).toEqual(LOCAL);
    expect(useStudio.getState().drafts.image).toMatchObject({ target: { endpoint: 1 }, model: "openai/gpt-image-2.6-flare" });
  });

  it("a search or Starred reads the gallery's first page again with the filter", async () => {
    saved();
    await useStudio.getState().load();
    vi.mocked(api.studioRuns).mockResolvedValue({ runs: [RUN], next: null });
    await useStudio.getState().setFilter({ text: "fox" });
    await useStudio.getState().setFilter({ starred: true });
    expect(api.studioRuns).toHaveBeenLastCalledWith({ kind: "image", text: "fox", starred: true }, null, expect.any(Number));
    expect(useStudio.getState().runs).toEqual([RUN]);
  });

  it("an older answer does not replace a newer filter's runs", async () => {
    saved();
    await useStudio.getState().load();
    let answerFirst: (page: { runs: Run[]; next: null }) => void = () => undefined;
    vi.mocked(api.studioRuns).mockImplementationOnce(() => new Promise((resolve) => (answerFirst = resolve)));
    const first = useStudio.getState().setFilter({ text: "f" });
    vi.mocked(api.studioRuns).mockResolvedValueOnce({ runs: [LOCAL_RUN], next: null });
    await useStudio.getState().setFilter({ text: "fox" });
    answerFirst({ runs: [RUN], next: null });
    await first;
    expect(useStudio.getState().runs).toEqual([LOCAL_RUN]);
  });

  it("a filter whose first page could not be read is put back, so the runs and the filter shown agree", async () => {
    saved();
    vi.mocked(api.studioRuns).mockResolvedValue({ runs: [RUN], next: { createdAt: 1, id: "x" } });
    await useStudio.getState().load();
    const before = useStudio.getState().filter;
    vi.mocked(api.studioRuns).mockRejectedValueOnce(new Error("database is locked"));
    await expect(useStudio.getState().setFilter({ starred: true })).rejects.toThrow("database is locked");
    expect(useStudio.getState().filter).toBe(before);
    expect(useStudio.getState().runs).toEqual([RUN]);
    // Load more then reads the next page of the filter the runs belong to.
    vi.mocked(api.studioRuns).mockResolvedValueOnce({ runs: [], next: null });
    await useStudio.getState().loadMore();
    expect(api.studioRuns).toHaveBeenLastCalledWith(before, { createdAt: 1, id: "x" }, 60);
  });

  it("the first page read when Studio opens does not replace a newer filter's runs", async () => {
    saved();
    let answerLoad: (page: { runs: Run[]; next: null }) => void = () => undefined;
    vi.mocked(api.studioRuns).mockImplementationOnce(() => new Promise((resolve) => (answerLoad = resolve)));
    const loading = useStudio.getState().load();
    vi.mocked(api.studioRuns).mockResolvedValueOnce({ runs: [LOCAL_RUN], next: null });
    await useStudio.getState().setFilter({ text: "fox" });
    answerLoad({ runs: [RUN], next: null }); // the unfiltered page, answered last
    await loading;
    expect(useStudio.getState().runs).toEqual([LOCAL_RUN]);
    expect(useStudio.getState()).toMatchObject({ loaded: true, filter: { kind: "image", text: "fox" } });
  });

  it("the newest runs are kept whatever the gallery's filter, with the runs heard of since", async () => {
    saved();
    vi.mocked(api.studioRuns).mockImplementation(async (filter) => ({ runs: filter.kind ? [] : [RUN], next: null }));
    // Opened on an unfiltered gallery (the grid on All), its first page is the newest runs: one read.
    useStudio.setState({ grid: true });
    await useStudio.getState().load();
    expect(api.studioRuns).toHaveBeenCalledTimes(1);
    expect(useStudio.getState().recentRuns).toEqual([RUN]);
    // A filter changes the gallery, not the newest runs; a run heard of comes first.
    await useStudio.getState().setFilter({ kind: "video" });
    useStudio.getState().applyProgress(LOCAL_RUN);
    expect(useStudio.getState().runs).toEqual([]);
    expect(useStudio.getState().recentRuns).toEqual([LOCAL_RUN, RUN]);
    // Read again on a filtered gallery: the newest runs are read without the filter.
    useStudio.setState({ recentRuns: [] });
    vi.mocked(api.studioRuns).mockClear();
    await useStudio.getState().load();
    expect(api.studioRuns).toHaveBeenCalledTimes(2);
    expect(api.studioRuns).toHaveBeenCalledWith({ kind: "video" }, null, 60);
    expect(api.studioRuns).toHaveBeenCalledWith({}, null, 50);
    expect(useStudio.getState()).toMatchObject({ runs: [], recentRuns: [RUN] });
  });

  it("changing the preferences sends only what changed", async () => {
    saved();
    vi.mocked(api.studioSetPrefs).mockResolvedValue({ ...prefs, suggestionDismissed: true });
    await useStudio.getState().setPrefs({ suggestionDismissed: true });
    expect(api.studioSetPrefs).toHaveBeenCalledWith({ suggestionDismissed: true });
    expect(useStudio.getState().prefs?.suggestionDismissed).toBe(true);
  });

  describe("lists read and fetched at the same time", () => {
    const unlisted: StudioEndpoint = { ...openrouter, fetchedAt: null, models: [] };
    const openai: StudioEndpoint = {
      providerId: 2,
      name: "OpenAI",
      company: "openai",
      host: "api.openai.com",
      cloud: true,
      hasKey: true,
      fetchedAt: 1794800000000,
      models: [],
    };

    it("a read of what is saved does not put back the lists a fetch got while it was on its way", async () => {
      saved({ ...LOCAL, installed: [] }, [unlisted]);
      await useStudio.getState().load();
      let answerRead: (models: { endpoints: StudioEndpoint[] }) => void = () => undefined;
      vi.mocked(api.studioModels).mockImplementationOnce(() => new Promise((resolve) => (answerRead = resolve)));
      const reading = useStudio.getState().reread(); // Settings closed
      vi.mocked(api.studioRefreshModels).mockResolvedValueOnce({ endpoints: [openrouter] });
      await useStudio.getState().refreshModels(1); // *Get the list*, answered first
      answerRead({ endpoints: [{ ...unlisted, name: "My OpenRouter" }] }); // read before the lists were saved
      await reading;
      // The endpoint as read (its new name), with the lists fetched.
      expect(useStudio.getState().endpoints).toEqual([{ ...openrouter, name: "My OpenRouter" }]);
      expect(useStudio.getState().drafts.image).toMatchObject({ target: { endpoint: 1 }, model: "openai/gpt-image-2.6-flare" });
      // A read started after the fetch takes what is saved, as it is.
      vi.mocked(api.studioModels).mockResolvedValueOnce({ endpoints: [unlisted] }); // the endpoint's address changed
      await useStudio.getState().reread();
      expect(useStudio.getState().endpoints).toEqual([unlisted]);
    });

    it("so does the first read, when Studio opens", async () => {
      saved({ ...LOCAL, installed: [] }, [unlisted]);
      let answerRead: (models: { endpoints: StudioEndpoint[] }) => void = () => undefined;
      vi.mocked(api.studioModels).mockImplementationOnce(() => new Promise((resolve) => (answerRead = resolve)));
      const loading = useStudio.getState().load();
      vi.mocked(api.studioRefreshModels).mockResolvedValueOnce({ endpoints: [openrouter] });
      await useStudio.getState().refreshModels(1);
      answerRead({ endpoints: [unlisted] });
      await loading;
      expect(useStudio.getState().endpoints).toEqual([openrouter]);
    });

    it("an older fetch's answer does not put back another endpoint's lists fetched since", async () => {
      saved(LOCAL, [unlisted, openai]);
      await useStudio.getState().load();
      let answerFirst: (models: { endpoints: StudioEndpoint[] }) => void = () => undefined;
      vi.mocked(api.studioRefreshModels).mockImplementationOnce(() => new Promise((resolve) => (answerFirst = resolve)));
      const first = useStudio.getState().refreshModels(1);
      const openaiNow: StudioEndpoint = { ...openai, fetchedAt: 1794950000000, models: [{ ...MODELS[0]!, id: "gpt-image-2.6-flare" }] };
      vi.mocked(api.studioRefreshModels).mockResolvedValueOnce({ endpoints: [unlisted, openaiNow] });
      await useStudio.getState().refreshModels(2);
      answerFirst({ endpoints: [openrouter, openai] }); // OpenAI's lists as they were when it started
      await first;
      expect(useStudio.getState().endpoints).toEqual([openrouter, openaiNow]);
    });
  });

  describe("an endpoint removed in Settings", () => {
    const openai: StudioEndpoint = {
      providerId: 2,
      name: "OpenAI",
      company: "openai",
      host: "api.openai.com",
      cloud: true,
      hasKey: true,
      fetchedAt: 1794900000000,
      models: [{ ...MODELS[0]!, id: "gpt-image-2.6-flare" }],
    };

    it("a tab set to it gets its first model again, and a tab set elsewhere stays", async () => {
      saved({ ...LOCAL, installed: [] }, [openrouter, openai]);
      await useStudio.getState().load();
      useStudio.getState().chooseModel("image", { endpoint: 2 }, "gpt-image-2.6-flare");
      useStudio.getState().setPrompt("video", "waves");
      expect(useStudio.getState().drafts.video).toMatchObject({ target: { endpoint: 1 }, model: "google/veo-3.1" });
      const image = useStudio.getState().drafts.image;
      vi.mocked(api.studioModels).mockResolvedValue({ endpoints: [openai] }); // OpenRouter removed
      await useStudio.getState().reread();
      expect(useStudio.getState().drafts.image).toBe(image);
      // OpenAI makes no video, and no local video model is installed: no model, the prompt kept.
      expect(useStudio.getState().drafts.video).toMatchObject({ target: null, model: null, prompt: "waves" });
    });

    it("also when an answer to Update model lists no longer has it", async () => {
      saved({ ...LOCAL, installed: [] }, [openrouter, openai]);
      await useStudio.getState().load();
      expect(useStudio.getState().drafts.image).toMatchObject({ target: { endpoint: 1 }, model: "openai/gpt-image-2.6-flare" });
      vi.mocked(api.studioRefreshModels).mockResolvedValueOnce({ endpoints: [openai] });
      await useStudio.getState().refreshModels(2);
      expect(useStudio.getState().drafts.image).toMatchObject({ target: { endpoint: 2 }, model: "gpt-image-2.6-flare" });
    });

    it("never moves a tab between this computer and the cloud otherwise", async () => {
      saved(LOCAL, [openrouter]);
      await useStudio.getState().load();
      const image = useStudio.getState().drafts.image;
      expect(image).toMatchObject({ target: "thisComputer", model: "flux2-klein-4b-q4" });
      vi.mocked(api.studioLocalModels).mockResolvedValue({ ...LOCAL, installed: [] }); // deleted
      await useStudio.getState().reread();
      expect(useStudio.getState().drafts.image).toBe(image);
    });
  });
});

describe("the gallery's results (Task B9)", () => {
  it("a star joins the result wherever the store holds it", async () => {
    useStudio.setState({ runs: [RUN], recentRuns: [RUN], live: { [RUN.id]: RUN } });
    vi.mocked(api.studioStar).mockResolvedValue({ ...RUN.outputs[1]!, starred: true });
    await useStudio.getState().star("o2", true);
    expect(api.studioStar).toHaveBeenCalledWith("o2", true);
    const s = useStudio.getState();
    for (const held of [s.runs[0]!, s.recentRuns[0]!, s.live[RUN.id]!]) {
      expect(held.outputs.map((o) => o.starred)).toEqual([false, true, false, false]);
    }
  });

  it("deleted results leave the store, and a finished run left without results goes with them", async () => {
    const failed = run({ id: "failed", status: "failed", outputs: [{ ...RUN.outputs[0]!, id: "f1", runId: "failed" }] });
    useStudio.setState({ runs: [RUN, LOCAL_RUN, failed], recentRuns: [RUN, LOCAL_RUN], live: { [RUN.id]: RUN } });
    vi.mocked(api.studioDelete).mockResolvedValue(undefined);
    vi.mocked(api.studioUsage).mockResolvedValue({
      spentTodayUsd: 0.04,
      pendingUsd: 0,
      limitUsd: 10,
      folder: "/g",
      bytes: 0,
      pictures: 0,
      videos: 0,
    });
    await useStudio.getState().remove(["o1", "o2", "o3", "o4", "l1", "f1"]);
    expect(api.studioDelete).toHaveBeenCalledWith(["o1", "o2", "o3", "o4", "l1", "f1"]);
    const s = useStudio.getState();
    expect(s.runs.map((r) => r.id)).toEqual(["local-run", "failed"]);
    expect(s.runs[0]!.outputs.map((o) => o.id)).toEqual(["l2"]);
    // A run that ended without finishing keeps its card (as the backend keeps it).
    expect(s.runs[1]!.outputs).toEqual([]);
    expect(s.recentRuns.map((r) => r.id)).toEqual(["local-run"]);
    expect(s.live).toEqual({});
    await flush();
    // What the gallery holds is read again; today's spending stays as the backend says.
    expect(api.studioUsage).toHaveBeenCalled();
  });

  it("a run is judged on its newest copy: an older page copy without results does not bring its card back", async () => {
    // The gallery's page read the video while it was waiting; it finished since (`live`).
    const waiting = run({ id: "v", kind: "video", status: "waiting", outputs: [], seq: 3 });
    const done = run({ id: "v", kind: "video", status: "done", outputs: [{ ...RUN.outputs[0]!, id: "v1", runId: "v" }], seq: 9 });
    const other = run({ id: "kept", seq: 2 });
    useStudio.setState({ runs: [waiting, other], recentRuns: [waiting, other], live: { v: done } });
    vi.mocked(api.studioDelete).mockResolvedValue(undefined);
    vi.mocked(api.studioUsage).mockResolvedValue({ spentTodayUsd: 0, pendingUsd: 0, limitUsd: 10, folder: "/g", bytes: 0, pictures: 0, videos: 0 });
    await useStudio.getState().remove(["v1"]);
    const s = useStudio.getState();
    expect(s.runs.map((r) => r.id)).toEqual(["kept"]);
    expect(s.recentRuns.map((r) => r.id)).toEqual(["kept"]);
    expect(s.live).toEqual({});
  });

  it("a run kept after a delete shows its newest copy, stripped, in every place", async () => {
    const outputs = RUN.outputs.slice(0, 2).map((o, i) => ({ ...o, id: `r${i}`, runId: "r" }));
    const older = run({ id: "r", status: "running", outputs: [], seq: 1 });
    const newest = run({ id: "r", status: "done", outputs, seq: 5 });
    useStudio.setState({ runs: [older], recentRuns: [older], live: { r: newest } });
    vi.mocked(api.studioDelete).mockResolvedValue(undefined);
    vi.mocked(api.studioUsage).mockResolvedValue({ spentTodayUsd: 0, pendingUsd: 0, limitUsd: 10, folder: "/g", bytes: 0, pictures: 0, videos: 0 });
    await useStudio.getState().remove(["r0"]);
    const s = useStudio.getState();
    for (const copy of [s.runs[0], s.recentRuns[0], s.live.r]) {
      expect(copy).toMatchObject({ status: "done", seq: 5 });
      expect(copy?.outputs.map((o) => o.id)).toEqual(["r1"]);
    }
  });

  it("Delete stopped and failed runs takes every run that ended without finishing off the cards", async () => {
    const ended = (id: string, status: Run["status"]) => run({ id, status, outputs: [] });
    const failed = ended("failed", "failed");
    const blocked = ended("blocked", "blocked");
    const cancelled = ended("cancelled", "cancelled");
    const interrupted = ended("interrupted", "interrupted");
    const waiting = run({ id: "waiting", status: "waiting", outputs: [] });
    // Each run is judged as it stands now: a video read waiting that has failed since goes, and
    // one read failed that *Get it anyway* took back to waiting stays.
    const failedSince = ended("failed-since", "waiting");
    const takenBack = ended("taken-back", "failed");
    useStudio.setState({
      runs: [RUN, failed, blocked, failedSince, takenBack, LOCAL_RUN],
      recentRuns: [RUN, cancelled],
      live: {
        [interrupted.id]: interrupted,
        [waiting.id]: waiting,
        [RUN.id]: RUN,
        [failedSince.id]: { ...failedSince, status: "failed" },
        [takenBack.id]: { ...takenBack, status: "waiting" },
      },
    });
    vi.mocked(api.studioDeleteUnfinished).mockResolvedValue(4);
    vi.mocked(api.studioUsage).mockResolvedValue({
      spentTodayUsd: 0.04,
      pendingUsd: 0,
      limitUsd: 10,
      folder: "/g",
      bytes: 0,
      pictures: 0,
      videos: 0,
    });
    await expect(useStudio.getState().removeUnfinished()).resolves.toBe(4);
    expect(api.studioDeleteUnfinished).toHaveBeenCalledTimes(1);
    const s = useStudio.getState();
    expect(s.runs.map((r) => r.id)).toEqual([RUN.id, "taken-back", LOCAL_RUN.id]);
    expect(s.recentRuns.map((r) => r.id)).toEqual([RUN.id]);
    expect(Object.keys(s.live).sort()).toEqual([RUN.id, "taken-back", "waiting"].sort());
    await flush();
    // What the gallery holds is read again.
    expect(api.studioUsage).toHaveBeenCalled();
  });

  it("a Delete stopped and failed runs that fails keeps the cards", async () => {
    const failed = run({ id: "failed", status: "failed", outputs: [] });
    useStudio.setState({ runs: [failed] });
    vi.mocked(api.studioDeleteUnfinished).mockRejectedValue({ code: "internal", message: "no", nextStep: "", details: "" });
    await expect(useStudio.getState().removeUnfinished()).rejects.toMatchObject({ code: "internal" });
    expect(useStudio.getState().runs).toEqual([failed]);
  });

  it("a delete that fails changes nothing", async () => {
    useStudio.setState({ runs: [RUN] });
    vi.mocked(api.studioDelete).mockRejectedValue({ code: "internal", message: "no", nextStep: "", details: "" });
    await expect(useStudio.getState().remove(["o1"])).rejects.toMatchObject({ code: "internal" });
    expect(useStudio.getState().runs).toEqual([RUN]);
  });

  it("Load more reads the page after the last one for the same filter, once at a time", async () => {
    const next = { createdAt: RUN.createdAt, id: RUN.id };
    useStudio.setState({ runs: [RUN], next, filter: { starred: true } });
    let answer: (page: { runs: Run[]; next: null }) => void = () => undefined;
    vi.mocked(api.studioRuns).mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const first = useStudio.getState().loadMore();
    const second = useStudio.getState().loadMore();
    answer({ runs: [LOCAL_RUN, RUN], next: null });
    await Promise.all([first, second]);
    expect(api.studioRuns).toHaveBeenCalledTimes(1);
    expect(api.studioRuns).toHaveBeenCalledWith({ starred: true }, next, 60);
    // A run already read is not shown twice.
    expect(useStudio.getState()).toMatchObject({ runs: [RUN, LOCAL_RUN], next: null });
  });

  it("Load more after the last page reads nothing, and reads again once there is a next page", async () => {
    useStudio.setState({ runs: [RUN], next: null, filter: {} });
    await useStudio.getState().loadMore();
    expect(api.studioRuns).not.toHaveBeenCalled();
    const next = { createdAt: RUN.createdAt, id: RUN.id };
    useStudio.setState({ next });
    vi.mocked(api.studioRuns).mockResolvedValue({ runs: [LOCAL_RUN], next: null });
    await useStudio.getState().loadMore();
    expect(api.studioRuns).toHaveBeenCalledWith({}, next, 60);
    expect(useStudio.getState()).toMatchObject({ runs: [RUN, LOCAL_RUN], next: null });
  });

  it("a page for a filter changed since is dropped", async () => {
    const next = { createdAt: RUN.createdAt, id: RUN.id };
    useStudio.setState({ runs: [RUN], next, filter: {} });
    let answer: (page: { runs: Run[]; next: null }) => void = () => undefined;
    vi.mocked(api.studioRuns).mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const more = useStudio.getState().loadMore();
    vi.mocked(api.studioRuns).mockResolvedValueOnce({ runs: [], next: null });
    await useStudio.getState().setFilter({ kind: "video" });
    answer({ runs: [LOCAL_RUN], next: null });
    await more;
    expect(useStudio.getState().runs).toEqual([]);
  });
});

describe("LoRAs in the draft", () => {
  const sdxl = LOCAL.installed.find((m) => m.loraBase === "sdxl")!;
  const field = sdxl.model.params.find((p) => p.kind.type === "loras")!;
  const lora = (id: string, name: string, base: Lora["base"]): Lora => ({
    id,
    name,
    base,
    format: "kohya",
    sizeBytes: 3,
    source: "import",
    repo: null,
    missing: false,
  });
  const attached = () => useStudio.getState().drafts.image.values[field.key];

  beforeEach(() => {
    useStudio.setState({ local: LOCAL, loras: [lora("a", "pixel art ü", "sdxl"), lora("b", "style", "sdxl")] });
    useStudio.getState().chooseModel("image", "thisComputer", sdxl.model.id);
  });

  it("attachLora adds weight 1 and setLoraWeight clamps to -1..2 in steps of 0.05", () => {
    const { attachLora, setLoraWeight } = useStudio.getState();
    attachLora("a");
    expect(attached()).toEqual([{ id: "a", weight: 1, highNoise: false }]);
    // The same LoRA is not attached twice.
    attachLora("a");
    expect(attached()).toHaveLength(1);
    setLoraWeight("a", 2.37);
    expect(attached()).toEqual([{ id: "a", weight: 2, highNoise: false }]);
    setLoraWeight("a", 0.83);
    expect(attached()).toEqual([{ id: "a", weight: 0.85, highNoise: false }]);
    setLoraWeight("a", -7);
    expect((attached() as { weight: number }[])[0]!.weight).toBe(-1);
  });

  it("the bounds are the field's own, and no more than its max are attached", () => {
    if (field.kind.type !== "loras") throw new Error("not a LoRA field");
    const max = field.kind.max;
    for (let i = 0; i < max + 2; i++) useStudio.getState().attachLora(`l${i}`);
    expect(attached()).toHaveLength(max);
  });

  it("high-noise is kept only for a model with a high-noise part; detaching the last one unsets the value", () => {
    const { attachLora, setLoraHighNoise, detachLora } = useStudio.getState();
    attachLora("a");
    attachLora("b");
    // SDXL has no high-noise part.
    setLoraHighNoise("a", true);
    expect(attached()).toEqual([
      { id: "a", weight: 1, highNoise: false },
      { id: "b", weight: 1, highNoise: false },
    ]);
    detachLora("a");
    expect(attached()).toEqual([{ id: "b", weight: 1, highNoise: false }]);
    detachLora("b");
    expect(field.key in useStudio.getState().drafts.image.values).toBe(false);
  });

  it("a draft without a model leaves its values alone", () => {
    const s = useStudio.getState();
    useStudio.setState({ drafts: { ...s.drafts, image: { ...s.drafts.image, target: null, model: null } } });
    const before = useStudio.getState().drafts.image.values;
    useStudio.getState().attachLora("a");
    expect(useStudio.getState().drafts.image.values).toBe(before);
  });

  it("a model switch keeps the LoRAs that fit and names each it removes", () => {
    // Final review, area 3, I1: klein to sd_xl_base_1.0 with two LoRAs attached kept none and
    // said "[object Object]".
    const klein = LOCAL.installed.find((m) => m.loraBase === "flux2-klein")!;
    useStudio.setState({
      loras: [lora("a", "pixel art ü", "sdxl"), lora("k", "klein style", "flux2-klein"), lora("u", "mystery", null)],
    });
    const { attachLora, chooseModel } = useStudio.getState();
    chooseModel("image", "thisComputer", klein.model.id);
    attachLora("a");
    attachLora("k");
    attachLora("u");
    chooseModel("image", "thisComputer", sdxl.model.id);
    const draft = useStudio.getState().drafts.image;
    expect(draft.values[field.key]).toEqual([
      { id: "a", weight: 1, highNoise: false },
      { id: "u", weight: 1, highNoise: false },
    ]);
    expect(draft.note).toBe("The LoRA klein style was made for FLUX.2 klein models, so it was removed.");
  });

  it("lorasFor lists LoRAs for the model's base first", () => {
    useStudio.setState({
      loras: [
        lora("other", "other", "flux"),
        lora("fit", "fit", "sdxl"),
        lora("unk", "unk", null),
        lora("fit2", "fit2", "sdxl"),
      ],
    });
    const ids = (list: Lora[]) => list.map((l) => l.id);
    const groups = useStudio.getState().lorasFor(sdxl);
    expect({ fits: ids(groups.fits), unknown: ids(groups.unknown), others: ids(groups.others) }).toEqual({
      fits: ["fit", "fit2"],
      unknown: ["unk"],
      others: ["other"],
    });
    // A model of no known type judges none of them.
    const blind = useStudio.getState().lorasFor({ ...sdxl, loraBase: null });
    expect({ fits: blind.fits, others: blind.others, unknown: ids(blind.unknown) }).toEqual({
      fits: [],
      others: [],
      unknown: ["other", "fit", "unk", "fit2"],
    });
  });
});

describe("the settings line", () => {
  it("the settings line names attached LoRAs", () => {
    const model = LOCAL.installed.find((m) => m.loraBase === "sdxl")!.model;
    const key = model.params.find((p) => p.kind.type === "loras")!.key;
    const loras: Lora[] = [
      { id: "local:a", name: "pixel art ü", base: "sdxl", format: "kohya", sizeBytes: 3, source: "import", repo: null, missing: false },
    ];
    const used = run({
      ...LOCAL_RUN,
      params: {
        ...LOCAL_RUN.params,
        [key]: [
          { id: "local:a", weight: 0.8, highNoise: false },
          { id: "hf:o/r:styles/style.safetensors", weight: 1, highNoise: false },
          { id: "local:gone", weight: 0.30000000000000004, highNoise: false },
        ],
      },
    });
    expect(settingsParts(used, model, loras)).toContain("LoRAs: pixel art ü 0.8, style 1, a removed LoRA 0.3");
    // A run with none says nothing about them; nor does a cloud run.
    expect(settingsParts(LOCAL_RUN, model, loras).some((p) => p.startsWith("LoRAs"))).toBe(false);
    expect(settingsParts({ ...used, runsOn: "cloud" }, null, loras).some((p) => p.startsWith("LoRAs"))).toBe(false);
  });
});
