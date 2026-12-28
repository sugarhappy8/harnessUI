// Studio's commands and events (0.1.0): one wrapper per command in src-tauri/src/studio/
// {commands,engine_cmd,local_cmd,setup_cmd}.rs, in their order there. Argument names are the Rust
// parameters' in camelCase, as Tauri reads them. Only the read commands' price and list
// updates (`studioRefreshModels`, `studioModelPrice`) and Hugging Face (`studioLocalSearch`,
// `studioLocalRepo`, `studioSetupPlan` and `studioLocalFit` for a searched file) send
// anything anywhere.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  EngineProgress,
  EngineStatus,
  Estimate,
  ImageInput,
  ImportInspection,
  ImportMode,
  ImportProgress,
  ImportResult,
  LocalFit,
  LocalModels,
  LocalRepo,
  LocalSearchPage,
  LocalSource,
  Lora,
  ModelFiles,
  SearchFilter,
  SetModelFilesResult,
  SetupChoice,
  SetupPlan,
  MediaModel,
  Output,
  RefItem,
  RefRole,
  RemixClip,
  RemixExportResult,
  RemixIngredient,
  RemixIngredientKind,
  RemixIngredientRole,
  RemixProject,
  RemixProjectFull,
  RequestPreview,
  Run,
  RunsCursor,
  RunsFilter,
  RunsPage,
  StartRequest,
  StudioEndpoint,
  StudioPrefs,
  StudioPrefsPatch,
  UpdateRemixClipInput,
  Upscaler,
  Usage,
} from "./types";

// ---- the read commands --------------------------------------------------------------------

/** Every endpoint that makes pictures or video, with its saved models. Sends nothing. */
export const studioModels = () => invoke<{ endpoints: StudioEndpoint[] }>("studio_models");
/** *Get the list*, *Update model lists*: fetches the endpoint's lists. */
export const studioRefreshModels = (providerId: number) =>
  invoke<{ endpoints: StudioEndpoint[] }>("studio_refresh_models", { providerId });
/** Picking an OpenRouter picture model, *Get the price*: fetches its price. */
export const studioModelPrice = (providerId: number, model: string) =>
  invoke<MediaModel>("studio_model_price", { providerId, model });
/** What a run would cost and meet. Sends nothing. */
export const studioEstimate = (req: StartRequest) => invoke<Estimate>("studio_estimate", { req });
/** "See the exact request" (or command). Sends nothing. */
export const studioPreview = (req: StartRequest) => invoke<RequestPreview>("studio_preview", { req });
/** One page of the gallery's runs, newest first, after `before` (the previous page's `next`). */
export const studioRuns = (filter: RunsFilter, before: RunsCursor | null, limit: number) =>
  invoke<RunsPage>("studio_runs", { filter, before, limit });
/** The runs still working, oldest first (events are not replayed). */
export const studioLive = () => invoke<Run[]>("studio_live");
/** A result's bytes (or its thumbnail's), for a `blob:` URL. */
export const studioOutputBytes = (outputId: string, thumb: boolean) =>
  invoke<ArrayBuffer>("studio_output_bytes", { outputId, thumb });
/** An added picture's bytes. */
export const studioRefBytes = (sha256: string) => invoke<ArrayBuffer>("studio_ref_bytes", { sha256 });
/** Today's spending, the limit, and what the gallery holds. */
export const studioUsage = () => invoke<Usage>("studio_usage");
/** Settings → Studio. */
export const studioGetPrefs = () => invoke<StudioPrefs>("studio_get_prefs");

// ---- the changing commands ----------------------------------------------------------------

/** Create: records the run and queues it; when confirmation is required, `confirmToken` carries
 *  the short-lived single-use token returned by `studioEstimate`. */
export const studioStart = (req: StartRequest, confirmed: boolean, confirmToken?: string | null) =>
  confirmToken != null
    ? invoke<Run>("studio_start", { req, confirmed, confirmToken })
    : invoke<Run>("studio_start", { req, confirmed });
/** Cancel, Stop, Stop watching. */
export const studioCancel = (runId: string) => invoke<Run>("studio_cancel", { runId });
/** *Get it anyway*, *Check again*: never creates. */
export const studioFetchAnyway = (runId: string) => invoke<Run>("studio_fetch_anyway", { runId });
/** Saves a video's poster frame as its thumbnail. */
export const studioSaveThumb = (outputId: string, jpegBase64: string) =>
  invoke<Output>("studio_save_thumb", { outputId, jpegBase64 });
export const studioStar = (outputId: string, starred: boolean) => invoke<Output>("studio_star", { outputId, starred });
/** Deletes results; today's spending stays as it is. */
export const studioDelete = (outputIds: string[]) => invoke<void>("studio_delete", { outputIds });
/** *Delete stopped and failed runs*: how many went. */
export const studioDeleteUnfinished = () => invoke<number>("studio_delete_unfinished");
/** Copies a result to the file chosen in the save dialog; where it was written. */
export const studioExport = (outputId: string, path: string, withSettings: boolean) =>
  invoke<string>("studio_export", { outputId, path, withSettings });
export const studioShowInFolder = (outputId: string) => invoke<void>("studio_show_in_folder", { outputId });
export const studioOpenFolder = () => invoke<void>("studio_open_folder");
/** Keeps a picture added to the prompt in the gallery. */
export const studioAddRef = (image: ImageInput) => invoke<RefItem>("studio_add_ref", { image });
/** *Drop a picture* through Tauri's native drop (the only one that carries files on Windows):
 *  keeps file `index` of the files last dropped on the window, as `studio_add_ref` keeps a
 *  picture. The backend reads only the paths it recorded; the webview never sends one. `drop`
 *  names the drop, the same for each of its files, so a later drop does not swap them. */
export const studioAddDropped = (index: number, role: RefRole | null, drop: string) =>
  invoke<RefItem>("studio_add_dropped", { index, role, drop });
/** Header telling `studio_add_media_ref` which media family (`video` or `audio`) the bytes must sniff as. */
export const MEDIA_KIND_HEADER = "x-media-kind";
/** Keeps a video, audio or image reference clip sent as raw binary bytes in the gallery's `refs/`. */
export const studioAddMediaRef = (bytes: Uint8Array | ArrayBuffer, kind?: "video" | "audio" | "image") => {
  const body = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  return invoke<RefItem>(
    "studio_add_media_ref",
    body,
    kind ? { headers: { [MEDIA_KIND_HEADER]: kind } } : undefined,
  );
};
/** *Use in prompt* (picture output). */
export const studioRefFromOutput = (outputId: string) => invoke<RefItem>("studio_ref_from_output", { outputId });
/** Keeps an existing Studio picture or video output in `refs/` for motion remix or Remix projects. */
export const studioMediaRefFromOutput = (outputId: string) =>
  invoke<RefItem>("studio_media_ref_from_output", { outputId });
/** *Send to chat*: the picture as the composer takes one. */
export const studioOutputForChat = (outputId: string) => invoke<ImageInput>("studio_output_for_chat", { outputId });
/** Changes only the fields `patch` sends. */
export const studioSetPrefs = (patch: StudioPrefsPatch) => invoke<StudioPrefs>("studio_set_prefs", { patch });
/** "Unload the chat model?" (Settings → Studio's Ask): the answer for a local run. */
export const studioAnswerUnload = (runId: string, unload: boolean) =>
  invoke<Run>("studio_answer_unload", { runId, unload });
/** *Quit and stop*, asked while a local job works. */
export const studioQuitNow = () => invoke<void>("studio_quit_now");

// ---- the Studio engine --------------------------------------------------------------------

export const studioEngineStatus = () => invoke<EngineStatus>("studio_engine_status");
/** The Windows engine pack's download, once its licence is accepted. */
export const studioEngineDownload = (acceptLicense: boolean) =>
  invoke<void>("studio_engine_download", { acceptLicense });
export const studioEngineCancel = () => invoke<void>("studio_engine_cancel");
export const studioEngineRemove = () => invoke<void>("studio_engine_remove");

// ---- Get models ---------------------------------------------------------------------

/** What this computer can run. Sends nothing. */
export const studioLocalModels = () => invoke<LocalModels>("studio_local_models");
/** A Hugging Face search for pictures, video or LoRAs, on Search or Enter. */
export const studioLocalSearch = (text: string, filter: SearchFilter) =>
  invoke<LocalSearchPage>("studio_local_search", { text, filter });
/** A searched repository's files at its latest commit, when one result is opened. */
export const studioLocalRepo = (repo: string) => invoke<LocalRepo>("studio_local_repo", { repo });
/** A searched file's (or a file on this computer's) set-up with another recipe or files the
 *  person chose. */
export const studioSetupPlan = (source: LocalSource, choice: SetupChoice) =>
  invoke<SetupPlan>("studio_setup_plan", { source, choice });
/** A fit at a size and, for a clip, a length in seconds (0 for a picture). */
export const studioLocalFit = (source: LocalSource, width: number, height: number, seconds: number) =>
  invoke<LocalFit>("studio_local_fit", { source, width, height, seconds });
/** Downloads a model and returns its download group ID: a searched file with the files its
 *  set-up plan lists, with the person's `choice` (`null`: the plan as it comes). */
/** The download's group, or `null` when nothing was to be fetched: every file of the model
 *  is on this computer (*Repair* on a model added from a file), so it was checked at once. */
export const studioLocalDownload = (source: LocalSource, choice: SetupChoice | null) =>
  invoke<string | null>("studio_local_download", { source, choice });
export const studioLocalDownloadFile = (repo: string, commit: string, file: string) =>
  invoke<string>("studio_local_download_file", { repo, commit, file });
export const studioLocalDelete = (genModelId: string) => invoke<void>("studio_local_delete", { genModelId });
/** *Add a model file*, once chosen: what it is, from its header. Sends nothing. */
export const studioImportInspect = (path: string) => invoke<ImportInspection>("studio_import_inspect", { path });
/** *Add*: the file copied into the models folder or used where it is, set up as a download is
 *  with the person's `choice` (`null`: the plan as it comes). */
export const studioImportModel = (path: string, mode: ImportMode, choice: SetupChoice | null) =>
  invoke<ImportResult>("studio_import_model", { path, mode, choice });
/** The note about local models, accepted. */
export const studioAcceptLocalNotice = () => invoke<StudioPrefs>("studio_accept_local_notice");
/** *Set it up yourself*: an installed model's files. Sends nothing. */
export const studioModelFiles = (genModelId: string) => invoke<ModelFiles>("studio_model_files", { genModelId });
/** *Set it up yourself*: an installed model set up with another recipe or other files, rewritten
 *  at once or by the download it starts (`downloadGroup`). */
export const studioSetModelFiles = (genModelId: string, choice: SetupChoice) =>
  invoke<SetModelFilesResult>("studio_set_model_files", { genModelId, choice });

// ---- LoRAs --------------------------------------------------------------------------------

/** The LoRAs, newest first. Sends nothing. */
export const studioLoras = () => invoke<Lora[]>("studio_loras");
/** Downloads a searched repository's LoRA file and returns its download group ID; the LoRA is
 *  added once its file is checked (`DownloadGroup.loraId`). */
export const studioLoraDownload = (repo: string, commit: string, file: string) =>
  invoke<string>("studio_lora_download", { repo, commit, file });
/** *Add a LoRA file*: the file copied into Studio's LoRA folder, with progress
 *  (`onImportProgress`). The same file added again gives the same LoRA. */
export const studioLoraImport = (path: string) => invoke<Lora>("studio_lora_import", { path });
/** Deletes a LoRA and its file, unless a run on this computer uses it. */
export const studioLoraDelete = (id: string) => invoke<void>("studio_lora_delete", { id });

// ---- Live preview, single-run lookup, and upscalers (0.7.0 C6 & C9) -----------------------

/** One run by ID (live or persisted); null if missing. */
export const studioRun = (runId: string) => invoke<Run | null>("studio_run", { runId });
/** Current forming preview PNG bytes for a running local picture job. */
export const studioRunPreview = (runId: string) => invoke<ArrayBuffer>("studio_run_preview", { runId });
/** Installed ESRGAN upscalers, newest first. */
export const studioUpscalers = () => invoke<Upscaler[]>("studio_upscalers");
/** Downloads an upscaler file from a searched Hugging Face repository. */
export const studioUpscalerDownload = (repo: string, commit: string, file: string) =>
  invoke<string>("studio_upscaler_download", { repo, commit, file });
/** Deletes an installed upscaler and its file. */
export const studioUpscalerDelete = (id: string) => invoke<void>("studio_upscaler_delete", { id });
/** Starts a local Make bigger (upscale) run for an existing picture output. */
export const studioUpscale = (outputId: string, scale: 2 | 4, upscalerId?: string | null) =>
  invoke<Run>("studio_upscale", { outputId, scale, upscalerId: upscalerId ?? null });

// ---- 0.8.0: Studio Remix workbench ---------------------------------------------------------

export const studioRemixListProjects = () => invoke<RemixProjectFull[]>("studio_remix_list_projects");

export const studioRemixCreateProject = (name: string, visualBible?: string, aspectRatio?: string) =>
  invoke<RemixProjectFull>("studio_remix_create_project", {
    name,
    visualBible: visualBible ?? null,
    aspectRatio: aspectRatio ?? null,
  });

export const studioRemixUpdateProject = (
  id: string,
  patch: { name?: string; visualBible?: string; aspectRatio?: string },
) =>
  invoke<RemixProject>("studio_remix_update_project", {
    id,
    name: patch.name ?? null,
    visualBible: patch.visualBible ?? null,
    aspectRatio: patch.aspectRatio ?? null,
  });

export const studioRemixDeleteProject = (id: string) => invoke<void>("studio_remix_delete_project", { id });

export const studioRemixAddIngredient = (input: {
  projectId: string;
  kind: RemixIngredientKind;
  role: RemixIngredientRole;
  name: string;
  refSha256: string;
  mime: string;
  outputId?: string | null;
}) =>
  invoke<RemixIngredient>("studio_remix_add_ingredient", {
    projectId: input.projectId,
    kind: input.kind,
    role: input.role,
    name: input.name,
    refSha256: input.refSha256,
    mime: input.mime,
    outputId: input.outputId ?? null,
  });

export const studioRemixUpdateIngredient = (
  id: string,
  patch: { name?: string; role?: RemixIngredientRole },
) =>
  invoke<RemixIngredient>("studio_remix_update_ingredient", {
    id,
    name: patch.name ?? null,
    role: patch.role ?? null,
  });

export const studioRemixDeleteIngredient = (id: string) => invoke<void>("studio_remix_delete_ingredient", { id });

export const studioRemixAddClip = (input: {
  projectId: string;
  position?: number | null;
  runId?: string | null;
  outputId: string;
  label?: string;
  trimStartMs?: number;
  trimEndMs?: number | null;
  muted?: boolean;
  notes?: string;
}) =>
  invoke<RemixClip>("studio_remix_add_clip", {
    projectId: input.projectId,
    position: input.position ?? null,
    runId: input.runId ?? null,
    outputId: input.outputId,
    label: input.label ?? null,
    trimStartMs: input.trimStartMs ?? null,
    trimEndMs: input.trimEndMs ?? null,
    muted: input.muted ?? null,
    notes: input.notes ?? null,
  });

export const studioRemixUpdateClip = (id: string, patch: UpdateRemixClipInput) =>
  invoke<RemixClip>("studio_remix_update_clip", { id, patch });

export const studioRemixReorderClips = (projectId: string, clipIds: string[]) =>
  invoke<RemixClip[]>("studio_remix_reorder_clips", { projectId, clipIds });

export const studioRemixRemoveClip = (id: string) => invoke<void>("studio_remix_remove_clip", { id });

export const studioRemixExportScene = (projectId: string, dirPath: string) =>
  invoke<RemixExportResult>("studio_remix_export_scene", { projectId, dirPath });

// ---- events -------------------------------------------------------------------------------

/** A run's new state, at most 4 per second per run. */
export function onStudioProgress(handler: (run: Run) => void): Promise<UnlistenFn> {
  return listen<Run>("studio-progress", (e) => handler(e.payload));
}
/** The Windows engine pack's download, at most every 300 ms, then once finished. */
export function onEngineProgress(handler: (p: EngineProgress) => void): Promise<UnlistenFn> {
  return listen<EngineProgress>("studio-engine-progress", (e) => handler(e.payload));
}
/** A model file's import, at most every 250 ms while it is read or copied, then once finished. */
export function onImportProgress(handler: (p: ImportProgress) => void): Promise<UnlistenFn> {
  return listen<ImportProgress>("studio-import-progress", (e) => handler(e.payload));
}
/** How many of the units a native drop's place is given in make one CSS pixel. Windows gives the
 *  place in the screen's pixels, and its `devicePixelRatio` counts the page's zoom. macOS (AppKit)
 *  and Linux (GTK) give it in points, whatever Tauri's type for it says, and WebKit leaves the zoom
 *  out of `devicePixelRatio`: the webview's width in points says how far the page is zoomed. */
async function dropScale(): Promise<number> {
  if (/Windows/.test(navigator.userAgent)) return window.devicePixelRatio || 1;
  try {
    const [{ getCurrentWebview }, { getCurrentWindow }] = await Promise.all([
      import("@tauri-apps/api/webview"),
      import("@tauri-apps/api/window"),
    ]);
    const [size, perPoint] = await Promise.all([getCurrentWebview().size(), getCurrentWindow().scaleFactor()]);
    const zoom = size.width / perPoint / window.innerWidth;
    return Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
  } catch {
    return 1;
  }
}

/** Files dropped on the window (Tauri's native drop): how many, and where, in CSS pixels from
 *  the webview's top left corner. */
export async function onNativeDrop(handler: (count: number, at: { x: number; y: number }) => void): Promise<UnlistenFn> {
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type !== "drop") return;
    const { paths, position } = e.payload;
    void dropScale().then((scale) => handler(paths.length, { x: position.x / scale, y: position.y / scale }));
  });
}
/** Closing the main window, or quitting, while a local job runs. */
export function onQuitRequested(handler: () => void): Promise<UnlistenFn> {
  return listen("studio-quit-requested", () => handler());
}
