// Studio Remix store (0.8.0): Google Flow-style project state, Ingredients Bin, SceneBuilder
// timeline, Flow creation modes, and automatic timeline/ingredient insertion when Remix runs finish.
import { create } from "zustand";
import * as api from "../components/studio/api";
import { defaultsFor } from "../components/studio/canonical";
import type {
  LocalModels,
  MediaKind,
  MediaModel,
  Output,
  RefInput,
  RefItem,
  RefRole,
  RemixAspectRatio,
  RemixClip,
  RemixFlowMode,
  RemixIngredient,
  RemixIngredientKind,
  RemixIngredientRole,
  RemixProjectFull,
  Run,
  RunTarget,
  StartRequest,
  StudioEndpoint,
  UpdateRemixClipInput,
} from "../components/studio/types";
import { STUDIO_REMIX } from "../lib/words";
import { useStudio } from "./studio";

/** One model candidate ranked for a Remix Flow mode. */
export interface RemixModelChoice {
  key: string;
  label: string;
  target: RunTarget;
  model: MediaModel;
  place: "local" | "cloud";
  providerName: string;
  supportsRole: boolean;
  hasNativeAudio: boolean;
  score: number;
}

/** Tracks an in-flight Studio run started from Remix so it auto-attaches when done. */
export interface TrackedRemixRun {
  projectId: string;
  addAs: "clip" | "ingredient";
  label: string;
  role?: RemixIngredientRole;
  added: boolean;
  failed?: boolean;
}

export interface RemixState {
  projects: RemixProjectFull[];
  activeProjectId: string | null;
  loaded: boolean;
  loading: boolean;

  // Workbench draft state
  mode: RemixFlowMode;
  prompt: string;
  includeBible: boolean;
  camera: string | null;
  framing: string | null;
  sound: string | null;
  activeIngredientIds: string[];
  startFrame: RefItem | null;
  endFrame: RefItem | null;
  motionVideo: RefItem | null;
  drivingAudio: RefItem | null;
  selectedModelKey: string | null;
  autoAddOutput: boolean;
  activeClipIndex: number;
  highlightEndFrame: boolean;
  trackedRuns: Record<string, TrackedRemixRun>;

  // Actions
  load(): Promise<void>;
  ensureActiveProject(): Promise<RemixProjectFull>;
  selectProject(id: string): void;
  createProject(name: string, visualBible?: string, aspectRatio?: RemixAspectRatio): Promise<RemixProjectFull>;
  updateProject(
    id: string,
    patch: { name?: string; visualBible?: string; aspectRatio?: RemixAspectRatio },
  ): Promise<void>;
  deleteProject(id: string): Promise<void>;

  addIngredient(input: {
    projectId?: string;
    kind: RemixIngredientKind;
    role: RemixIngredientRole;
    name: string;
    refSha256: string;
    mime: string;
    outputId?: string | null;
  }): Promise<RemixIngredient>;
  updateIngredient(id: string, patch: { name?: string; role?: RemixIngredientRole }): Promise<void>;
  deleteIngredient(id: string): Promise<void>;
  toggleIngredientActive(id: string): void;
  clearActiveIngredients(): void;

  addClip(input: {
    projectId?: string;
    runId?: string | null;
    outputId: string;
    label?: string;
    notes?: string;
  }): Promise<RemixClip>;
  updateClip(id: string, patch: UpdateRemixClipInput): Promise<void>;
  reorderClips(projectId: string, clipIds: string[]): Promise<void>;
  removeClip(id: string): Promise<void>;
  setActiveClipIndex(index: number): void;

  setMode(mode: RemixFlowMode): void;
  setPrompt(text: string): void;
  appendPromptToken(token: string): void;
  setIncludeBible(on: boolean): void;
  setCamera(id: string | null): void;
  setFraming(id: string | null): void;
  setSound(id: string | null): void;
  setStartFrame(ref: RefItem | null): void;
  setEndFrame(ref: RefItem | null): void;
  swapFrames(): void;
  setMotionVideo(ref: RefItem | null): void;
  setDrivingAudio(ref: RefItem | null): void;
  setSelectedModelKey(key: string | null): void;
  setAutoAddOutput(on: boolean): void;
  setHighlightEndFrame(on: boolean): void;

  /** Adds a Studio picture (as ingredient) or video (as timeline clip) into the active Remix project. */
  addStudioOutputToRemix(run: Run, output: Output): Promise<void>;
  /** Starts a Studio run from the active Remix composer state. */
  generateShot(choice: RemixModelChoice): Promise<Run>;
  /** Watches Studio live runs and automatically appends completed Remix runs to timeline/ingredients. */
  syncCompletedRuns(live: Record<string, Run>): Promise<void>;
}

/** Composes the final prompt transparently from user text, optional visual bible, and director pills. */
export function composeRemixPrompt(opts: {
  prompt: string;
  visualBible: string;
  includeBible: boolean;
  camera: string | null;
  framing: string | null;
  sound: string | null;
}): string {
  const parts: string[] = [];
  const main = opts.prompt.trim();
  if (main) parts.push(main);

  const cues: string[] = [];
  if (opts.framing) {
    const f = STUDIO_REMIX.director.framings.find((x) => x.id === opts.framing);
    if (f) cues.push(f.prompt);
  }
  if (opts.camera) {
    const c = STUDIO_REMIX.director.cameras.find((x) => x.id === opts.camera);
    if (c) cues.push(c.prompt);
  }
  if (opts.sound) {
    const s = STUDIO_REMIX.director.sounds.find((x) => x.id === opts.sound);
    if (s) cues.push(s.prompt);
  }
  if (cues.length > 0) parts.push(cues.join(", "));

  const bible = opts.visualBible.trim();
  if (opts.includeBible && bible) parts.push(`Visual style: ${bible}`);
  return parts.join(". ");
}

/** Builds a helpful director brief for the "Plan in Chat" handoff button. */
export function buildRemixPlanPrompt(full: RemixProjectFull): string {
  const lines: string[] = [
    `Help me plan the next shots for my Studio Remix film "${full.project.name}" (${full.project.aspectRatio}).`,
  ];
  if (full.project.visualBible.trim()) {
    lines.push(`\nVisual Bible:\n${full.project.visualBible.trim()}`);
  }
  if (full.ingredients.length > 0) {
    lines.push(
      `\nIngredients (${full.ingredients.length}):\n` +
        full.ingredients.map((i) => `- @${i.name} (${i.role}, ${i.kind})`).join("\n"),
    );
  }
  if (full.clips.length > 0) {
    lines.push(
      `\nCurrent SceneBuilder Timeline (${full.clips.length} shots):\n` +
        full.clips
          .map((c, idx) => `${idx + 1}. ${c.label || `Shot ${idx + 1}`}${c.notes ? ` — ${c.notes}` : ""}`)
          .join("\n"),
    );
  }
  lines.push(
    "\nSuggest 3 concrete next shots with camera movement, framing, sound/dialogue direction, and ready-to-paste prompts referencing my ingredients.",
  );
  return lines.join("\n");
}

function modelHasRole(model: MediaModel, role: RefRole): boolean {
  return model.params.some((p) => p.kind.type === "images" && p.kind.role === role);
}

function modelHasNativeAudio(model: MediaModel, local: LocalModels | null): boolean {
  const id = model.id.toLowerCase();
  if (id.includes("minimax-h3") || id.includes("hyperflow") || id.includes("ltx2") || id.includes("veo")) return true;
  if (model.params.some((p) => p.canonical === "sound")) return true;
  const entry = local?.recommended.find((e) => e.id === model.id) ?? local?.notHere.find((e) => e.id === model.id);
  return entry?.capabilities?.includes("nativeAudio") ?? false;
}

/** Lists and ranks all installed local + available cloud models for a given Remix Flow mode. */
export function matchingRemixModels(
  mode: RemixFlowMode,
  local: LocalModels | null,
  endpoints: StudioEndpoint[],
): RemixModelChoice[] {
  const wantKind: MediaKind = mode === "image" ? "image" : "video";
  const raw: { target: RunTarget; model: MediaModel; place: "local" | "cloud"; providerName: string }[] = [];

  for (const row of local?.installed ?? []) {
    if (row.kind !== wantKind || row.needsSetup || row.model.usable !== null) continue;
    raw.push({
      target: "thisComputer",
      model: row.model,
      place: "local",
      providerName: "This computer",
    });
  }
  for (const ep of endpoints) {
    for (const model of ep.models) {
      if (model.kind !== wantKind || model.usable !== null) continue;
      raw.push({
        target: { endpoint: ep.providerId },
        model,
        place: "cloud",
        providerName: ep.name,
      });
    }
  }

  const scored: RemixModelChoice[] = raw.map((item) => {
    const m = item.model;
    const hasAudio = modelHasNativeAudio(m, local);
    const hasRef = modelHasRole(m, "reference");
    const hasRefVideo = modelHasRole(m, "refVideo");
    const hasRefAudio = modelHasRole(m, "refAudio");
    const hasStart = modelHasRole(m, "startFrame");
    const hasEnd = modelHasRole(m, "endFrame");
    const hasControlVideo = modelHasRole(m, "controlVideo");
    const hasDrivingAudio = modelHasRole(m, "drivingAudio");

    let score = item.place === "local" ? 20 : 10;
    let supportsRole = true;

    switch (mode) {
      case "ingredients":
        if (hasRef && hasRefVideo && hasRefAudio) score += 100;
        else if (hasRef) score += 60;
        else if (hasStart) score += 25;
        else supportsRole = false;
        if (hasAudio) score += 25;
        break;
      case "frames":
        if (hasStart && hasEnd) score += 100;
        else if (hasStart) score += 65;
        else supportsRole = false;
        if (hasAudio) score += 20;
        break;
      case "motion":
        if (hasControlVideo) score += 120;
        else if (hasRefVideo) score += 90;
        else supportsRole = false;
        if (hasAudio) score += 15;
        break;
      case "sound":
        if (hasDrivingAudio) score += 100;
        else if (hasRefAudio) score += 75;
        else supportsRole = false;
        break;
      case "image":
        if (hasRef) score += 80;
        else score += 30;
        break;
    }

    const key =
      item.place === "local"
        ? `local:${m.id}`
        : `cloud:${(item.target as { endpoint: number }).endpoint}:${m.id}`;

    return {
      key,
      label: m.displayName,
      target: item.target,
      model: m,
      place: item.place,
      providerName: item.providerName,
      supportsRole,
      hasNativeAudio: hasAudio,
      score,
    };
  });

  return scored.sort((a, b) => b.score - a.score || a.label.localeCompare(b.label));
}

function ratioParamFor(model: MediaModel, ratio: RemixAspectRatio): Record<string, unknown> {
  const values = defaultsFor(model);
  const shapeSpec = model.params.find((p) => p.canonical === "shape");
  if (shapeSpec && shapeSpec.kind.type === "enum") {
    const exact = shapeSpec.kind.values.find((v) => String(v.value) === ratio || v.label === ratio);
    if (exact) values[shapeSpec.key] = exact.value;
  }
  const soundSpec = model.params.find((p) => p.canonical === "sound");
  if (soundSpec && soundSpec.kind.type === "boolean") {
    values[soundSpec.key] = true;
  }
  return values;
}

function activeProjectOf(state: Pick<RemixState, "projects" | "activeProjectId">): RemixProjectFull | null {
  if (state.projects.length === 0) return null;
  return state.projects.find((p) => p.project.id === state.activeProjectId) ?? state.projects[0] ?? null;
}

export function useActiveRemixProject(): RemixProjectFull | null {
  return useRemix((s) => activeProjectOf(s));
}

let loadInFlight: Promise<void> | null = null;

const syncingRuns = new Set<string>();

const EMPTY_REMIX_DRAFT = {
  prompt: "",
  camera: null,
  framing: null,
  sound: null,
  activeIngredientIds: [] as string[],
  startFrame: null,
  endFrame: null,
  motionVideo: null,
  drivingAudio: null,
  activeClipIndex: 0,
  highlightEndFrame: false,
};

export const useRemix = create<RemixState>((set, get) => ({
  projects: [],
  activeProjectId: null,
  loaded: false,
  loading: false,

  mode: "ingredients",
  includeBible: true,
  selectedModelKey: null,
  autoAddOutput: true,
  trackedRuns: {},
  ...EMPTY_REMIX_DRAFT,

  load: async () => {
    if (loadInFlight) return loadInFlight;
    set({ loading: true });
    loadInFlight = (async () => {
      try {
        const projects = await api.studioRemixListProjects();
        set((s) => ({
          projects,
          activeProjectId:
            s.activeProjectId && projects.some((p) => p.project.id === s.activeProjectId)
              ? s.activeProjectId
              : (projects[0]?.project.id ?? null),
          loaded: true,
          loading: false,
        }));
      } catch (e) {
        set({ loading: false });
        throw e;
      } finally {
        loadInFlight = null;
      }
    })();
    return loadInFlight;
  },

  ensureActiveProject: async () => {
    if (!get().loaded) {
      await get().load();
    }
    const existing = activeProjectOf(get());
    if (existing) return existing;
    return get().createProject(STUDIO_REMIX.defaultProjectName, "", "16:9");
  },

  selectProject: (id) =>
    set({
      activeProjectId: id,
      ...EMPTY_REMIX_DRAFT,
    }),

  createProject: async (name, visualBible = "", aspectRatio = "16:9") => {
    const created = await api.studioRemixCreateProject(name, visualBible, aspectRatio);
    set((s) => ({
      projects: [created, ...s.projects],
      activeProjectId: created.project.id,
      ...EMPTY_REMIX_DRAFT,
      loaded: true,
    }));
    return created;
  },

  updateProject: async (id, patch) => {
    const updated = await api.studioRemixUpdateProject(id, patch);
    set((s) => ({
      projects: s.projects.map((p) => (p.project.id === id ? { ...p, project: updated } : p)),
    }));
  },

  deleteProject: async (id) => {
    await api.studioRemixDeleteProject(id);
    set((s) => {
      const remaining = s.projects.filter((p) => p.project.id !== id);
      const deletedActive = s.activeProjectId === id;
      return {
        projects: remaining,
        activeProjectId: deletedActive ? (remaining[0]?.project.id ?? null) : s.activeProjectId,
        ...(deletedActive ? EMPTY_REMIX_DRAFT : {}),
      };
    });
  },

  addIngredient: async (input) => {
    const projectId = input.projectId ?? (await get().ensureActiveProject()).project.id;
    const added = await api.studioRemixAddIngredient({ ...input, projectId });
    set((s) => ({
      projects: s.projects.map((p) =>
        p.project.id === projectId ? { ...p, ingredients: [...p.ingredients, added] } : p,
      ),
      activeIngredientIds: s.activeProjectId === projectId ? [...s.activeIngredientIds, added.id] : s.activeIngredientIds,
    }));
    return added;
  },

  updateIngredient: async (id, patch) => {
    const updated = await api.studioRemixUpdateIngredient(id, patch);
    set((s) => ({
      projects: s.projects.map((p) =>
        p.project.id === updated.projectId
          ? { ...p, ingredients: p.ingredients.map((i) => (i.id === id ? updated : i)) }
          : p,
      ),
    }));
  },

  deleteIngredient: async (id) => {
    await api.studioRemixDeleteIngredient(id);
    set((s) => ({
      projects: s.projects.map((p) => ({
        ...p,
        ingredients: p.ingredients.filter((i) => i.id !== id),
      })),
      activeIngredientIds: s.activeIngredientIds.filter((x) => x !== id),
    }));
  },

  toggleIngredientActive: (id) =>
    set((s) => ({
      activeIngredientIds: s.activeIngredientIds.includes(id)
        ? s.activeIngredientIds.filter((x) => x !== id)
        : [...s.activeIngredientIds, id],
    })),

  clearActiveIngredients: () => set({ activeIngredientIds: [] }),

  addClip: async (input) => {
    const projectId = input.projectId ?? (await get().ensureActiveProject()).project.id;
    const added = await api.studioRemixAddClip({ ...input, projectId });
    set((s) => ({
      projects: s.projects.map((p) =>
        p.project.id === projectId ? { ...p, clips: [...p.clips, added] } : p,
      ),
    }));
    return added;
  },

  updateClip: async (id, patch) => {
    const updated = await api.studioRemixUpdateClip(id, patch);
    set((s) => ({
      projects: s.projects.map((p) =>
        p.project.id === updated.projectId
          ? { ...p, clips: p.clips.map((c) => (c.id === id ? updated : c)) }
          : p,
      ),
    }));
  },

  reorderClips: async (projectId, clipIds) => {
    const reordered = await api.studioRemixReorderClips(projectId, clipIds);
    set((s) => ({
      projects: s.projects.map((p) => (p.project.id === projectId ? { ...p, clips: reordered } : p)),
    }));
  },

  removeClip: async (id) => {
    await api.studioRemixRemoveClip(id);
    set((s) => {
      const nextProjects = s.projects.map((p) => ({
        ...p,
        clips: p.clips.filter((c) => c.id !== id).map((c, idx) => ({ ...c, position: idx })),
      }));
      const active = activeProjectOf({ projects: nextProjects, activeProjectId: s.activeProjectId });
      const maxIdx = Math.max(0, (active?.clips.length ?? 1) - 1);
      return {
        projects: nextProjects,
        activeClipIndex: Math.min(s.activeClipIndex, maxIdx),
      };
    });
  },

  setActiveClipIndex: (index) => set({ activeClipIndex: Math.max(0, index) }),

  setMode: (mode) => set({ mode, highlightEndFrame: false }),
  setPrompt: (prompt) => set({ prompt }),
  appendPromptToken: (token) =>
    set((s) => {
      const trimmed = s.prompt.trimEnd();
      if (trimmed.includes(token)) return s;
      return { prompt: trimmed ? `${trimmed} ${token} ` : `${token} ` };
    }),
  setIncludeBible: (includeBible) => set({ includeBible }),
  setCamera: (camera) => set({ camera }),
  setFraming: (framing) => set({ framing }),
  setSound: (sound) => set({ sound }),
  setStartFrame: (startFrame) => set({ startFrame }),
  setEndFrame: (endFrame) => set({ endFrame, highlightEndFrame: false }),
  swapFrames: () => set((s) => ({ startFrame: s.endFrame, endFrame: s.startFrame })),
  setMotionVideo: (motionVideo) => set({ motionVideo }),
  setDrivingAudio: (drivingAudio) => set({ drivingAudio }),
  setSelectedModelKey: (selectedModelKey) => set({ selectedModelKey }),
  setAutoAddOutput: (autoAddOutput) => set({ autoAddOutput }),
  setHighlightEndFrame: (highlightEndFrame) => set({ highlightEndFrame }),

  addStudioOutputToRemix: async (run, output) => {
    const project = await get().ensureActiveProject();
    if (output.mime.startsWith("video/")) {
      const label = run.prompt.trim().slice(0, 48) || `Shot ${project.clips.length + 1}`;
      await get().addClip({
        projectId: project.project.id,
        runId: run.id,
        outputId: output.id,
        label,
        notes: run.prompt.trim(),
      });
    } else {
      const ref = await api.studioRefFromOutput(output.id);
      const name = run.prompt.trim().slice(0, 36) || `Asset ${project.ingredients.length + 1}`;
      await get().addIngredient({
        projectId: project.project.id,
        kind: "image",
        role: "character",
        name,
        refSha256: ref.sha256,
        mime: ref.mime,
        outputId: output.id,
      });
    }
    useStudio.getState().showRemix(true);
  },

  generateShot: async (choice) => {
    const state = get();
    const project = await state.ensureActiveProject();
    const finalPrompt = composeRemixPrompt({
      prompt: state.prompt,
      visualBible: project.project.visualBible,
      includeBible: state.includeBible,
      camera: state.camera,
      framing: state.framing,
      sound: state.mode === "image" ? null : state.sound,
    });
    if (!finalPrompt.trim()) {
      throw new Error("Write a shot description first.");
    }

    const activeIngredients = project.ingredients.filter((i) => state.activeIngredientIds.includes(i.id));
    const refs: RefInput[] = [];
    const pushIfSupported = (sha256: string, preferred: RefRole, fallback?: RefRole) => {
      if (modelHasRole(choice.model, preferred)) {
        refs.push({ sha256, role: preferred });
      } else if (fallback && modelHasRole(choice.model, fallback)) {
        refs.push({ sha256, role: fallback });
      }
    };

    if (state.mode === "ingredients") {
      for (const ing of activeIngredients) {
        if (ing.kind === "image") pushIfSupported(ing.refSha256, "reference", "startFrame");
        else if (ing.kind === "video") pushIfSupported(ing.refSha256, "refVideo", "controlVideo");
        else if (ing.kind === "audio") pushIfSupported(ing.refSha256, "refAudio", "drivingAudio");
      }
    } else if (state.mode === "frames") {
      if (state.startFrame) pushIfSupported(state.startFrame.sha256, "startFrame", "reference");
      if (state.endFrame) pushIfSupported(state.endFrame.sha256, "endFrame");
    } else if (state.mode === "motion") {
      if (state.motionVideo) pushIfSupported(state.motionVideo.sha256, "controlVideo", "refVideo");
      for (const ing of activeIngredients) {
        if (ing.kind === "image") pushIfSupported(ing.refSha256, "reference", "startFrame");
        else if (ing.kind === "audio") pushIfSupported(ing.refSha256, "refAudio");
      }
    } else if (state.mode === "sound") {
      if (state.drivingAudio) pushIfSupported(state.drivingAudio.sha256, "drivingAudio", "refAudio");
      if (state.startFrame) pushIfSupported(state.startFrame.sha256, "startFrame", "reference");
      else {
        const firstImg = activeIngredients.find((i) => i.kind === "image");
        if (firstImg) pushIfSupported(firstImg.refSha256, "startFrame", "reference");
      }
    } else {
      for (const ing of activeIngredients) {
        if (ing.kind === "image") pushIfSupported(ing.refSha256, "reference", "source");
      }
    }

    const req: StartRequest = {
      clientToken: crypto.randomUUID(),
      target: choice.target,
      kind: state.mode === "image" ? "image" : "video",
      model: choice.model.id,
      prompt: finalPrompt,
      params: ratioParamFor(choice.model, project.project.aspectRatio),
      extra: {},
      refs,
      routing: null,
    };

    const run = await api.studioStart(req, false);
    useStudio.getState().applyProgress(run);
    if (state.autoAddOutput) {
      const label = state.prompt.trim().slice(0, 48) || `Shot ${project.clips.length + 1}`;
      set((s) => ({
        trackedRuns: {
          ...s.trackedRuns,
          [run.id]: {
            projectId: project.project.id,
            addAs: state.mode === "image" ? "ingredient" : "clip",
            label,
            role: "character",
            added: false,
          },
        },
      }));
    }
    return run;
  },

  syncCompletedRuns: async (live) => {
    const tracked = get().trackedRuns;
    for (const [runId, info] of Object.entries(tracked)) {
      if (info.added || info.failed || syncingRuns.has(runId)) continue;
      const run = live[runId];
      if (!run || run.status !== "done" || run.outputs.length === 0) continue;
      const first = run.outputs[0]!;
      syncingRuns.add(runId);
      try {
        if (info.addAs === "clip") {
          await get().addClip({
            projectId: info.projectId,
            runId: run.id,
            outputId: first.id,
            label: info.label,
            notes: run.prompt,
          });
        } else {
          const ref = await api.studioRefFromOutput(first.id);
          await get().addIngredient({
            projectId: info.projectId,
            kind: "image",
            role: info.role ?? "character",
            name: info.label.slice(0, 40) || "New asset",
            refSha256: ref.sha256,
            mime: ref.mime,
            outputId: first.id,
          });
        }
        set((s) => {
          const current = s.trackedRuns[runId];
          if (!current) return s;
          return {
            trackedRuns: {
              ...s.trackedRuns,
              [runId]: { ...current, added: true },
            },
          };
        });
      } catch (e) {
        console.warn("Studio Remix: could not auto-attach completed run", e);
        set((s) => {
          const current = s.trackedRuns[runId];
          if (!current) return s;
          return {
            trackedRuns: {
              ...s.trackedRuns,
              [runId]: { ...current, added: false, failed: true },
            },
          };
        });
      } finally {
        syncingRuns.delete(runId);
      }
    }
  },
}));
