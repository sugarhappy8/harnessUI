// Studio Remix's store: the first project, what a shot sends, its confirmation, the clip
// selected, and what becomes of a shot that ends without a result.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MODELS, RUN } from "../components/studio/fixtures/models";
import type {
  Estimate,
  MediaModel,
  RefItem,
  RefRole,
  RemixClip,
  RemixIngredient,
  RemixIngredientKind,
  RemixProjectFull,
  Run,
  StudioEndpoint,
} from "../components/studio/types";

vi.mock("../lib/ipc", () => ({ isTauri: () => true, listDownloads: vi.fn().mockResolvedValue([]) }));
vi.mock("../components/studio/api");

const api = await import("../components/studio/api");
const { bibleChanged, clipText, matchingRemixModels, mentionLeftBehind, useRemix } = await import("./remix");
const { useStudio } = await import("./studio");
type Choice = import("./remix").RemixModelChoice;

const INITIAL = useRemix.getState();
const INITIAL_STUDIO = useStudio.getState();

function clip(id: string, position: number): RemixClip {
  return { id, projectId: "p1", position, runId: null, outputId: `out-${id}`, label: id, trimStartMs: 0, trimEndMs: null, muted: false, notes: "", createdAt: 1 };
}

function ingredient(name: string, kind: RemixIngredientKind): RemixIngredient {
  return { id: name, projectId: "p1", kind, role: "character", name, refSha256: `sha-${name}`, mime: `${kind}/x`, outputId: null, createdAt: 1 };
}

function project(patch: Partial<RemixProjectFull> = {}): RemixProjectFull {
  return {
    project: { id: "p1", name: "Film", visualBible: "", aspectRatio: "16:9", createdAt: 1, updatedAt: 1 },
    ingredients: [],
    clips: [],
    ...patch,
  };
}

/** A choice whose model takes `roles`, each at most as many as given. */
function choice(roles: Partial<Record<RefRole, number>>): Choice {
  const base = MODELS.find((m) => m.id === "google/veo-3.1")!;
  const images = base.params.find((p) => p.kind.type === "images")!;
  const model: MediaModel = {
    ...base,
    params: Object.entries(roles).map(([role, max]) => ({
      ...images,
      key: role,
      kind: { type: "images" as const, min: 0, max, role: role as RefRole },
    })),
  };
  return { key: "k", label: "Veo", target: { endpoint: 1 }, model, place: "cloud", providerName: "OpenRouter", supportsRole: true, hasNativeAudio: false, score: 1 };
}

const frame = (sha256: string): RefItem => ({ sha256, mime: "image/png", sizeBytes: 1, role: null });
const run = (patch: Partial<Run> = {}): Run => ({ ...RUN, id: "r1", kind: "video", status: "queued", outputs: [], ...patch });

/** The active project `p1` with `full` in it, and `state`. */
function given(full: Partial<RemixProjectFull>, state: Partial<ReturnType<typeof useRemix.getState>> = {}) {
  useRemix.setState({ projects: [project(full)], activeProjectId: "p1", loaded: true, prompt: "a river", ...state });
}

const sent = () => vi.mocked(api.studioStart).mock.calls[0]?.[0].refs;

beforeEach(() => {
  vi.resetAllMocks();
  useRemix.setState(INITIAL, true);
  useStudio.setState(INITIAL_STUDIO, true);
  vi.mocked(api.studioStart).mockResolvedValue(run());
});

describe("the first project", () => {
  it("is made once, and leaves the shot being written as it is", async () => {
    vi.mocked(api.studioRemixListProjects).mockResolvedValue([]);
    vi.mocked(api.studioRemixCreateProject).mockResolvedValue(project());
    useRemix.setState({ prompt: "a river", startFrame: frame("s"), camera: "orbit" });
    const { ensureActiveProject } = useRemix.getState();
    const [a, b] = await Promise.all([ensureActiveProject(), ensureActiveProject()]);
    expect(a).toBe(b);
    expect(api.studioRemixCreateProject).toHaveBeenCalledTimes(1);
    expect(useRemix.getState()).toMatchObject({ activeProjectId: "p1", prompt: "a river", camera: "orbit", startFrame: { sha256: "s" } });
  });
});

describe("the models offered", () => {
  it("leaves out an endpoint without a key, and Auto models", () => {
    const veo = MODELS.find((m) => m.id === "google/veo-3.1")!;
    const endpoint = (hasKey: boolean): StudioEndpoint => ({
      providerId: 1,
      name: "OpenRouter",
      company: "openrouter",
      host: "openrouter.ai",
      cloud: true,
      hasKey,
      fetchedAt: 1,
      models: [veo, { ...veo, id: "openrouter/auto", displayName: "Auto" }],
    });
    expect(matchingRemixModels("frames", null, [endpoint(false)])).toEqual([]);
    expect(matchingRemixModels("frames", null, [endpoint(true)]).map((c) => c.model.id)).toEqual(["google/veo-3.1"]);
  });
});

describe("what a shot sends", () => {
  it("the active clip is the motion video, and the active sound the driving audio, without a slot set", async () => {
    given({ ingredients: [ingredient("dance", "video")] }, { mode: "motion", activeIngredientIds: ["dance"] });
    await useRemix.getState().generateShot(choice({ controlVideo: 1 }));
    expect(sent()).toEqual([{ sha256: "sha-dance", role: "controlVideo" }]);

    vi.mocked(api.studioStart).mockClear();
    given({ ingredients: [ingredient("voice", "audio")] }, { mode: "sound", activeIngredientIds: ["voice"] });
    await useRemix.getState().generateShot(choice({ drivingAudio: 1 }));
    expect(sent()).toEqual([{ sha256: "sha-voice", role: "drivingAudio" }]);
  });

  it("a clip both active and in the slot goes once", async () => {
    given(
      { ingredients: [ingredient("dance", "video")] },
      { mode: "motion", activeIngredientIds: ["dance"], motionVideo: frame("sha-dance") },
    );
    await useRemix.getState().generateShot(choice({ controlVideo: 1 }));
    expect(sent()).toEqual([{ sha256: "sha-dance", role: "controlVideo" }]);
  });

  it("is refused, naming it, when more is active than the model takes", async () => {
    given(
      { ingredients: [ingredient("Maya", "image"), ingredient("Street", "image")] },
      { mode: "ingredients", activeIngredientIds: ["Maya", "Street"] },
    );
    await expect(useRemix.getState().generateShot(choice({ startFrame: 1 }))).rejects.toMatchObject({
      message: "This model takes 1 start frame. There is no room for @Street.",
    });
    expect(api.studioStart).not.toHaveBeenCalled();
  });

  it("is refused, naming it, when the model cannot use something in it", async () => {
    given({}, { mode: "frames", startFrame: frame("s"), endFrame: frame("e") });
    await expect(useRemix.getState().generateShot(choice({ startFrame: 1 }))).rejects.toMatchObject({
      message: "Veo cannot use End frame in this shot.",
    });
    expect(api.studioStart).not.toHaveBeenCalled();
    await useRemix.getState().generateShot(choice({ startFrame: 1, endFrame: 1 }));
    expect(sent()?.map((r) => r.role)).toEqual(["startFrame", "endFrame"]);
  });
});

describe("an asset that is finished", () => {
  const tracked = { r1: { projectId: "p1", addAs: "ingredient" as const, label: "Maya", added: false } };
  const finish = async (mode: "image" | "ingredients") => {
    given({}, { mode, trackedRuns: tracked });
    vi.mocked(api.studioRefFromOutput).mockResolvedValue(frame("sha-Maya"));
    vi.mocked(api.studioRemixAddIngredient).mockResolvedValue(ingredient("Maya", "image"));
    await useRemix.getState().syncCompletedRuns({ r1: run({ kind: "image", status: "done", outputs: RUN.outputs }) });
    expect(useRemix.getState().projects[0]?.ingredients.map((i) => i.id)).toEqual(["Maya"]);
  };

  it("does not keep a model that takes no picture from making the next one", async () => {
    await finish("image");
    await useRemix.getState().generateShot(choice({}));
    expect(sent()).toEqual([]);
    // Put in the shot by the user, it is refused rather than left out unsaid.
    useRemix.getState().toggleIngredientActive("Maya");
    await expect(useRemix.getState().generateShot(choice({}))).rejects.toMatchObject({
      message: "Veo cannot use @Maya in this shot.",
    });
  });

  it("joins the video shot written after it", async () => {
    await finish("image");
    expect(useRemix.getState().activeIngredientIds).toEqual([]);
    useRemix.getState().setMode("ingredients");
    expect(useRemix.getState().activeIngredientIds).toEqual(["Maya"]);
    // Once only: taken out by the user, it stays out.
    useRemix.getState().toggleIngredientActive("Maya");
    useRemix.getState().setMode("image");
    useRemix.getState().setMode("ingredients");
    expect(useRemix.getState().activeIngredientIds).toEqual([]);
  });

  it("joins the video shot being written", async () => {
    await finish("ingredients");
    expect(useRemix.getState().activeIngredientIds).toEqual(["Maya"]);
  });
});

describe("a shot that needs confirming", () => {
  const estimate = { usd: 2, reasons: ["video"], confirmAtUsd: 1, confirmToken: "tok" } as unknown as Estimate;

  beforeEach(() => {
    vi.mocked(api.studioStart).mockRejectedValueOnce({ code: "studio_needs_confirmation", message: "Confirm", nextStep: "", details: "" });
    vi.mocked(api.studioEstimate).mockResolvedValue(estimate);
    given({});
  });

  it("is sent with the estimate's token once confirmed, and followed", async () => {
    const pressed = useRemix.getState().generateShot(choice({}));
    await vi.waitFor(() => expect(useRemix.getState().confirming?.estimate).toBe(estimate));
    const asked = useRemix.getState().confirming!.request;
    useRemix.getState().answerConfirm({ dontAskVideos: false });
    await expect(pressed).resolves.toMatchObject({ id: "r1" });
    expect(api.studioStart).toHaveBeenLastCalledWith(asked, true, "tok");
    expect(api.studioSetPrefs).not.toHaveBeenCalled();
    expect(useRemix.getState()).toMatchObject({ confirming: null, trackedRuns: { r1: { projectId: "p1", addAs: "clip" } } });
  });

  it("is not sent when it is cancelled", async () => {
    const pressed = useRemix.getState().generateShot(choice({}));
    await vi.waitFor(() => expect(useRemix.getState().confirming).not.toBeNull());
    useRemix.getState().answerConfirm(null);
    await expect(pressed).resolves.toBeNull();
    expect(api.studioStart).toHaveBeenCalledTimes(1);
    expect(useRemix.getState()).toMatchObject({ confirming: null, trackedRuns: {} });
  });
});

describe("the clip selected", () => {
  it("stays selected when a clip beside it is moved or removed", async () => {
    const clips = [clip("a", 0), clip("b", 1), clip("c", 2)];
    given({ clips }, { activeClipIndex: 1 });
    vi.mocked(api.studioRemixReorderClips).mockResolvedValue([clips[1]!, clips[0]!, clips[2]!]);
    await useRemix.getState().reorderClips("p1", ["b", "a", "c"]);
    expect(useRemix.getState().activeClipIndex).toBe(0);

    given({ clips }, { activeClipIndex: 1 });
    await useRemix.getState().removeClip("a");
    expect(useRemix.getState().activeClipIndex).toBe(0);
    // The selected one removed: the clip now in its place, else the last.
    await useRemix.getState().removeClip("b");
    expect(useRemix.getState().activeClipIndex).toBe(0);
  });
});

describe("a shot that ends without a result", () => {
  const tracked = { r1: { projectId: "p1", addAs: "clip" as const, label: "Neon chase", added: false } };

  it("says why once, until dismissed, and is still added if its result comes after all", async () => {
    given({}, { trackedRuns: tracked });
    const failed = run({ status: "failed", error: { code: "oom", message: "Out of memory.", nextStep: "Pick a smaller size.", details: "", charged: null, requestId: null, company: "local", stage: null } });
    await useRemix.getState().syncCompletedRuns({ r1: failed });
    expect(useRemix.getState().trackedRuns.r1?.error).toMatchObject({
      message: "“Neon chase” was not made. Out of memory.",
      nextStep: "Pick a smaller size.",
    });
    useRemix.getState().dismissRunError("r1");
    await useRemix.getState().syncCompletedRuns({ r1: failed });
    expect(useRemix.getState().trackedRuns.r1?.error).toBeNull();

    vi.mocked(api.studioRemixAddClip).mockResolvedValue(clip("new", 0));
    await useRemix.getState().syncCompletedRuns({ r1: run({ status: "done", outputs: RUN.outputs }) });
    expect(useRemix.getState().trackedRuns.r1).toMatchObject({ added: true, error: null });
  });

  it("one the user cancelled says nothing", async () => {
    given({}, { trackedRuns: tracked });
    await useRemix.getState().syncCompletedRuns({ r1: run({ status: "cancelled" }) });
    expect(useRemix.getState().trackedRuns.r1).toEqual(tracked.r1);
  });

  it("a finished one that could not be added says so", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    given({}, { trackedRuns: tracked });
    vi.mocked(api.studioRemixAddClip).mockRejectedValue(new Error("DB busy"));
    await useRemix.getState().syncCompletedRuns({ r1: run({ status: "done", outputs: RUN.outputs }) });
    expect(useRemix.getState().trackedRuns.r1).toMatchObject({
      failed: true,
      error: { message: "“Neon chase” is finished, but could not be added to this project." },
    });
  });
});

describe("clipText", () => {
  it("never cuts an emoji in half", async () => {
    expect(clipText(`${"a".repeat(47)}🌊!`, 48)).toBe(`${"a".repeat(47)}🌊`);
    vi.mocked(api.studioRemixAddClip).mockResolvedValue(clip("new", 0));
    given({});
    await useRemix.getState().addStudioOutputToRemix(
      run({ prompt: `${"a".repeat(47)}🌊 waves` }),
      { ...RUN.outputs[0]!, mime: "video/mp4" },
    );
    const label = vi.mocked(api.studioRemixAddClip).mock.calls[0]?.[0].label;
    expect(JSON.stringify(label)).not.toMatch(/\\ud/);
  });
});

// [1.1.0 V8] Rename, Clear and the visual bible's draft.

describe("a renamed ingredient the prompt still names", () => {
  it.each([
    ["@Maya walks", "Maya", ["Mia"], true],
    ["Ask @Maya, then leave @Maya alone", "Maya", ["Mia"], true],
    ["@Maya's hat", "Maya", ["Mia"], true],
    // Another ingredient is still called that.
    ["@Maya walks", "Maya", ["Mia", "Maya"], false],
    // Another word, and a longer name that is there.
    ["@Mayan ruins", "Maya", ["Mia"], false],
    ["@Neon Alley at night", "Neon", ["Pink", "Neon Alley"], false],
    // The new name only starts like the old one, unless it is what is written.
    ["@Maya walks", "Maya", ["Maya Chen"], true],
    ["@Maya Chen walks", "Maya", ["Maya Chen"], false],
    ["Maya walks", "Maya", ["Mia"], false],
    // Told apart by case, as the composer adds them.
    ["@maya walks", "Maya", ["Mia"], false],
  ])("%j, after %s was renamed (names now %j): %s", (prompt, old, names, left) => {
    expect(mentionLeftBehind(prompt as string, old as string, names as string[])).toBe(left);
  });
});

describe("Clear", () => {
  const cast = [ingredient("walk", "video"), ingredient("voice", "audio"), ingredient("maya", "image")];

  it("takes every ingredient out, also out of the slot that activating filled", () => {
    given(
      { ingredients: cast },
      {
        activeIngredientIds: ["walk", "voice", "maya"],
        joinVideoShotIds: ["maya"],
        motionVideo: frame("sha-walk"),
        drivingAudio: frame("sha-voice"),
        startFrame: frame("sha-maya"),
        endFrame: frame("uploaded-end"),
      },
    );
    useRemix.getState().clearActiveIngredients();
    const s = useRemix.getState();
    expect(s.activeIngredientIds).toEqual([]);
    expect(s.joinVideoShotIds).toEqual([]);
    expect(s.motionVideo).toBeNull();
    expect(s.drivingAudio).toBeNull();
    // Frames are put there by hand, not by activating an ingredient: they stay.
    expect(s.startFrame?.sha256).toBe("sha-maya");
    expect(s.endFrame?.sha256).toBe("uploaded-end");
  });

  it("leaves a file the person put in a slot themselves", () => {
    given({ ingredients: cast }, { activeIngredientIds: ["maya"], motionVideo: frame("uploaded"), drivingAudio: frame("other") });
    useRemix.getState().clearActiveIngredients();
    expect(useRemix.getState().motionVideo?.sha256).toBe("uploaded");
    expect(useRemix.getState().drivingAudio?.sha256).toBe("other");
  });
});

describe("the visual bible written and not saved", () => {
  const saved = (visualBible: string) => ({ ...project().project, visualBible });
  const drafts = () => useRemix.getState().bibleDrafts;

  it("counts as changed only when saving it would change something", () => {
    expect(bibleChanged(saved("rain"), undefined)).toBe(false);
    expect(bibleChanged(saved("rain"), "rain")).toBe(false);
    // The backend trims what it saves.
    expect(bibleChanged(saved("rain"), "  rain \n")).toBe(false);
    expect(bibleChanged(saved("rain"), "rain and fog")).toBe(true);
    expect(bibleChanged(saved("rain"), "")).toBe(true);
    expect(bibleChanged(undefined, "rain")).toBe(false);
  });

  it("is let go once saved, unless more was typed while it saved", async () => {
    given({});
    useRemix.getState().setBibleDraft("p1", "rain");
    let done!: (p: ReturnType<typeof saved>) => void;
    vi.mocked(api.studioRemixUpdateProject).mockImplementation(() => new Promise((r) => (done = r)));
    const saving = useRemix.getState().saveBible("p1");
    useRemix.getState().setBibleDraft("p1", "rain and fog");
    done(saved("rain"));
    await saving;
    expect(api.studioRemixUpdateProject).toHaveBeenCalledWith("p1", { visualBible: "rain" });
    expect(drafts().p1).toBe("rain and fog");

    vi.mocked(api.studioRemixUpdateProject).mockResolvedValue(saved("rain and fog"));
    await useRemix.getState().saveBible("p1");
    expect(drafts().p1).toBeUndefined();
    expect(useRemix.getState().projects[0]?.project.visualBible).toBe("rain and fog");
  });

  it("stays when the save fails", async () => {
    given({});
    useRemix.getState().setBibleDraft("p1", "rain");
    vi.mocked(api.studioRemixUpdateProject).mockRejectedValue(new Error("disk full"));
    await expect(useRemix.getState().saveBible("p1")).rejects.toThrow("disk full");
    expect(drafts().p1).toBe("rain");
  });

  it("goes when it is let go, and with a deleted project", async () => {
    given({});
    useRemix.getState().setBibleDraft("p1", "rain");
    useRemix.getState().setBibleDraft("p2", "fog");
    useRemix.getState().dropBibleDraft("p1");
    expect(drafts()).toEqual({ p2: "fog" });
    vi.mocked(api.studioRemixDeleteProject).mockResolvedValue(undefined);
    await useRemix.getState().deleteProject("p2");
    expect(drafts()).toEqual({});
  });
});
