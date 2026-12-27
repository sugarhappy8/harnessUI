import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { Tooltip } from "radix-ui";
import { useApp } from "../../../store/app";
import { draftOf, useDrafts } from "../../../store/drafts";
import {
  buildRemixPlanPrompt,
  composeRemixPrompt,
  matchingRemixModels,
  useRemix,
} from "../../../store/remix";
import { useStudio } from "../../../store/studio";
import { LOCAL } from "../fixtures/models";
import type { InstalledLocal, MediaModel, RemixProjectFull, Run } from "../types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn().mockResolvedValue([]),
  onDownloadProgress: vi.fn().mockResolvedValue(() => undefined),
  hubTokenStatus: vi.fn().mockResolvedValue({ saved: false, account: null }),
}));
vi.mock("../../../lib/ipc", () => ipc);
vi.mock("../api");

const api = await import("../api");
const { RemixView } = await import("./RemixView");

const INITIAL_STUDIO = useStudio.getState();
const INITIAL_REMIX = useRemix.getState();

function makeVideoModel(id: string, displayName: string, roles: ("reference" | "startFrame" | "endFrame" | "controlVideo" | "drivingAudio" | "refVideo" | "refAudio")[]): MediaModel {
  return {
    id,
    displayName,
    family: id,
    kind: "video",
    acceptsImages: roles.length > 0,
    params: roles.map((role) => ({
      key: role,
      canonical: role === "startFrame" ? "startFrame" : role === "endFrame" ? "endFrame" : role === "reference" ? "references" : null,
      label: role,
      help: null,
      layer: "simple",
      kind: { type: "images", min: 0, max: 3, role },
      companyDefault: null,
      initial: null,
      affectsPrice: false,
      requires: null,
    })),
    price: { unit: "free", low: 0, high: 0 },
    priceKnown: true,
    priceFetchedAt: null,
    companies: [],
    notes: [],
    usable: null,
    created: null,
  };
}

function makeProject(patch: Partial<RemixProjectFull> = {}): RemixProjectFull {
  return {
    project: {
      id: "proj-1",
      name: "Cyber Noir Short",
      visualBible: "35mm anamorphic rain, teal & amber neon",
      aspectRatio: "16:9",
      createdAt: 1000,
      updatedAt: 2000,
    },
    ingredients: [
      {
        id: "ing-1",
        projectId: "proj-1",
        kind: "image",
        role: "character",
        name: "Maya",
        refSha256: "a".repeat(64),
        mime: "image/png",
        outputId: null,
        createdAt: 1100,
      },
    ],
    clips: [
      {
        id: "clip-1",
        projectId: "proj-1",
        position: 0,
        runId: "run-1",
        outputId: "out-1",
        label: "Opening alley",
        trimStartMs: 0,
        trimEndMs: 4200,
        muted: false,
        notes: "Wide establishing shot",
        createdAt: 1200,
      },
    ],
    ...patch,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(INITIAL_STUDIO, true);
  useRemix.setState(INITIAL_REMIX, true);
  useDrafts.setState({ byChat: {} });
  vi.mocked(api.studioOutputBytes).mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(api.studioRefBytes).mockResolvedValue(new ArrayBuffer(8));
});

afterEach(cleanup);

describe("Remix helpers", () => {
  it("composeRemixPrompt combines prompt, camera/framing/sound cues, and visual bible", () => {
    const out = composeRemixPrompt({
      prompt: "@Maya turns toward the neon sign",
      visualBible: "35mm anamorphic rain",
      includeBible: true,
      camera: "dolly-in",
      framing: "closeup",
      sound: "ambient",
    });
    expect(out).toContain("@Maya turns toward the neon sign");
    expect(out).toContain("tight cinematic close-up");
    expect(out).toContain("smooth slow dolly in camera move");
    expect(out).toContain("immersive realistic ambient environmental sound");
    expect(out).toContain("Visual style: 35mm anamorphic rain");

    const withoutBible = composeRemixPrompt({
      prompt: "Rain falls",
      visualBible: "35mm anamorphic rain",
      includeBible: false,
      camera: null,
      framing: null,
      sound: null,
    });
    expect(withoutBible).toBe("Rain falls");
  });

  it("matchingRemixModels ranks omni-ref, motion-remix, and sound-to-video models by Flow mode", () => {
    const omni = makeVideoModel("minimax-h3-ref2va-q4", "MiniMax H3 Omni", ["reference", "refVideo", "refAudio"]);
    const vace = makeVideoModel("wan21-vace-14b-q4", "Wan 2.1 VACE 14B", ["controlVideo"]);
    const s2v = makeVideoModel("wan22-s2v-14b-q4", "Wan 2.2 S2V 14B", ["drivingAudio", "startFrame"]);
    const baseInstalled = LOCAL.installed[0]!;
    const installed: InstalledLocal[] = [omni, vace, s2v].map((m) => ({
      ...baseInstalled,
      id: m.id,
      name: m.displayName,
      kind: "video",
      needsSetup: false,
      model: m,
    }));
    const local = { ...LOCAL, installed };

    expect(matchingRemixModels("ingredients", local, [])[0]?.model.id).toBe("minimax-h3-ref2va-q4");
    expect(matchingRemixModels("motion", local, [])[0]?.model.id).toBe("wan21-vace-14b-q4");
    expect(matchingRemixModels("sound", local, [])[0]?.model.id).toBe("wan22-s2v-14b-q4");
  });

  it("buildRemixPlanPrompt summarizes project visual bible, ingredients, and timeline", () => {
    const brief = buildRemixPlanPrompt(makeProject());
    expect(brief).toContain("Cyber Noir Short");
    expect(brief).toContain("35mm anamorphic rain");
    expect(brief).toContain("@Maya (character, image)");
    expect(brief).toContain("1. Opening alley");
  });
});

describe("RemixView workbench", () => {
  it("loads project, toggles ingredients into prompt, toggles Flow modes & director pills, and hands off Plan in Chat", async () => {
    const proj = makeProject();
    vi.mocked(api.studioRemixListProjects).mockResolvedValue([proj]);

    render(
      <Tooltip.Provider>
        <RemixView />
      </Tooltip.Provider>,
    );

    await waitFor(() => {
      expect(screen.getByText("@Maya")).toBeTruthy();
    });
    expect(screen.getByText("Opening alley")).toBeTruthy();

    // Clicking an ingredient activates it and appends @Maya to the prompt.
    fireEvent.click(screen.getByRole("button", { name: /@Maya/i }));
    const promptBox = screen.getByRole("textbox", { name: "Shot prompt" }) as HTMLTextAreaElement;
    expect(promptBox.value).toContain("@Maya");

    // Switching to Frames mode shows Start frame and End frame slots.
    const modeGroup = screen.getByRole("group", { name: "Flow mode" });
    fireEvent.click(within(modeGroup).getByRole("button", { name: "Frames" }));
    expect(screen.getByRole("button", { name: "Start frame" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "End frame" })).toBeTruthy();

    // Selecting a Camera pill updates store state.
    fireEvent.click(screen.getByRole("button", { name: "Dolly In" }));
    expect(useRemix.getState().camera).toBe("dolly-in");

    // Clicking "Plan in Chat" fills the Chat draft and navigates to Chat view.
    fireEvent.click(screen.getByRole("button", { name: "Plan in Chat" }));
    expect(useStudio.getState().view).toBe("chat");
    expect(draftOf(useApp.getState().activeChatId).text).toContain("Cyber Noir Short");
  });

  it("auto-attaches completed tracked Remix runs onto the project timeline", async () => {
    const proj = makeProject({ clips: [] });
    useRemix.setState({
      projects: [proj],
      activeProjectId: proj.project.id,
      loaded: true,
      trackedRuns: {
        "run-new": {
          projectId: proj.project.id,
          addAs: "clip",
          label: "Neon chase",
          added: false,
        },
      },
    });
    vi.mocked(api.studioRemixAddClip).mockResolvedValue({
      id: "clip-new",
      projectId: proj.project.id,
      position: 0,
      runId: "run-new",
      outputId: "out-new",
      label: "Neon chase",
      trimStartMs: 0,
      trimEndMs: null,
      muted: false,
      notes: "Neon chase prompt",
      createdAt: 3000,
    });

    const finishedRun: Run = {
      id: "run-new",
      seq: 2,
      kind: "video",
      runsOn: "local",
      providerId: null,
      providerName: "This computer",
      providerHost: "",
      upstream: null,
      model: "minimax-h3-ref2va-q4",
      modelLabel: "MiniMax H3 Omni",
      prompt: "Neon chase prompt",
      params: {},
      extra: {},
      routing: null,
      refs: [],
      status: "done",
      watching: false,
      stale: false,
      remoteId: null,
      progress: 1,
      estimateUsd: null,
      costUsd: null,
      error: null,
      createdAt: 2500,
      startedAt: 2600,
      finishedAt: 3000,
      outputs: [
        {
          id: "out-new",
          runId: "run-new",
          idx: 0,
          mime: "video/webm",
          sizeBytes: 12345,
          width: 1280,
          height: 720,
          durationMs: 5000,
          seed: 42,
          starred: false,
          hasThumb: false,
          path: "/tmp/out.webm",
        },
      ],
      queuePosition: null,
      eta: null,
      local: null,
    };

    await act(async () => {
      await useRemix.getState().syncCompletedRuns({ "run-new": finishedRun });
    });

    expect(api.studioRemixAddClip).toHaveBeenCalledWith(
      expect.objectContaining({
        projectId: "proj-1",
        runId: "run-new",
        outputId: "out-new",
        label: "Neon chase",
      }),
    );
    expect(useRemix.getState().projects[0]?.clips.map((c) => c.id)).toEqual(["clip-new"]);
  });

  it("reverts added: false when auto-attach fails in syncCompletedRuns so completed clip is not silently abandoned (FE-H08)", async () => {
    const proj = makeProject({ clips: [] });
    useRemix.setState({
      projects: [proj],
      activeProjectId: proj.project.id,
      loaded: true,
      trackedRuns: {
        "run-err": {
          projectId: proj.project.id,
          addAs: "clip",
          label: "Retry shot",
          added: false,
        },
      },
    });
    vi.mocked(api.studioRemixAddClip).mockRejectedValueOnce(new Error("DB busy"));
    const warnSpy = vi.spyOn(console, "warn").mockImplementation(() => undefined);

    const finishedRun: Run = {
      id: "run-err",
      seq: 3,
      kind: "video",
      runsOn: "local",
      providerId: null,
      providerName: "This computer",
      providerHost: "",
      upstream: null,
      model: "minimax-h3-ref2va-q4",
      modelLabel: "MiniMax H3 Omni",
      prompt: "Retry prompt",
      params: {},
      extra: {},
      routing: null,
      refs: [],
      status: "done",
      watching: false,
      stale: false,
      remoteId: null,
      progress: 1,
      estimateUsd: null,
      costUsd: null,
      error: null,
      createdAt: 2500,
      startedAt: 2600,
      finishedAt: 3000,
      outputs: [
        {
          id: "out-err",
          runId: "run-err",
          idx: 0,
          mime: "video/webm",
          sizeBytes: 100,
          width: 1280,
          height: 720,
          durationMs: 3000,
          seed: 1,
          starred: false,
          hasThumb: false,
          path: "/tmp/err.webm",
        },
      ],
      queuePosition: null,
      eta: null,
      local: null,
    };

    try {
      await act(async () => {
        await useRemix.getState().syncCompletedRuns({ "run-err": finishedRun });
      });
      expect(useRemix.getState().trackedRuns["run-err"]?.added).toBe(false);
    } finally {
      warnSpy.mockRestore();
    }
  });

  it("does not treat blocked or interrupted runs as generating in RemixView (TAIL-07)", async () => {
    const proj = makeProject();
    vi.mocked(api.studioRemixListProjects).mockResolvedValue([proj]);
    const mkRun = (id: string, status: "blocked" | "interrupted"): Run => ({
      id,
      seq: 1,
      kind: "video",
      runsOn: "local",
      providerId: null,
      providerName: "This computer",
      providerHost: "",
      upstream: null,
      model: "m",
      modelLabel: "M",
      prompt: "p",
      params: {},
      extra: {},
      routing: null,
      refs: [],
      status,
      watching: false,
      stale: false,
      remoteId: null,
      progress: 0,
      estimateUsd: null,
      costUsd: null,
      error: null,
      createdAt: 1,
      startedAt: null,
      finishedAt: 2,
      outputs: [],
      queuePosition: null,
      eta: null,
      local: null,
    });
    useStudio.setState({
      live: {
        "r-blk": mkRun("r-blk", "blocked"),
        "r-int": mkRun("r-int", "interrupted"),
      },
    });
    useRemix.setState({
      projects: [proj],
      activeProjectId: proj.project.id,
      loaded: true,
      trackedRuns: {
        "r-blk": { projectId: proj.project.id, addAs: "clip", label: "B", added: false },
        "r-int": { projectId: proj.project.id, addAs: "clip", label: "I", added: false },
      },
    });
    render(
      <Tooltip.Provider>
        <RemixView />
      </Tooltip.Provider>,
    );
    await waitFor(() => expect(screen.getByText("@Maya")).toBeTruthy());
    expect(screen.queryByText(/Generating \d+ shot/)).toBeNull();
  });

  it("OutputPreview does not fetch full video bytes when thumbnail succeeds, and falls back on thumb error (TAIL-01)", async () => {
    const { OutputPreview } = await import("./GalleryPickerDialog");
    vi.mocked(api.studioOutputBytes).mockResolvedValue(new ArrayBuffer(8));
    render(<OutputPreview outputId="vid-1" hasThumb mime="video/webm" alt="Clip" />);
    await waitFor(() => expect(api.studioOutputBytes).toHaveBeenCalledWith("vid-1", true));
    expect(api.studioOutputBytes).not.toHaveBeenCalledWith("vid-1", false);

    cleanup();
    vi.mocked(api.studioOutputBytes).mockClear();
    vi.mocked(api.studioOutputBytes)
      .mockRejectedValueOnce(new Error("no thumb"))
      .mockResolvedValueOnce(new ArrayBuffer(16));
    render(<OutputPreview outputId="vid-2" hasThumb mime="video/webm" alt="Clip 2" />);
    await waitFor(() => expect(api.studioOutputBytes).toHaveBeenCalledWith("vid-2", true));
    await waitFor(() => expect(api.studioOutputBytes).toHaveBeenCalledWith("vid-2", false));
  });

  it("ScenePlayer clamps out-of-bounds activeClipIndex and preserves currentTime on Pause (TAIL-03, TAIL-06)", async () => {
    const { ScenePlayer } = await import("./ScenePlayer");
    const origPlay = HTMLMediaElement.prototype.play;
    const origPause = HTMLMediaElement.prototype.pause;
    HTMLMediaElement.prototype.play = vi.fn(() => Promise.resolve());
    HTMLMediaElement.prototype.pause = vi.fn();

    try {
      const clip = makeProject().clips[0]!;
      useRemix.setState({ activeClipIndex: 5 });
      const { container } = render(
        <Tooltip.Provider>
          <ScenePlayer clips={[clip]} onAddFromGallery={vi.fn()} onNotice={vi.fn()} onError={vi.fn()} />
        </Tooltip.Provider>,
      );
      expect(screen.getByText(/Shot 1 of 1/)).toBeTruthy();

      const video = await waitFor(() => {
        const el = container.querySelector("video");
        if (!el) throw new Error("video not mounted yet");
        return el;
      });
      Object.defineProperty(video, "readyState", { value: 2, configurable: true });
      video.currentTime = 2.5;
      fireEvent.click(screen.getByRole("button", { name: "Play scene" }));
      fireEvent.click(screen.getByRole("button", { name: "Pause scene" }));
      expect(video.currentTime).toBe(2.5);
    } finally {
      HTMLMediaElement.prototype.play = origPlay;
      HTMLMediaElement.prototype.pause = origPause;
    }
  });

  it("captureLastFrameFromOutput rejects and revokes object URL when seek errors (FE-H11)", async () => {
    const { captureLastFrameFromOutput } = await import("./ScenePlayer");
    const origCreate = document.createElement.bind(document);
    const revokeSpy = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const createObjSpy = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:fake-video");

    const mockVideo: {
      muted: boolean;
      playsInline: boolean;
      preload: string;
      duration: number;
      onloadeddata: (() => void) | null;
      onseeked: (() => void) | null;
      onerror: (() => void) | null;
    } = {
      muted: true,
      playsInline: true,
      preload: "auto",
      duration: 5,
      onloadeddata: null,
      onseeked: null,
      onerror: null,
    };
    Object.defineProperty(mockVideo, "readyState", { value: 1, configurable: true });
    Object.defineProperty(mockVideo, "src", {
      set(val: string) {
        if (val) queueMicrotask(() => mockVideo.onloadeddata?.());
      },
    });
    Object.defineProperty(mockVideo, "currentTime", {
      set() {
        queueMicrotask(() => mockVideo.onerror?.());
      },
      get() {
        return 0;
      },
    });

    const createSpy = vi.spyOn(document, "createElement").mockImplementation((tag: string) => {
      if (tag === "video") return mockVideo as HTMLVideoElement;
      return origCreate(tag);
    });

    try {
      const clip = makeProject().clips[0]!;
      await expect(captureLastFrameFromOutput(clip)).rejects.toThrow("Could not seek clip video.");
      expect(revokeSpy).toHaveBeenCalledWith("blob:fake-video");
    } finally {
      createSpy.mockRestore();
      revokeSpy.mockRestore();
      createObjSpy.mockRestore();
    }
  });

  it("omits hidden sound cues in image mode, resets drafts on project switch, and stops retrying failed syncs", async () => {
    const p1 = makeProject();
    const p2: RemixProjectFull = {
      ...makeProject(),
      project: { ...p1.project, id: "proj-2", name: "Second project" },
    };
    useRemix.setState({
      projects: [p1, p2],
      activeProjectId: p1.project.id,
      loaded: true,
      mode: "image",
      prompt: "Hero portrait",
      sound: "ambient",
      camera: "dolly-in",
      framing: "closeup",
      activeIngredientIds: ["ing-1"],
      startFrame: { sha256: "b".repeat(64), mime: "image/png", sizeBytes: 10, role: "startFrame" },
    });

    const imgModel = {
      ...makeVideoModel("flux-dev", "Flux Dev", ["reference"]),
      kind: "image" as const,
    };
    vi.mocked(api.studioStart).mockResolvedValueOnce({
      id: "run-img",
      seq: 1,
      kind: "image",
      runsOn: "local",
      providerId: null,
      providerName: "Local",
      providerHost: "",
      upstream: null,
      model: imgModel.id,
      modelLabel: imgModel.displayName,
      prompt: "Hero portrait",
      params: {},
      extra: {},
      routing: null,
      refs: [],
      status: "running",
      progress: 0,
      stage: null,
      error: null,
      createdAt: 1000,
      finishedAt: null,
      costCents: null,
      outputs: [],
    } as unknown as Run);

    await useRemix.getState().generateShot({
      key: "local:flux-dev",
      label: imgModel.displayName,
      target: "thisComputer",
      model: imgModel,
      place: "local",
      providerName: "Local",
      supportsRole: true,
      hasNativeAudio: false,
      score: 100,
    });
    const sentReq = vi.mocked(api.studioStart).mock.calls[0]?.[0];
    expect(sentReq?.prompt).not.toContain("ambient environmental sound");
    expect(sentReq?.prompt).toContain("smooth slow dolly in camera move");

    useRemix.getState().selectProject("proj-2");
    const switched = useRemix.getState();
    expect(switched.activeProjectId).toBe("proj-2");
    expect(switched.prompt).toBe("");
    expect(switched.camera).toBeNull();
    expect(switched.framing).toBeNull();
    expect(switched.sound).toBeNull();
    expect(switched.startFrame).toBeNull();
    expect(switched.activeIngredientIds).toEqual([]);

    vi.mocked(api.studioRemixAddClip).mockRejectedValue(new Error("project deleted"));
    useRemix.setState({
      trackedRuns: {
        "run-bad": {
          projectId: "proj-gone",
          addAs: "clip",
          label: "Bad clip",
          added: false,
        },
      },
    });
    const doneRun = {
      id: "run-bad",
      status: "done",
      prompt: "broken",
      outputs: [{ id: "out-bad", mime: "video/mp4" }],
    } as unknown as Run;

    await useRemix.getState().syncCompletedRuns({ "run-bad": doneRun });
    expect(useRemix.getState().trackedRuns["run-bad"]?.failed).toBe(true);
    expect(vi.mocked(api.studioRemixAddClip)).toHaveBeenCalledTimes(1);

    await useRemix.getState().syncCompletedRuns({ "run-bad": doneRun });
    expect(vi.mocked(api.studioRemixAddClip)).toHaveBeenCalledTimes(1);
  });
});
