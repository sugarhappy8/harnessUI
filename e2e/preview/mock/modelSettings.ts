// [0.5.0 D1.1] The answers of Settings for this model (`?modelsettings=1`): the panel's facts for
// one model file, with the choices saved so far, as the backend (`model_load_info`,
// `set_model_load_settings`, `reset_model_load_settings`) would give them for an 8B model on the
// RX 9070 XT. Without the flag the mock answers `null` to `model_load_info`, as it always did, so
// no other screen changes. The sample data are the app's own test fixtures (`fine.fixtures`).
import { computerBar, fineFacts, FINE_LAUNCH_NONE, gb, graphicsBar, picture } from "../../../src/components/fine.fixtures";
import type {
  ModelLoadInfo,
  ModelLoadSettings,
  OffloadPreview,
  ResolvedLoad,
  Speculation,
  Toggle,
} from "../../../src/lib/types";
import { RUNTIME } from "./data";

/** Every choice at "Same as default (…)": what a model nobody has set anything for has. */
export const NO_OVERRIDES: ModelLoadSettings = {
  context: "default",
  gpu: "default",
  saveMemory: "default",
  keepInMemory: "default",
  device: "default",
  thinkingLimit: "default",
  fasterReplies: "default",
};

/** What was saved per model file, as the backend keeps it (the settings table). */
const saved = new Map<string, ModelLoadSettings>();

/** What an on/off choice comes to with the defaults for all models (all of them off here). */
const toggled = (choice: Toggle): boolean => choice === "on";

/** How the picture of a model that goes whole on the graphics card looks, 8B at Q4_K_M. */
function whereItGoes(): OffloadPreview {
  return picture({
    key: "preview",
    source: { kind: "estimate", why: "quick" },
    units: 37,
    layersOnGraphics: 37,
    custom: false,
    graphics: graphicsBar({ need: { model: gb(4.6), context: gb(1.5), compute: gb(0.6), imageReader: 0 } }),
    computer: computerBar({ need: { model: gb(0.3), context: 0, compute: gb(0.2), imageReader: 0 } }),
  });
}

/** What the choices come to at launch: Faster replies resolves to the n-gram kind when it is on. */
function resolvedFor(overrides: ModelLoadSettings): ResolvedLoad {
  const speculation: Speculation = toggled(overrides.fasterReplies) ? { kind: "ngram" } : { kind: "none" };
  return {
    ctx: 24_576,
    ctxChoice: "auto",
    ctxSource: "automatic",
    gpu: "all",
    saveMemory: toggled(overrides.saveMemory),
    keepInMemory: toggled(overrides.keepInMemory),
    thinkingLimit: "noLimit",
    backend: "vulkan",
    device: "Vulkan0",
    mmproj: null,
    fine: FINE_LAUNCH_NONE,
    speculation,
    chatTemplate:
      overrides.chatFormat && typeof overrides.chatFormat === "object" ? overrides.chatFormat.builtin : null,
  };
}

const speedupFlag = new URLSearchParams(location.search).get("speedup");
const forgottenUnreadable = new Set<string>();
const downloadedSpeedup = new Set<string>();

/** [0.6.0 D1.5] Forgets the unreadable speedup flag in preview mode. */
export function forgetPreviewSpeedupUnreadable(path?: string): void {
  forgottenUnreadable.add(path ?? "*");
}

/** [0.6.0 D1.5] Marks a model's speedup file as downloaded in preview mode. */
export function markPreviewSpeedupDownloaded(path?: string): void {
  downloadedSpeedup.add(path ?? "*");
}

/**
 * The panel's facts for `path` with `overrides` (the saved choices, or the unsaved ones the panel
 * asks about). The loaded model is the one the mock's runtime has; as with the backend's
 * `same_launch`, its copy is older when a setting that is part of the launch differs (How long it
 * may think is not one).
 */
export function modelLoadInfoFor(path: string, overrides?: ModelLoadSettings | null): ModelLoadInfo {
  const defaultOverrides: ModelLoadSettings =
    speedupFlag === "on" ? { ...NO_OVERRIDES, fasterReplies: "on" } : NO_OVERRIDES;
  const choices = overrides ?? saved.get(path) ?? defaultOverrides;
  const loaded = path === RUNTIME.modelPath;
  const launchChoices = Object.entries(choices).some(
    ([key, value]) =>
      key !== "thinkingLimit" &&
      key !== "sampling" &&
      value !== "default" &&
      value !== undefined &&
      !(key === "chatFormat" && value === "automatic"),
  );
  const speedupUnreadable =
    speedupFlag === "unreadable" && !forgottenUnreadable.has(path) && !forgottenUnreadable.has("*");
  const speedupOnDisk =
    !speedupUnreadable &&
    (speedupFlag === "on" || downloadedSpeedup.has(path) || downloadedSpeedup.has("*"));
  const speedupOffer =
    speedupFlag === "offered" || speedupFlag === "on" || speedupFlag === "unreadable"
      ? {
          repoPath: "mtp-Qwen3.6-35B-A3B-Q4_0.gguf",
          fileName: "mtp-Qwen3.6-35B-A3B-Q4_0.gguf",
          size: 952_000_000,
        }
      : null;
  const speedupPath = speedupOnDisk ? "/home/me/models/mtp-Qwen3.6-35B-A3B-Q4_0.gguf" : null;
  const resolved = resolvedFor(choices);
  if (speedupPath && toggled(choices.fasterReplies)) {
    resolved.speculation = { kind: "mtp", file: speedupPath };
  }
  return {
    architecture: "qwen3",
    architectureSupported: true,
    path,
    fileName: path.split("/").pop() ?? path,
    sizeBytes: 4_920_000_000,
    trainedCtx: 40_960,
    thinking: true,
    vision: false,
    overrides: choices,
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
    resolved,
    fit: "green",
    tooLarge: false,
    contextOptions: [
      { choice: "auto", tokens: 24_576, fit: "green" },
      { choice: { fixed: 4096 }, tokens: 4096, fit: "green" },
      { choice: { fixed: 8192 }, tokens: 8192, fit: "green" },
      { choice: { fixed: 16_384 }, tokens: 16_384, fit: "green" },
      { choice: { fixed: 32_768 }, tokens: 32_768, fit: "yellow" },
      { choice: { fixed: 40_960 }, tokens: 40_960, fit: "red" },
    ],
    gpuOptions: [
      { gpu: "all", fit: "green" },
      { gpu: "fit", fit: "green" },
      { gpu: "off", fit: "yellow" },
    ],
    devices: [
      { name: "Vulkan0", description: "AMD Radeon RX 9070 XT", totalMib: 16_304, freeMib: 15_000, recommended: true },
      { name: "Vulkan1", description: "AMD Radeon(TM) Graphics", totalMib: 512, freeMib: 400, recommended: false },
    ],
    loaded,
    olderSettingsLoaded: loaded && launchChoices,
    autoCtx: loaded ? 24_576 : null,
    fineFacts: fineFacts({ units: 37 }),
    picture: whereItGoes(),
    recommended: { temperature: 0.6, from: "maker" },
    inEffect: loaded ? { temperature: 0.8, from: "model" } : null,
    modelId: 1,
    speedupOffer,
    speedupPath,
    speedupBytes: speedupPath ? 952_000_000 : 0,
    speedupUnreadable,
    measuredSpeed:
      speedupFlag === "on"
        ? {
            entries: [{ backend: "vulkan", replyTps: 64.0, promptTps: 420.0, stale: false }],
            stale: false,
            fasterRepliesWith: 64.0,
            fasterRepliesWithout: 48.0,
          }
        : {
            entries: [{ backend: "vulkan", replyTps: 48.0, promptTps: 410.0, stale: false }],
            stale: false,
          },
    chatFormats: ["chatml"],
  };
}

/** Save: the choices are kept for every later load; an all-default set is not kept at all. */
export function saveModelOverrides(path: string, overrides: ModelLoadSettings): ModelLoadInfo {
  const isDefault = ([key, value]: [string, unknown]) =>
    value === "default" || value === undefined || (key === "chatFormat" && value === "automatic");
  if (Object.entries(overrides).every(isDefault)) saved.delete(path);
  else saved.set(path, overrides);
  return modelLoadInfoFor(path);
}

/** Reset to defaults: everything back to Same as default. */
export function resetModelOverrides(path: string): ModelLoadInfo {
  saved.delete(path);
  return modelLoadInfoFor(path);
}
