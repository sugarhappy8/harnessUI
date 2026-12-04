// Voice's store (0.3.0 Task W1): what Voice has saved, read when it is first shown; the three
// Voice events and the app's downloads, followed; the model Voice speaks with; and where a
// failure goes (the section's banner, never nowhere). Task W2: the first run's one rule, Make
// again, the playback speed, and the one sound that plays at a time. Task W3: a voice's name
// rules, the model a new voice is tried with, the two dialogs, and Use this voice. Task W5: a
// repository's page in Get models, its download, and *Add a model file*.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DownloadGroup, ErrorInfo } from "../lib/types";
import type { VoiceClip, VoiceEngineStatus, VoiceModels } from "../components/voice/types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
}));
vi.mock("../lib/ipc", () => ipc);
vi.mock("../components/voice/api");

const api = await import("../components/voice/api");
const { CHATTERBOX, CLIPS, clip, download, ENGINE, KOKORO, models, PREFS, QWEN, QWEN_READY, repoDetail, SOPRANO, VOICES } = await import(
  "../components/voice/testing/fixtures"
);
const {
  cloningModel,
  followVoice,
  isFirstRun,
  nameProblem,
  playbackEnded,
  playbackStarted,
  processorNote,
  stopAllPlayback,
  useVoice,
  voiceProblem,
  voicesUnsure,
  voiceToUse,
} = await import("./voice");
const { useDownloads } = await import("./downloads");

const INITIAL = useVoice.getState();

const REFUSED: ErrorInfo = {
  code: "download_no_space",
  message: "There is not enough free space for this model.",
  nextStep: "Free some space, then try again.",
  details: "needs 270 MB, 120 MB free",
};

async function flush() {
  for (let i = 0; i < 10; i++) await Promise.resolve();
}

/** What the backend answers to the five reads Voice makes when it is first shown. */
function saved(patch: { models?: VoiceModels; clips?: VoiceClip[]; next?: string | null; engine?: VoiceEngineStatus } = {}) {
  vi.mocked(api.voiceModels).mockResolvedValue(patch.models ?? models());
  vi.mocked(api.voiceVoices).mockResolvedValue(VOICES);
  vi.mocked(api.voicePrefs).mockResolvedValue(PREFS);
  vi.mocked(api.voiceEngineStatus).mockResolvedValue(patch.engine ?? ENGINE);
  vi.mocked(api.voiceClips).mockResolvedValue({ clips: patch.clips ?? [], next: patch.next ?? null });
  vi.mocked(api.voiceSetPrefs).mockImplementation(async (change) => ({ ...PREFS, ...change }));
  // A model loaded once for its voices: one never loaded turns out to have none of its own.
  vi.mocked(api.voiceModelPrepare).mockImplementation(async (id) => {
    const model = [...(patch.models ?? models()).installed, KOKORO, CHATTERBOX, QWEN, SOPRANO].find((m) => m.id === id)!;
    return { ...model, voices: model.voices ?? [] };
  });
}

/** The handlers the store gave the three Voice events and `download-progress`, once it follows. */
const heard: {
  engine?: (s: VoiceEngineStatus) => void;
  clip?: (c: VoiceClip) => void;
  modelsChanged?: () => void;
  download?: (g: DownloadGroup) => void;
} = {};
const unlisten = { engine: vi.fn(), clip: vi.fn(), modelsChanged: vi.fn(), download: vi.fn() };

beforeEach(() => {
  vi.clearAllMocks();
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  saved();
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(async (handler) => {
    heard.download = handler;
    return unlisten.download;
  });
  vi.mocked(api.onVoiceEngine).mockImplementation(async (handler) => {
    heard.engine = handler;
    return unlisten.engine;
  });
  vi.mocked(api.onVoiceClip).mockImplementation(async (handler) => {
    heard.clip = handler;
    return unlisten.clip;
  });
  vi.mocked(api.onVoiceModelsChanged).mockImplementation(async (handler) => {
    heard.modelsChanged = handler;
    return unlisten.modelsChanged;
  });
});

describe("what Voice has saved", () => {
  it("is read in five reads when Voice is first shown: models, voices, preferences, the engine, the newest clips", async () => {
    saved({ models: models([KOKORO]), clips: CLIPS, next: "older" });
    const prefs = { ...PREFS, defaultModelId: KOKORO.id };
    vi.mocked(api.voicePrefs).mockResolvedValue(prefs);
    expect(useVoice.getState().loaded).toBe(false);
    await useVoice.getState().load();
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(api.voiceVoices).toHaveBeenCalledTimes(1);
    expect(api.voicePrefs).toHaveBeenCalledTimes(1);
    expect(api.voiceEngineStatus).toHaveBeenCalledTimes(1);
    expect(api.voiceClips).toHaveBeenCalledTimes(1);
    expect(api.voiceClips).toHaveBeenCalledWith(null);
    const s = useVoice.getState();
    expect(s.loaded).toBe(true);
    expect(s.models?.installed).toEqual([KOKORO]);
    expect(s.voices).toEqual(VOICES);
    expect(s.prefs).toEqual(prefs);
    expect(s.engine).toEqual(ENGINE);
    expect(s.clips.map((c) => c.id)).toEqual(["clip-4", "clip-3", "clip-2", "clip-1"]);
    expect(s.next).toBe("older");
  });

  it("a read that fails rejects and leaves Voice not read, so showing it again reads again", async () => {
    vi.mocked(api.voicePrefs).mockRejectedValue(REFUSED);
    await expect(useVoice.getState().load()).rejects.toBe(REFUSED);
    expect(useVoice.getState().loaded).toBe(false);
    vi.mocked(api.voicePrefs).mockResolvedValue(PREFS);
    await useVoice.getState().load();
    expect(useVoice.getState().loaded).toBe(true);
  });

  it("asked for twice at once (as React's development mode asks), is read once, and both wait for all of it", async () => {
    saved({ models: models([KOKORO]) });
    const first = useVoice.getState().load();
    const second = useVoice.getState().load();
    await first;
    // Never marked read with the models still on their way: that would show the first run.
    expect(useVoice.getState()).toMatchObject({ loaded: true, modelId: KOKORO.id });
    await second;
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(api.voiceClips).toHaveBeenCalledTimes(1);
    // A later read, once that one ended, reads again.
    await useVoice.getState().load();
    expect(api.voiceModels).toHaveBeenCalledTimes(2);
  });

  it("read again, takes the models, voices, preferences and the engine, and the newest clips as they are now (Task WW3, R3-26)", async () => {
    const working = clip({ id: "a", state: "working", piecesDone: 1, piecesTotal: 3, seq: 4 });
    const older = clip({ id: "b", createdAt: "2026-11-29T09:00:00Z" });
    saved({ models: models([KOKORO]), clips: [working, older], next: "cursor-b" });
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: KOKORO.id });
    await useVoice.getState().load();
    vi.clearAllMocks();
    // The clip ended while its event was not heard (Voice's notice showed): the page has it done.
    saved({ models: models([KOKORO, QWEN]), clips: [{ ...working, state: "done", piecesDone: 3, seq: 5 }], next: null });
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: KOKORO.id, readAloud: true });
    await useVoice.getState().reread();
    expect(api.voiceClips).toHaveBeenCalledExactlyOnceWith(null);
    expect(useVoice.getState().models?.installed).toEqual([KOKORO, QWEN]);
    expect(useVoice.getState().prefs?.readAloud).toBe(true);
    expect(useVoice.getState().clips.map((c) => [c.id, c.state])).toEqual([
      ["a", "done"],
      ["b", "done"],
    ]);
    // The older pages read so far stay as they were read.
    expect(useVoice.getState().next).toBe("cursor-b");
  });

  it("Show older reads the page after the one held, with its cursor, and adds it below", async () => {
    saved({ clips: [clip({ id: "b", createdAt: "2026-11-30T09:00:00Z" })], next: "cursor-1" });
    await useVoice.getState().load();
    vi.mocked(api.voiceClips).mockResolvedValue({ clips: [clip({ id: "a", createdAt: "2026-11-29T09:00:00Z" })], next: null });
    await useVoice.getState().loadMoreClips();
    expect(api.voiceClips).toHaveBeenLastCalledWith("cursor-1");
    expect(useVoice.getState().clips.map((c) => c.id)).toEqual(["b", "a"]);
    expect(useVoice.getState().next).toBeNull();
    // With no older page, nothing is asked.
    vi.mocked(api.voiceClips).mockClear();
    await useVoice.getState().loadMoreClips();
    expect(api.voiceClips).not.toHaveBeenCalled();
  });
});

describe("the model Voice speaks with", () => {
  it("is none while nothing is installed", async () => {
    await useVoice.getState().load();
    expect(useVoice.getState().modelId).toBeNull();
  });

  it("starts at the default model of the preferences when it is installed, else at the first installed", async () => {
    saved({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: QWEN.id });
    await useVoice.getState().load();
    expect(useVoice.getState().modelId).toBe(QWEN.id);

    useVoice.setState(INITIAL, true);
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: "catalog:gone" });
    await useVoice.getState().load();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
  });

  it("starts with the default voice of the preferences", async () => {
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultVoice: { kind: "builtIn", name: "af_bella" } });
    await useVoice.getState().load();
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "af_bella" });
  });

  it("a default voice the starting model is known not to have gives way to the model's own; one it has stays", async () => {
    saved({ models: models([KOKORO]) });
    const prefs = { ...PREFS, defaultModelId: KOKORO.id };
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...prefs, defaultVoice: { kind: "builtIn", name: "Vivian" } });
    await useVoice.getState().load();
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
    useVoice.setState(INITIAL, true);
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...prefs, defaultVoice: { kind: "builtIn", name: "bm_george" } });
    await useVoice.getState().load();
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "bm_george" });
  });

  it("the model chosen for the person becomes the default while there is none, so reading aloud has a model too", async () => {
    saved({ models: models([KOKORO, QWEN]) });
    await useVoice.getState().load();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(api.voiceSetPrefs).toHaveBeenCalledExactlyOnceWith({ defaultModelId: KOKORO.id });
    await flush();
    expect(useVoice.getState().prefs?.defaultModelId).toBe(KOKORO.id);
  });

  it("Use it picks a model and closes Get models, and leaves a default that is installed alone", async () => {
    saved({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: KOKORO.id });
    await useVoice.getState().load();
    useVoice.getState().showGetModels(true);
    useVoice.getState().pickModel(QWEN.id);
    expect(useVoice.getState()).toMatchObject({ modelId: QWEN.id, getModelsOpen: false });
    expect(api.voiceSetPrefs).not.toHaveBeenCalled();
  });

  it("a default that could not be saved is said on the banner, the model is used all the same, and Use it saves it", async () => {
    saved({ models: models([KOKORO, QWEN]) });
    vi.mocked(api.voiceSetPrefs).mockRejectedValueOnce(REFUSED);
    await useVoice.getState().load();
    await flush();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(useVoice.getState().error).toEqual(REFUSED);
    useVoice.getState().pickModel(QWEN.id);
    expect(api.voiceSetPrefs).toHaveBeenLastCalledWith({ defaultModelId: QWEN.id });
    await flush();
    expect(useVoice.getState().prefs?.defaultModelId).toBe(QWEN.id);
  });

  it("picking a model whose voices are not known yet loads it once, so they are; one chosen for the person is not loaded", async () => {
    saved({ models: models([QWEN, KOKORO]) });
    await useVoice.getState().load();
    // Chosen for the person as Voice opened: nothing is loaded for that.
    expect(useVoice.getState().modelId).toBe(QWEN.id);
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
    useVoice.getState().pickModel(KOKORO.id);
    expect(api.voiceModelPrepare).not.toHaveBeenCalled();
    useVoice.getState().pickModel(QWEN.id);
    expect(api.voiceModelPrepare).toHaveBeenCalledExactlyOnceWith(QWEN.id);
    await flush();
    expect(useVoice.getState().models?.installed[0]?.voices).toEqual([]);
    // Known now: picked again, it is not loaded for it.
    useVoice.getState().pickModel(QWEN.id);
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
  });

  it("a model picked that cannot be loaded for its voices is said on the banner, and stays picked", async () => {
    saved({ models: models([KOKORO, QWEN]) });
    await useVoice.getState().load();
    vi.mocked(api.voiceModelPrepare).mockRejectedValue(REFUSED);
    useVoice.getState().pickModel(QWEN.id);
    await flush();
    expect(useVoice.getState().error).toEqual(REFUSED);
    expect(useVoice.getState().modelId).toBe(QWEN.id);
  });

  it("a built-in voice the newly picked model does not have gives way to the model's own voice; one it has stays", async () => {
    saved({ models: models([KOKORO, { ...QWEN, voices: ["Vivian"], defaultVoice: "Vivian" }]) });
    await useVoice.getState().load();
    useVoice.getState().setVoice({ kind: "builtIn", name: "af_bella" });
    useVoice.getState().pickModel(KOKORO.id);
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "af_bella" });
    useVoice.getState().pickModel(QWEN.id);
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
    // A voice of the person's own stays chosen: the composer says when the model cannot use it.
    useVoice.getState().setVoice({ kind: "own", voiceId: "voice-mira" });
    useVoice.getState().pickModel(KOKORO.id);
    expect(useVoice.getState().voice).toEqual({ kind: "own", voiceId: "voice-mira" });
  });

  it("a model that was deleted is no longer the one used: the next installed one is, or none", async () => {
    saved({ models: models([KOKORO, QWEN]) });
    await useVoice.getState().load();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([QWEN]));
    await useVoice.getState().deleteModel(KOKORO.id);
    expect(api.voiceModelDelete).toHaveBeenCalledWith(KOKORO.id);
    expect(useVoice.getState().modelId).toBe(QWEN.id);
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    await useVoice.getState().deleteModel(QWEN.id);
    expect(useVoice.getState().modelId).toBeNull();
  });
});

describe("the voice a model can speak with", () => {
  const mira = { kind: "own", voiceId: "voice-mira" } as const;
  const usual = { kind: "default" } as const;

  it("a model with one voice and no cloning speaks with that voice, whatever was chosen before", () => {
    expect(voiceToUse(mira, VOICES, SOPRANO)).toEqual(usual);
    expect(voiceToUse({ kind: "builtIn", name: "af_bella" }, VOICES, SOPRANO)).toEqual(usual);
    expect(voiceProblem(mira, VOICES, SOPRANO)).toBeNull();
  });

  it("any other model speaks with the voice chosen; a voice of the person's that is gone is no voice chosen", () => {
    expect(voiceToUse(mira, VOICES, QWEN_READY)).toEqual(mira);
    expect(voiceToUse(mira, VOICES, KOKORO)).toEqual(mira);
    expect(voiceToUse({ kind: "builtIn", name: "af_bella" }, VOICES, KOKORO)).toEqual({ kind: "builtIn", name: "af_bella" });
    expect(voiceToUse(usual, VOICES, CHATTERBOX)).toEqual(usual);
    expect(voiceToUse({ kind: "own", voiceId: "voice-gone" }, VOICES, QWEN_READY)).toEqual(usual);
    expect(voiceToUse(mira, VOICES, null)).toEqual(mira);
  });

  it("a built-in voice the model is known not to have is its default voice; one of a model never loaded is taken at its word", () => {
    expect(voiceToUse({ kind: "builtIn", name: "Vivian" }, VOICES, KOKORO)).toEqual(usual);
    expect(voiceToUse({ kind: "builtIn", name: "default" }, VOICES, CHATTERBOX)).toEqual({ kind: "builtIn", name: "default" });
    expect(voiceToUse({ kind: "builtIn", name: "Vivian" }, VOICES, QWEN)).toEqual({ kind: "builtIn", name: "Vivian" });
    // So a model that clones and has none of its own is not spoken with a voice it never had.
    expect(voiceProblem({ kind: "builtIn", name: "Vivian" }, VOICES, QWEN_READY)).toBe("pickVoice");
  });

  it("what a model that clones would speak with cannot be told before it was loaded once, unless a voice of the person's is chosen", () => {
    expect(voicesUnsure(usual, VOICES, QWEN)).toBe(true);
    expect(voicesUnsure({ kind: "builtIn", name: "default" }, VOICES, { ...CHATTERBOX, voices: null })).toBe(true);
    expect(voicesUnsure(mira, VOICES, QWEN)).toBe(false);
    // Loaded once, it is known; and a model that does not clone always has a voice of its own.
    expect(voicesUnsure(usual, VOICES, QWEN_READY)).toBe(false);
    expect(voicesUnsure(usual, VOICES, { ...KOKORO, voices: null, defaultVoice: null })).toBe(false);
    expect(voicesUnsure(usual, VOICES, null)).toBe(false);
  });

  it("a voice of the person's cannot be used with a model that does not clone", () => {
    expect(voiceProblem(mira, VOICES, KOKORO)).toBe("notCloning");
    expect(voiceProblem(mira, VOICES, QWEN_READY)).toBeNull();
    expect(voiceProblem(mira, VOICES, CHATTERBOX)).toBeNull();
  });

  it("a model that clones and has no voice of its own needs one of the person's: its default is no choice", () => {
    expect(voiceProblem(usual, VOICES, QWEN_READY)).toBe("pickVoice");
    expect(voiceProblem(usual, [], QWEN_READY)).toBe("pickVoice");
    expect(voiceProblem({ kind: "own", voiceId: "voice-gone" }, VOICES, QWEN_READY)).toBe("pickVoice");
    // A model with a voice of its own speaks with it.
    expect(voiceProblem(usual, VOICES, CHATTERBOX)).toBeNull();
    expect(voiceProblem(usual, VOICES, KOKORO)).toBeNull();
    // Never loaded, its voices are not known: nothing is refused before they are.
    expect(voiceProblem(usual, VOICES, QWEN)).toBeNull();
  });
});

describe("the first run", () => {
  it("is shown while no model is chosen and none is installed", async () => {
    await useVoice.getState().load();
    expect(useVoice.getState()).toMatchObject({ loaded: true, modelId: null });
    expect(isFirstRun(useVoice.getState())).toBe(true);
  });

  it("is over once a model is installed: back at Voice after one finished installing meanwhile, it is chosen", async () => {
    await useVoice.getState().load();
    expect(isFirstRun(useVoice.getState())).toBe(true);
    // Its download ended while the chat was shown; Voice shown again reads what is there now.
    saved({ models: models([KOKORO]) });
    await useVoice.getState().reread();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(isFirstRun(useVoice.getState())).toBe(false);
  });

  it("is not shown while clips are held or an older page of them exists, though no model is left (WW1 R2-01)", async () => {
    saved({ models: models([KOKORO]), clips: [clip()] });
    await useVoice.getState().load();
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    await useVoice.getState().deleteModel(KOKORO.id);
    expect(useVoice.getState().modelId).toBeNull();
    expect(isFirstRun(useVoice.getState())).toBe(false);
    // Only an older page: the clips are still there to be read.
    useVoice.setState({ clips: [], next: "cursor-30" });
    expect(isFirstRun(useVoice.getState())).toBe(false);
    // A clip stopped before any piece was made has no card: it is not a clip to keep in sight.
    useVoice.setState({ clips: [clip({ state: "stopped", piecesDone: 0 })], next: null });
    expect(isFirstRun(useVoice.getState())).toBe(true);
  });

  it("never shows with a model installed, whichever read found it, and is back when the last model is deleted", async () => {
    saved({ models: models([KOKORO]) });
    await useVoice.getState().load();
    expect(isFirstRun(useVoice.getState())).toBe(false);
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    await useVoice.getState().deleteModel(KOKORO.id);
    expect(isFirstRun(useVoice.getState())).toBe(true);
    // Read again by any of its ways (here: after a download), one installed and none chosen is chosen.
    vi.mocked(api.voiceModels).mockResolvedValue(models([QWEN]));
    await useVoice.getState().refreshModels();
    expect(useVoice.getState().modelId).toBe(QWEN.id);
    expect(isFirstRun(useVoice.getState())).toBe(false);
  });
});

describe("following the backend", () => {
  it("follows the three Voice events and the app's downloads, and stops each", async () => {
    const stop = followVoice();
    await flush();
    expect(api.onVoiceEngine).toHaveBeenCalledTimes(1);
    expect(api.onVoiceClip).toHaveBeenCalledTimes(1);
    expect(api.onVoiceModelsChanged).toHaveBeenCalledTimes(1);
    expect(ipc.onDownloadProgress).toHaveBeenCalledTimes(1);
    // The downloads as they are now are read once listening has started.
    expect(ipc.listDownloads).toHaveBeenCalledTimes(1);
    stop();
    for (const u of Object.values(unlisten)) expect(u).toHaveBeenCalledTimes(1);
  });

  it("voice-engine gives the engine's newest status", async () => {
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    const ready: VoiceEngineStatus = { state: "ready", modelId: KOKORO.id, onProcessor: true, note: "chatFillsCard", error: null, behindClip: false };
    heard.engine!(ready);
    expect(useVoice.getState().engine).toEqual(ready);
    stop();
  });

  it("keeps what voice-engine said over an older answer of the read at start", async () => {
    let answer: (s: VoiceEngineStatus) => void = () => undefined;
    vi.mocked(api.voiceEngineStatus).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const stop = followVoice();
    const loading = useVoice.getState().load();
    await flush();
    const ready: VoiceEngineStatus = { state: "ready", modelId: KOKORO.id, onProcessor: false, note: null, error: null, behindClip: false };
    heard.engine!(ready);
    answer(ENGINE);
    await loading;
    expect(useVoice.getState().engine).toEqual(ready);
    stop();
  });

  it("voice-clip adds a new clip at the top and keeps only an update with a higher seq", async () => {
    saved({ clips: [clip({ id: "a", seq: 4, createdAt: "2026-11-30T09:00:00Z" })] });
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    heard.clip!(clip({ id: "b", seq: 1, state: "working", piecesDone: 0, piecesTotal: 3, createdAt: "2026-11-30T10:00:00Z" }));
    expect(useVoice.getState().clips.map((c) => c.id)).toEqual(["b", "a"]);
    heard.clip!(clip({ id: "b", seq: 3, state: "working", piecesDone: 2, piecesTotal: 3, createdAt: "2026-11-30T10:00:00Z" }));
    expect(useVoice.getState().clips[0]).toMatchObject({ id: "b", piecesDone: 2 });
    // An older copy that comes later, and the same copy twice, change nothing.
    heard.clip!(clip({ id: "b", seq: 2, state: "working", piecesDone: 1, piecesTotal: 3, createdAt: "2026-11-30T10:00:00Z" }));
    heard.clip!(clip({ id: "b", seq: 3, state: "failed", piecesDone: 0, piecesTotal: 3, createdAt: "2026-11-30T10:00:00Z" }));
    expect(useVoice.getState().clips[0]).toMatchObject({ id: "b", state: "working", piecesDone: 2 });
    heard.clip!(clip({ id: "b", seq: 4, state: "done", piecesDone: 3, piecesTotal: 3, createdAt: "2026-11-30T10:00:00Z" }));
    expect(useVoice.getState().clips[0]).toMatchObject({ id: "b", state: "done" });
    expect(useVoice.getState().clips).toHaveLength(2);
    stop();
  });

  it("keeps a clip's newer state heard while the first page was on its way", async () => {
    let answer: (page: { clips: VoiceClip[]; next: string | null }) => void = () => undefined;
    vi.mocked(api.voiceClips).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const stop = followVoice();
    const loading = useVoice.getState().load();
    await flush();
    heard.clip!(clip({ id: "a", seq: 6, state: "done" }));
    answer({ clips: [clip({ id: "a", seq: 5, state: "working" })], next: null });
    await loading;
    expect(useVoice.getState().clips).toHaveLength(1);
    expect(useVoice.getState().clips[0]).toMatchObject({ id: "a", state: "done" });
    stop();
  });

  it("voice-models-changed reads the models again", async () => {
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceModels).mockClear();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    heard.modelsChanged!();
    await flush();
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(useVoice.getState().models?.installed).toEqual([KOKORO]);
    expect(useVoice.getState().models?.suggested[0]?.installedId).toBe(KOKORO.id);
    stop();
  });

  it("voice-models-changed reads the preferences again too, so a default a delete took out is not shown (Task RW1)", async () => {
    // The default voice is Mira's own, and the backend takes her out as she is deleted.
    saved({ models: models([KOKORO]) });
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: KOKORO.id, defaultVoice: { kind: "own", voiceId: "voice-mira" } });
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: KOKORO.id, defaultVoice: { kind: "default" } });
    heard.modelsChanged!();
    await flush();
    expect(useVoice.getState().prefs?.defaultVoice).toEqual({ kind: "default" });
    expect(useVoice.getState().models?.installed).toEqual([KOKORO]);
    stop();
  });

  it("a model that arrives while none is chosen is chosen, and the first run is over", async () => {
    await useVoice.getState().load();
    expect(isFirstRun(useVoice.getState())).toBe(true);
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    heard.modelsChanged!();
    await flush();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(isFirstRun(useVoice.getState())).toBe(false);
    // As with Use it, it becomes the default while there is none.
    expect(api.voiceSetPrefs).toHaveBeenCalledExactlyOnceWith({ defaultModelId: KOKORO.id });
    stop();
  });

  it("a model that arrives while another is chosen changes nothing: Use it picks it", async () => {
    saved({ models: models([KOKORO]) });
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, QWEN]));
    heard.modelsChanged!();
    await flush();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    stop();
  });

  it("a models read that fails after an event is said on the banner", async () => {
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceModels).mockRejectedValue(REFUSED);
    heard.modelsChanged!();
    await flush();
    expect(useVoice.getState().error).toEqual(REFUSED);
    stop();
  });

  it("download-progress keeps the app's download groups up, and a voice model's finished download reads the models again", async () => {
    // Another model is chosen, so the download is kept until its model is used.
    saved({ models: models([QWEN_READY]) });
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceModels).mockClear();
    heard.download!(download());
    expect(useDownloads.getState().groups.map((g) => g.id)).toEqual(["voice-group-1"]);
    expect(useVoice.getState().doneDownloads).toEqual([]);
    expect(api.voiceModels).not.toHaveBeenCalled();
    vi.mocked(api.voiceModels).mockResolvedValue(models([QWEN_READY, KOKORO]));
    heard.download!(download({ status: "done", bytesDone: 270_000_000 }));
    await flush();
    expect(useVoice.getState().modelId).toBe(QWEN_READY.id);
    expect(useVoice.getState().doneDownloads).toEqual(["voice-group-1"]);
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(useVoice.getState().models?.installed).toEqual([QWEN_READY, KOKORO]);
    // Said twice, it is listed once.
    heard.download!(download({ status: "done", bytesDone: 270_000_000 }));
    expect(useVoice.getState().doneDownloads).toEqual(["voice-group-1"]);
    stop();
  });

  it("the first download on the first run: the store chooses its model, so the download is not kept as one still to use", async () => {
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    expect(useVoice.getState().modelId).toBeNull();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    heard.download!(download({ status: "done", bytesDone: 270_000_000 }));
    await flush();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(useVoice.getState().doneDownloads).toEqual([]);
    // Its models event read first: the download's end that follows is not kept either.
    useVoice.setState(INITIAL, true);
    useDownloads.setState({ groups: [] });
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    await useVoice.getState().load();
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    heard.modelsChanged!();
    await flush();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    heard.download!(download({ status: "done", bytesDone: 270_000_000 }));
    await flush();
    expect(useVoice.getState().doneDownloads).toEqual([]);
    stop();
  });

  it("a cancelled voice download reads the models again, so its card offers Download again", async () => {
    saved({ models: models([], { "kokoro-82m": { downloadGroup: "voice-group-1" } }) });
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceModels).mockClear();
    vi.mocked(api.voiceModels).mockResolvedValue(models());
    heard.download!(download({ status: "cancelled", voiceModelId: null }));
    await flush();
    expect(api.voiceModels).toHaveBeenCalledTimes(1);
    expect(useVoice.getState().models?.suggested[0]?.downloadGroup).toBeNull();
    stop();
  });

  it("a chat model's or a Studio model's download is not Voice's", async () => {
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceModels).mockClear();
    heard.download!(download({ id: "g-chat", status: "done", voiceModelId: null }));
    heard.download!(download({ id: "g-studio", status: "done", voiceModelId: undefined, genModelId: "z-image-turbo-q4" }));
    await flush();
    expect(useVoice.getState().doneDownloads).toEqual([]);
    expect(api.voiceModels).not.toHaveBeenCalled();
    stop();
  });
});

describe("downloading a suggested model", () => {
  it("sends its catalog id, then reads the downloads and the models, and gives the download group", async () => {
    await useVoice.getState().load();
    vi.mocked(api.voiceDownloadSuggested).mockResolvedValue("voice-group-1");
    ipc.listDownloads.mockResolvedValue([download()]);
    vi.mocked(api.voiceModels).mockResolvedValue(models([], { "kokoro-82m": { downloadGroup: "voice-group-1" } }));
    await expect(useVoice.getState().downloadSuggested("kokoro-82m")).resolves.toBe("voice-group-1");
    expect(api.voiceDownloadSuggested).toHaveBeenCalledWith("kokoro-82m");
    expect(useDownloads.getState().groups.map((g) => g.id)).toEqual(["voice-group-1"]);
    expect(useVoice.getState().models?.suggested[0]?.downloadGroup).toBe("voice-group-1");
  });

  it("rejects with why it did not start, and fail puts that on the banner until it is dismissed", async () => {
    await useVoice.getState().load();
    vi.mocked(api.voiceDownloadSuggested).mockRejectedValue(REFUSED);
    await useVoice.getState().downloadSuggested("kokoro-82m").catch(useVoice.getState().fail);
    expect(useVoice.getState().error).toEqual(REFUSED);
    useVoice.getState().dismissError();
    expect(useVoice.getState().error).toBeNull();
  });

  it("fail turns anything thrown into the four parts the banner shows", () => {
    useVoice.getState().fail(new Error("socket closed"));
    const shown = useVoice.getState().error;
    expect(shown?.message.length).toBeGreaterThan(0);
    expect(shown?.nextStep.length).toBeGreaterThan(0);
    expect(shown?.details).toContain("socket closed");
  });
});

describe("an action for every command", () => {
  it("each sends its command with what it was given", async () => {
    saved({ models: models([KOKORO]), clips: [clip({ id: "a" })] });
    await useVoice.getState().load();
    const s = useVoice.getState();
    vi.mocked(api.voiceModelPrepare).mockResolvedValue({ ...QWEN, voices: [], defaultVoice: null });
    vi.mocked(api.voiceSetPrefs).mockResolvedValue({ ...PREFS, readAloud: true });
    vi.mocked(api.voiceCreateVoice).mockResolvedValue({ ...VOICES[0]!, id: "voice-new", name: "Ana" });
    vi.mocked(api.voiceRenameVoice).mockResolvedValue({ ...VOICES[0]!, name: "Mira B" });
    vi.mocked(api.voiceClipStart).mockResolvedValue(clip({ id: "new", seq: 1, state: "working", createdAt: "2026-11-30T11:00:00Z" }));
    vi.mocked(api.voiceAddFiles).mockResolvedValue(QWEN);
    vi.mocked(api.voiceDownloadRepo).mockResolvedValue("voice-group-2");

    await s.prepareModel(QWEN.id);
    expect(api.voiceModelPrepare).toHaveBeenCalledWith(QWEN.id);
    await s.stopEngine();
    expect(api.voiceEngineStop).toHaveBeenCalledTimes(1);
    await s.refreshEngine();
    await s.refreshPrefs();
    await s.refreshVoices();
    await s.setPrefs({ readAloud: true });
    expect(api.voiceSetPrefs).toHaveBeenCalledWith({ readAloud: true });
    expect(useVoice.getState().prefs?.readAloud).toBe(true);
    await s.consent();
    expect(api.voiceConsent).toHaveBeenCalledTimes(1);
    await s.analyzeReference(["/a.wav"]);
    expect(api.voiceReferenceAnalyze).toHaveBeenCalledWith(["/a.wav"]);
    await s.previewReference(["/a.wav"], [{ file: 0, start: 0, end: 5 }]);
    expect(api.voiceReferencePreview).toHaveBeenCalledWith(["/a.wav"], [{ file: 0, start: 0, end: 5 }]);
    const made = { name: "Ana", language: null, transcript: null, paths: ["/a.wav"], parts: [], consentVersion: 1 };
    await s.createVoice(made);
    expect(api.voiceCreateVoice).toHaveBeenCalledWith(made);
    expect(useVoice.getState().voices.map((v) => v.name)).toContain("Ana");
    await s.renameVoice("voice-mira", "Mira B");
    expect(api.voiceRenameVoice).toHaveBeenCalledWith("voice-mira", "Mira B");
    expect(useVoice.getState().voices.find((v) => v.id === "voice-mira")?.name).toBe("Mira B");
    await s.voiceReference("voice-mira");
    expect(api.voiceVoiceReference).toHaveBeenCalledWith("voice-mira");
    await s.deleteVoice("voice-mira");
    expect(api.voiceDeleteVoice).toHaveBeenCalledWith("voice-mira");
    expect(useVoice.getState().voices.some((v) => v.id === "voice-mira")).toBe(false);
    await s.startClip("Hello.", KOKORO.id, { kind: "default" });
    expect(api.voiceClipStart).toHaveBeenCalledWith("Hello.", KOKORO.id, { kind: "default" });
    expect(useVoice.getState().clips[0]?.id).toBe("new");
    await s.cancelClip("new");
    expect(api.voiceClipCancel).toHaveBeenCalledWith("new");
    await s.clipBytes("a");
    expect(api.voiceClipBytes).toHaveBeenCalledWith("a");
    await s.saveClipAs("a", "/home/me/a.wav");
    expect(api.voiceClipSaveAs).toHaveBeenCalledWith("a", "/home/me/a.wav");
    vi.mocked(api.voiceClipDelete).mockResolvedValue({ sound: "removed" });
    await s.deleteClip("a");
    expect(api.voiceClipDelete).toHaveBeenCalledWith("a");
    expect(useVoice.getState().clips.some((c) => c.id === "a")).toBe(false);
    await s.speak("req-1", "Hello.", null, null);
    expect(api.voiceSpeak).toHaveBeenCalledWith("req-1", "Hello.", null, null);
    await s.cancelSpeak(null);
    expect(api.voiceSpeakCancel).toHaveBeenCalledWith(null);
    await s.search("kokoro");
    expect(api.voiceSearch).toHaveBeenCalledWith("kokoro");
    await s.repo("ggml-org/Kokoro-82M-GGUF");
    expect(api.voiceRepo).toHaveBeenCalledWith("ggml-org/Kokoro-82M-GGUF");
    await expect(s.downloadRepo("o/r", "rev", "a.gguf", "mmproj-a.gguf")).resolves.toBe("voice-group-2");
    expect(api.voiceDownloadRepo).toHaveBeenCalledWith("o/r", "rev", "a.gguf", "mmproj-a.gguf");
    await s.inspectFiles(["/a.gguf"]);
    expect(api.voiceInspectFiles).toHaveBeenCalledWith(["/a.gguf"]);
    await s.addFiles("/a.gguf", "/mmproj-a.gguf", "copy");
    expect(api.voiceAddFiles).toHaveBeenCalledWith("/a.gguf", "/mmproj-a.gguf", "copy");
  });

  it("a voice that was deleted is no longer the one chosen", async () => {
    await useVoice.getState().load();
    useVoice.getState().setVoice({ kind: "own", voiceId: "voice-mira" });
    await useVoice.getState().deleteVoice("voice-mira");
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
  });

  // Task X1: the backend labels a clip spoken in a voice that is gone "voice deleted" when it reads
  // it (clips.rs `clip_dto`); its seq stays, so the clips held are read again and each copy of the
  // same seq taken, over every page held. A clip made meanwhile is kept, and newer states too.
  it("deleting a voice reads the clips held again, so those made with it say voice deleted", async () => {
    const mira = (id: string, seq: number, label = "Mira") => clip({ id, seq, voiceLabel: label, createdAt: `2026-11-30T09:0${seq}:00Z` });
    saved({ clips: [mira("c3", 3), mira("c2", 2)], next: "c2" });
    await useVoice.getState().load();
    vi.mocked(api.voiceClips).mockResolvedValueOnce({ clips: [mira("c1", 1)], next: null });
    await useVoice.getState().loadMoreClips();
    vi.mocked(api.voiceClips)
      .mockResolvedValueOnce({ clips: [mira("c3", 3, "voice deleted"), mira("c2", 2, "voice deleted")], next: "c2" })
      .mockResolvedValueOnce({ clips: [mira("c1", 1, "voice deleted")], next: null });
    await useVoice.getState().deleteVoice("voice-mira");
    expect(api.voiceClips).toHaveBeenLastCalledWith("c2");
    expect(useVoice.getState().clips.map((c) => [c.id, c.voiceLabel])).toEqual([
      ["c3", "voice deleted"],
      ["c2", "voice deleted"],
      ["c1", "voice deleted"],
    ]);
    expect(useVoice.getState().next).toBeNull();
  });

  // Task FW2: the read again relabels the clips held and leaves the person's place in the list.
  it("deleting a voice keeps the person's place in the clips: no clip is added, and Show older reads on from where they were", async () => {
    const mira = (id: string, seq: number, label = "Mira") => clip({ id, seq, voiceLabel: label, createdAt: `2026-11-30T09:0${seq}:00Z` });
    saved({ clips: [mira("c3", 3), mira("c2", 2)], next: "c2" });
    await useVoice.getState().load();
    // A clip made since, so more clips are held than the page read.
    useVoice.getState().applyClip(mira("c4", 4));
    vi.mocked(api.voiceClips)
      .mockResolvedValueOnce({ clips: [mira("c4", 4, "voice deleted"), mira("c3", 3, "voice deleted")], next: "c3" })
      .mockResolvedValueOnce({ clips: [mira("c2", 2, "voice deleted"), mira("c1", 1, "voice deleted")], next: "c1" });
    await useVoice.getState().deleteVoice("voice-mira");
    expect(useVoice.getState().clips.map((c) => [c.id, c.voiceLabel])).toEqual([
      ["c4", "voice deleted"],
      ["c3", "voice deleted"],
      ["c2", "voice deleted"],
    ]);
    expect(useVoice.getState().next).toBe("c2");
    vi.mocked(api.voiceClips).mockResolvedValueOnce({ clips: [mira("c1", 1, "voice deleted")], next: null });
    await useVoice.getState().loadMoreClips();
    expect(api.voiceClips).toHaveBeenLastCalledWith("c2");
    expect(useVoice.getState().clips.map((c) => c.id)).toEqual(["c4", "c3", "c2", "c1"]);
    expect(useVoice.getState().next).toBeNull();
  });

  it("Show older pressed while a deleted voice's clips are read again keeps what it read: nothing older is offered after the last clip", async () => {
    const mira = (id: string, seq: number, label = "Mira") => clip({ id, seq, voiceLabel: label, createdAt: `2026-11-30T09:0${seq}:00Z` });
    saved({ clips: [mira("c3", 3), mira("c2", 2)], next: "c2" });
    await useVoice.getState().load();
    let give!: (page: { clips: VoiceClip[]; next: string | null }) => void;
    vi.mocked(api.voiceClips)
      .mockReturnValueOnce(new Promise((resolve) => (give = resolve)))
      .mockResolvedValueOnce({ clips: [mira("c1", 1, "voice deleted")], next: null });
    const deleting = useVoice.getState().deleteVoice("voice-mira");
    await flush();
    await useVoice.getState().loadMoreClips();
    expect(api.voiceClips).toHaveBeenLastCalledWith("c2");
    give({ clips: [mira("c3", 3, "voice deleted"), mira("c2", 2, "voice deleted")], next: "c2" });
    await deleting;
    expect(useVoice.getState().clips.map((c) => [c.id, c.voiceLabel])).toEqual([
      ["c3", "voice deleted"],
      ["c2", "voice deleted"],
      ["c1", "voice deleted"],
    ]);
    expect(useVoice.getState().next).toBeNull();
  });

  it("a voice deleted whose clips cannot be read again is still deleted; the banner says why", async () => {
    await useVoice.getState().load();
    vi.mocked(api.voiceClips).mockRejectedValueOnce({ code: "storage", message: "The clips could not be read.", nextStep: "Try again.", details: "" });
    await useVoice.getState().deleteVoice("voice-mira");
    expect(useVoice.getState().voices.map((v) => v.id)).not.toContain("voice-mira");
    await flush();
    expect(useVoice.getState().error?.message).toBe("The clips could not be read.");
  });

  // Task WW1 (R2-34): the backend deletes the voice's row first and only then removes its
  // recording; refused there, the voice is gone though the call failed.
  it("a voice deleted whose recording could not be removed leaves the lists and the clips are read again; the refusal is passed on (WW1 R2-34)", async () => {
    const mira = clip({ id: "c1", seq: 1, voiceLabel: "Mira" });
    saved({ clips: [mira] });
    await useVoice.getState().load();
    useVoice.getState().setVoice({ kind: "own", voiceId: "voice-mira" });
    const stuck: ErrorInfo = {
      code: "storage",
      message: "The voice is deleted, but its recording could not be removed.",
      nextStep: "You can remove it from the voices folder inside the Voice folder yourself.",
      details: "",
    };
    vi.mocked(api.voiceDeleteVoice).mockRejectedValueOnce(stuck);
    vi.mocked(api.voiceVoices).mockResolvedValue(VOICES.filter((v) => v.id !== "voice-mira"));
    vi.mocked(api.voiceClips).mockResolvedValue({ clips: [{ ...mira, voiceLabel: "voice deleted" }], next: null });
    await expect(useVoice.getState().deleteVoice("voice-mira")).rejects.toEqual(stuck);
    expect(useVoice.getState().voices.map((v) => v.id)).not.toContain("voice-mira");
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
    expect(useVoice.getState().clips[0]?.voiceLabel).toBe("voice deleted");
  });

  it("a voice the backend would not delete stays listed, and the refusal is passed on (WW1 R2-34)", async () => {
    await useVoice.getState().load();
    const refused: ErrorInfo = { code: "storage", message: "The voices could not be saved.", nextStep: "Try again.", details: "" };
    vi.mocked(api.voiceDeleteVoice).mockRejectedValueOnce(refused);
    vi.mocked(api.voiceClips).mockClear();
    await expect(useVoice.getState().deleteVoice("voice-mira")).rejects.toEqual(refused);
    expect(useVoice.getState().voices.map((v) => v.id)).toContain("voice-mira");
    expect(api.voiceClips).not.toHaveBeenCalled();
  });

  it("a model prepared takes its place among the installed ones, with its voices", async () => {
    saved({ models: models([QWEN]) });
    await useVoice.getState().load();
    vi.mocked(api.voiceModelPrepare).mockResolvedValue({ ...QWEN, voices: ["default"], defaultVoice: "default" });
    await useVoice.getState().prepareModel(QWEN.id);
    expect(useVoice.getState().models?.installed[0]?.voices).toEqual(["default"]);
  });
});

describe("the processor note", () => {
  it("is said only while the engine runs with a note", () => {
    expect(processorNote(null)).toBeNull();
    expect(processorNote(ENGINE)).toBeNull();
    expect(processorNote({ ...ENGINE, state: "ready", onProcessor: true, note: "studioWorking" })).toBe(
      "Voice runs on the processor while Studio is working.",
    );
    expect(processorNote({ ...ENGINE, state: "starting", onProcessor: true, note: "cardFailed" })).toBe(
      "Voice could not start on the graphics card, so it runs on the processor.",
    );
    // Stopped, nothing runs anywhere: the line would not be true.
    expect(processorNote({ ...ENGINE, state: "stopped", note: "chatFillsCard" })).toBeNull();
    // A reason a newer backend adds has no words here: no line, never a code.
    expect(processorNote({ ...ENGINE, state: "ready", note: "somethingNew" as never })).toBeNull();
  });
});

describe("making a clip", () => {
  it("Create's new clip joins the clips at the top, and is the one the view shows", async () => {
    saved({ models: models([KOKORO]), clips: [clip({ id: "a" })] });
    await useVoice.getState().load();
    expect(useVoice.getState().startedClip).toBeNull();
    vi.mocked(api.voiceClipStart).mockResolvedValue(clip({ id: "new", seq: 1, state: "working", createdAt: "2026-11-30T11:00:00Z" }));
    await useVoice.getState().startClip("Hello.", KOKORO.id, { kind: "default" });
    expect(useVoice.getState().clips.map((c) => c.id)).toEqual(["new", "a"]);
    expect(useVoice.getState().startedClip).toBe("new");
  });

  it("a model is listed as having its voices got for as long as that takes, whether they are found or not", async () => {
    saved({ models: models([QWEN]) });
    await useVoice.getState().load();
    expect(useVoice.getState().gettingVoices).toEqual([]);
    let answer: (m: typeof QWEN) => void = () => undefined;
    vi.mocked(api.voiceModelPrepare).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const asked = useVoice.getState().prepareModel(QWEN.id);
    expect(useVoice.getState().gettingVoices).toEqual([QWEN.id]);
    answer(QWEN_READY);
    await asked;
    expect(useVoice.getState().gettingVoices).toEqual([]);
    vi.mocked(api.voiceModelPrepare).mockRejectedValue(REFUSED);
    const again = useVoice.getState().prepareModel(QWEN.id);
    expect(useVoice.getState().gettingVoices).toEqual([QWEN.id]);
    await expect(again).rejects.toBe(REFUSED);
    expect(useVoice.getState().gettingVoices).toEqual([]);
  });

  it("voices found by loading a model are kept when a models read still says they are not known", async () => {
    saved({ models: models([{ ...CHATTERBOX, voices: null, defaultVoice: null }]) });
    await useVoice.getState().load();
    vi.mocked(api.voiceModelPrepare).mockResolvedValue(CHATTERBOX);
    await useVoice.getState().prepareModel(CHATTERBOX.id);
    expect(useVoice.getState().models?.installed[0]).toMatchObject({ voices: ["default"], defaultVoice: "default" });
    // A read asked before the load ended answers after it, with the model as it was.
    await useVoice.getState().refreshModels();
    expect(useVoice.getState().models?.installed[0]).toMatchObject({ voices: ["default"], defaultVoice: "default" });
    // What the backend then knows takes its place.
    vi.mocked(api.voiceModels).mockResolvedValue(models([{ ...CHATTERBOX, voices: ["default", "calm"] }]));
    await useVoice.getState().refreshModels();
    expect(useVoice.getState().models?.installed[0]?.voices).toEqual(["default", "calm"]);
  });

  it("a model that was loaded and still names no voices is taken to have none: its voices are never left unknown", async () => {
    saved({ models: models([QWEN]) });
    await useVoice.getState().load();
    vi.mocked(api.voiceModelPrepare).mockResolvedValue(QWEN);
    await expect(useVoice.getState().prepareModel(QWEN.id)).resolves.toMatchObject({ id: QWEN.id, voices: [] });
    expect(useVoice.getState().models?.installed[0]?.voices).toEqual([]);
  });

  it("a model's voices are asked for once while the answer is on its way", async () => {
    saved({ models: models([QWEN]) });
    await useVoice.getState().load();
    let answer: (m: typeof QWEN) => void = () => undefined;
    vi.mocked(api.voiceModelPrepare).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const first = useVoice.getState().prepareModel(QWEN.id);
    const second = useVoice.getState().prepareModel(QWEN.id);
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(1);
    answer({ ...QWEN, voices: [], defaultVoice: null });
    await Promise.all([first, second]);
    expect(useVoice.getState().models?.installed[0]?.voices).toEqual([]);
    // Once answered, a later ask is a new one.
    void useVoice.getState().prepareModel(QWEN.id);
    expect(api.voiceModelPrepare).toHaveBeenCalledTimes(2);
  });
});

describe("Make again", () => {
  const QWEN_READY = { ...QWEN, voices: [], defaultVoice: null };

  it("puts the clip's text, model and voice back in the composer, and starts nothing", async () => {
    saved({ models: models([KOKORO, QWEN_READY]) });
    await useVoice.getState().load();
    useVoice.getState().setText("Something else.");
    const made = clip({ text: "Mira: Where were you?", modelId: QWEN.id, modelName: QWEN.name, voiceLabel: "Mira" });
    expect(useVoice.getState().makeAgain(made)).toEqual({ model: true, voice: true });
    expect(useVoice.getState()).toMatchObject({
      text: "Mira: Where were you?",
      modelId: QWEN.id,
      voice: { kind: "own", voiceId: "voice-mira" },
    });
    expect(api.voiceClipStart).not.toHaveBeenCalled();
  });

  it("finds a built-in voice of the clip's model by its name, and the first of several voices of the person's", async () => {
    saved({ models: models([KOKORO, QWEN_READY]) });
    await useVoice.getState().load();
    useVoice.getState().pickModel(QWEN.id);
    expect(useVoice.getState().makeAgain(clip({ voiceLabel: "bm_george" }))).toEqual({ model: true, voice: true });
    expect(useVoice.getState()).toMatchObject({ modelId: KOKORO.id, voice: { kind: "builtIn", name: "bm_george" } });
    const two = clip({ modelId: QWEN.id, modelName: QWEN.name, voiceLabel: "Tom, Mira" });
    expect(useVoice.getState().makeAgain(two)).toEqual({ model: true, voice: true });
    expect(useVoice.getState()).toMatchObject({ modelId: QWEN.id, voice: { kind: "own", voiceId: "voice-tom" } });
  });

  it("says which of the model and the voice could not be put back: a model that is gone leaves the one chosen, a voice that is gone the model's own", async () => {
    saved({ models: models([KOKORO]) });
    await useVoice.getState().load();
    useVoice.getState().setVoice({ kind: "builtIn", name: "af_bella" });
    const gone = clip({ text: "Old words.", modelId: null, modelName: "A deleted model", voiceLabel: "voice deleted" });
    expect(useVoice.getState().makeAgain(gone)).toEqual({ model: false, voice: false });
    expect(useVoice.getState()).toMatchObject({ text: "Old words.", modelId: KOKORO.id, voice: { kind: "default" } });
    // A clip made with the model's own voice is named by the model, and is put back as that.
    const own = clip({ voiceLabel: KOKORO.name });
    expect(useVoice.getState().makeAgain(own)).toEqual({ model: true, voice: true });
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
  });

  it("a clip whose model's voices are not known yet keeps its built-in voice by its name; a deleted voice is still not found", async () => {
    const unloaded = { ...KOKORO, voices: null, defaultVoice: null };
    saved({ models: models([unloaded]) });
    await useVoice.getState().load();
    expect(useVoice.getState().makeAgain(clip({ voiceLabel: "bm_george" }))).toEqual({ model: true, voice: true });
    expect(useVoice.getState().voice).toEqual({ kind: "builtIn", name: "bm_george" });
    // A voice of the person's is still found as theirs.
    expect(useVoice.getState().makeAgain(clip({ voiceLabel: "Mira" }))).toEqual({ model: true, voice: true });
    expect(useVoice.getState().voice).toEqual({ kind: "own", voiceId: "voice-mira" });
    // A voice that was deleted is no built-in voice, known or not.
    expect(useVoice.getState().makeAgain(clip({ voiceLabel: "voice deleted" }))).toEqual({ model: true, voice: false });
    expect(useVoice.getState().voice).toEqual({ kind: "default" });
  });
});

describe("the playback speed", () => {
  it("starts at 1 and is kept for the session, not in the preferences", async () => {
    await useVoice.getState().load();
    expect(useVoice.getState().speed).toBe(1);
    useVoice.getState().setSpeed(1.25);
    expect(useVoice.getState().speed).toBe(1.25);
    expect(api.voiceSetPrefs).not.toHaveBeenCalled();
  });
});

describe("one sound at a time", () => {
  it("a sound that starts pauses the one playing, and stopAllPlayback pauses whatever plays", () => {
    const first = vi.fn();
    const second = vi.fn();
    playbackStarted(first);
    expect(first).not.toHaveBeenCalled();
    playbackStarted(second);
    expect(first).toHaveBeenCalledTimes(1);
    expect(second).not.toHaveBeenCalled();
    stopAllPlayback();
    expect(second).toHaveBeenCalledTimes(1);
    // With nothing playing, it does nothing.
    stopAllPlayback();
    expect(first).toHaveBeenCalledTimes(1);
    expect(second).toHaveBeenCalledTimes(1);
  });

  it("a sound that ended by itself is not paused later, and the same sound started again is not paused", () => {
    const first = vi.fn();
    playbackStarted(first);
    playbackEnded(first);
    stopAllPlayback();
    expect(first).not.toHaveBeenCalled();
    playbackStarted(first);
    playbackStarted(first);
    expect(first).not.toHaveBeenCalled();
    stopAllPlayback();
    expect(first).toHaveBeenCalledTimes(1);
  });
});

describe("making a voice (Task W3)", () => {
  it("a name is 1 to 40 characters, has no colon, and is no other voice's in any case", () => {
    expect(nameProblem("", VOICES)).toEqual({ kind: "empty" });
    expect(nameProblem("   ", VOICES)).toEqual({ kind: "empty" });
    expect(nameProblem("Ada", VOICES)).toBeNull();
    // Spaces around it are not part of the name.
    expect(nameProblem("  Ada  ", VOICES)).toBeNull();
    expect(nameProblem("Bob: the builder", VOICES)).toEqual({ kind: "colon" });
    // The full-width colon is refused as the backend refuses it.
    expect(nameProblem("米拉：", VOICES)).toEqual({ kind: "colon" });
    expect(nameProblem("Bob\uFF1Athe builder", VOICES)).toEqual({ kind: "colon" });
    expect(nameProblem("a".repeat(40), VOICES)).toBeNull();
    expect(nameProblem("a".repeat(41), VOICES)).toEqual({ kind: "long", length: 41 });
    // A character is counted as a person counts it: an emoji is one.
    expect(nameProblem("\u{1F600}".repeat(40), VOICES)).toBeNull();
    // Taken in any case, named as the person wrote it the first time.
    expect(nameProblem(" mira ", VOICES)).toEqual({ kind: "taken", name: "Mira" });
    // Renaming a voice: its own name, in another case, is not taken; another voice's is.
    expect(nameProblem("MIRA", VOICES, "voice-mira")).toBeNull();
    expect(nameProblem("tom", VOICES, "voice-mira")).toEqual({ kind: "taken", name: "Tom" });
  });

  it("a name is compared in one Unicode form, so an accent typed apart from its letter is the same name (Task RW3)", () => {
    const jose = [{ ...VOICES[0]!, id: "voice-jose", name: "Jos\u00E9" }];
    expect(nameProblem("Jose\u0301", jose)).toEqual({ kind: "taken", name: "Jos\u00E9" });
    expect(nameProblem("JOSE\u0301", [{ ...jose[0]!, name: "Jose\u0301" }])).toEqual({
      kind: "taken",
      name: "Jose\u0301",
    });
    // Forty letters with their accents typed apart are forty characters once kept.
    expect(nameProblem("e\u0301".repeat(40), VOICES)).toBeNull();
  });

  it("a new voice is tried with the chosen model when it clones, else the default model when it clones, else the first that clones; none when none does", () => {
    const at = (installed: VoiceModels["installed"], modelId: string | null, defaultModelId: string | null = null) =>
      cloningModel({ models: models(installed), modelId, prefs: { ...PREFS, defaultModelId } });
    expect(at([KOKORO, CHATTERBOX, QWEN_READY], QWEN_READY.id)?.id).toBe(QWEN_READY.id);
    expect(at([KOKORO, CHATTERBOX, QWEN_READY], KOKORO.id, QWEN_READY.id)?.id).toBe(QWEN_READY.id);
    expect(at([KOKORO, CHATTERBOX, QWEN_READY], KOKORO.id, KOKORO.id)?.id).toBe(CHATTERBOX.id);
    expect(at([KOKORO, SOPRANO], KOKORO.id)).toBeNull();
    expect(at([], null)).toBeNull();
  });

  it("opens one of its two dialogs at a time: Make a voice, and the person's voices", () => {
    const s = () => useVoice.getState();
    expect(s().makeVoiceOpen).toBe(false);
    expect(s().voicesOpen).toBe(false);
    s().showVoices(true);
    expect(s().voicesOpen).toBe(true);
    s().showMakeVoice(true);
    expect(s().makeVoiceOpen).toBe(true);
    expect(s().voicesOpen).toBe(false);
    s().showVoices(true);
    expect(s().makeVoiceOpen).toBe(false);
    s().showVoices(false);
    expect(s().voicesOpen).toBe(false);
  });

  it("Use this voice picks the voice, and a model that clones when the chosen one cannot use it", async () => {
    saved({ models: models([KOKORO, CHATTERBOX]) });
    vi.mocked(api.voicePrefs).mockResolvedValue({ ...PREFS, defaultModelId: KOKORO.id });
    await useVoice.getState().load();
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    useVoice.getState().chooseOwnVoice("voice-tom");
    expect(useVoice.getState().modelId).toBe(CHATTERBOX.id);
    expect(useVoice.getState().voice).toEqual({ kind: "own", voiceId: "voice-tom" });
    // With a model that clones chosen, only the voice changes.
    useVoice.getState().chooseOwnVoice("voice-mira");
    expect(useVoice.getState().modelId).toBe(CHATTERBOX.id);
    expect(useVoice.getState().voice).toEqual({ kind: "own", voiceId: "voice-mira" });
  });

  it("Use this voice with no model that clones picks the voice and leaves the model, so the composer says why", async () => {
    saved({ models: models([KOKORO]) });
    await useVoice.getState().load();
    useVoice.getState().chooseOwnVoice("voice-tom");
    expect(useVoice.getState().modelId).toBe(KOKORO.id);
    expect(useVoice.getState().voice).toEqual({ kind: "own", voiceId: "voice-tom" });
  });
});

describe("Get models: a repository's page, its download, and adding files (Task W5)", () => {
  const REPO = "ggml-org/chatterbox-turbo-GGUF";
  const OFFLINE: ErrorInfo = {
    code: "network",
    message: "Hugging Face could not be reached.",
    nextStep: "Check your connection. Everything else in the app works offline.",
    details: "dns error",
  };

  it("opening a repository's page shows it in the panel and reads it; what was read stays for the next opening", async () => {
    await useVoice.getState().load();
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    const opened = useVoice.getState().openRepo(REPO);
    expect(useVoice.getState()).toMatchObject({ detail: REPO, detailError: null });
    await opened;
    expect(api.voiceRepo).toHaveBeenCalledWith(REPO);
    expect(useVoice.getState().repos[REPO]).toEqual(repoDetail());
    useVoice.getState().closeRepo();
    expect(useVoice.getState().detail).toBeNull();
    // Opened again: shown at once as it was read, and read again at its latest.
    let give!: (d: ReturnType<typeof repoDetail>) => void;
    vi.mocked(api.voiceRepo).mockReturnValueOnce(new Promise((resolve) => (give = resolve)));
    const again = useVoice.getState().openRepo(REPO);
    expect(useVoice.getState().repos[REPO]).toEqual(repoDetail());
    give(repoDetail({ chosen: 1 }));
    await again;
    expect(useVoice.getState().repos[REPO]?.chosen).toBe(1);
  });

  it("an older read of a repository never takes the place of a newer one", async () => {
    await useVoice.getState().load();
    let slow!: (d: ReturnType<typeof repoDetail>) => void;
    vi.mocked(api.voiceRepo)
      .mockReturnValueOnce(new Promise((resolve) => (slow = resolve)))
      .mockResolvedValueOnce(repoDetail({ chosen: 1 }));
    const first = useVoice.getState().openRepo(REPO);
    await useVoice.getState().refreshRepo(REPO);
    slow(repoDetail({ chosen: 0 }));
    await first;
    expect(useVoice.getState().repos[REPO]?.chosen).toBe(1);
  });

  it("a read that fails is said in the panel, and a page read before stays; opening it again clears what was said", async () => {
    await useVoice.getState().load();
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail()).mockRejectedValueOnce(OFFLINE);
    await useVoice.getState().openRepo(REPO);
    await useVoice.getState().refreshRepo(REPO);
    expect(useVoice.getState().detailError).toEqual(OFFLINE);
    expect(useVoice.getState().repos[REPO]).toEqual(repoDetail());
    // Not on the section's banner: the panel says it.
    expect(useVoice.getState().error).toBeNull();
    vi.mocked(api.voiceRepo).mockResolvedValueOnce(repoDetail());
    const again = useVoice.getState().openRepo(REPO);
    expect(useVoice.getState().detailError).toBeNull();
    await again;
  });

  it("a read for a page no longer shown changes nothing shown", async () => {
    await useVoice.getState().load();
    let late!: (e: unknown) => void;
    vi.mocked(api.voiceRepo).mockReturnValueOnce(new Promise((_, reject) => (late = reject)));
    const first = useVoice.getState().openRepo(REPO);
    useVoice.getState().closeRepo();
    late(OFFLINE);
    await first;
    expect(useVoice.getState()).toMatchObject({ detail: null, detailError: null });
  });

  it("Get models closed, or a model picked, closes the page too", async () => {
    saved({ models: models([KOKORO, QWEN]) });
    await useVoice.getState().load();
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    useVoice.getState().showGetModels(true);
    await useVoice.getState().openRepo(REPO);
    useVoice.getState().showGetModels(false);
    expect(useVoice.getState().detail).toBeNull();
    useVoice.getState().showGetModels(true);
    await useVoice.getState().openRepo(REPO);
    useVoice.getState().pickModel(QWEN.id);
    expect(useVoice.getState()).toMatchObject({ detail: null, getModelsOpen: false });
  });

  it("a repository's download that is done says, on its page, which model it installed, on the pair it downloaded only (Task WW1)", async () => {
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    await useVoice.getState().openRepo(REPO);
    vi.mocked(api.voiceDownloadRepo).mockResolvedValue("voice-group-chatterbox");
    await expect(
      useVoice.getState().downloadRepo(REPO, repoDetail().revision, "chatterbox-turbo-Q4_K_M.gguf", "mmproj-chatterbox-turbo-F16.gguf"),
    ).resolves.toBe("voice-group-chatterbox");
    expect(ipc.listDownloads).toHaveBeenCalled();
    heard.download!(
      download({
        id: "voice-group-chatterbox",
        repo: REPO,
        status: "done",
        voiceModelId: "repo:0123456789abcdef",
        voiceBackbone: "chatterbox-turbo-Q4_K_M.gguf",
        voiceMmproj: "mmproj-chatterbox-turbo-F16.gguf",
      }),
    );
    await flush();
    expect(useVoice.getState().repos[REPO]?.pairs.map((p) => p.installedId)).toEqual(["repo:0123456789abcdef", null]);
    expect(useVoice.getState().doneDownloads).toEqual(["voice-group-chatterbox"]);
    stop();
  });

  it("a model deleted: a page read before no longer says it is installed, and its finished download offers nothing (0.3.0 VP2)", async () => {
    const DOWNLOADED = { ...CHATTERBOX, id: "repo:0123456789abcdef", source: "search" as const };
    saved({ models: models([KOKORO]) });
    await useVoice.getState().load();
    const stop = followVoice();
    await flush();
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    await useVoice.getState().openRepo(REPO);
    const done = download({
      id: "voice-group-chatterbox",
      repo: REPO,
      status: "done",
      voiceModelId: DOWNLOADED.id,
      voiceBackbone: "chatterbox-turbo-Q8_0.gguf",
      voiceMmproj: "mmproj-chatterbox-turbo-F16.gguf",
    });
    useDownloads.setState({ groups: [done] });
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO, DOWNLOADED]));
    heard.download!(done);
    await flush();
    expect(useVoice.getState().repos[REPO]?.pairs.map((p) => p.installedId)).toEqual([null, DOWNLOADED.id]);
    expect(useVoice.getState().doneDownloads).toEqual(["voice-group-chatterbox"]);
    vi.mocked(api.voiceModelDelete).mockResolvedValue(undefined);
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await useVoice.getState().deleteModel(DOWNLOADED.id);
    expect(useVoice.getState().repos[REPO]?.pairs.map((p) => p.installedId)).toEqual([null, null]);
    expect(useVoice.getState().doneDownloads).toEqual([]);
    stop();
  });

  it("a model gone from the models list as they are read again (deleted elsewhere) is forgotten the same way (0.3.0 VP2)", async () => {
    const DOWNLOADED = { ...CHATTERBOX, id: "repo:0123456789abcdef", source: "search" as const };
    saved({ models: models([KOKORO, DOWNLOADED]) });
    await useVoice.getState().load();
    const detail = repoDetail();
    vi.mocked(api.voiceRepo).mockResolvedValue({ ...detail, pairs: detail.pairs.map((p, i) => (i === 0 ? { ...p, installedId: DOWNLOADED.id } : p)) });
    await useVoice.getState().openRepo(REPO);
    vi.mocked(api.voiceModels).mockResolvedValue(models([KOKORO]));
    await useVoice.getState().refreshModels();
    expect(useVoice.getState().repos[REPO]?.pairs.map((p) => p.installedId)).toEqual([null, null]);
  });

  it("opens and closes Add a model file", () => {
    expect(useVoice.getState().addFilesOpen).toBe(false);
    useVoice.getState().showAddFiles(true);
    expect(useVoice.getState().addFilesOpen).toBe(true);
    useVoice.getState().showAddFiles(false);
    expect(useVoice.getState().addFilesOpen).toBe(false);
  });
});
