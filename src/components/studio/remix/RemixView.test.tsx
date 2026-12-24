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
});
