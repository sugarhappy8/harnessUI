// Voice's commands and events (0.3.0): one wrapper per command of the Voice contract
// (src-tauri/src/voice/commands.rs), in the contract's order, and the three events. Argument
// names are the Rust parameters' in camelCase, as Tauri reads them. This is the only Voice file
// that calls `invoke` or `listen`. Only Get models' search and a repository's page
// (`voiceSearch`, `voiceRepo`) and the downloads (`voiceDownloadSuggested`, `voiceDownloadRepo`)
// send anything anywhere: to Hugging Face, on a click. The voice engine listens on this computer
// only, and only Rust talks to it.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Consent,
  NewVoice,
  ReferenceAnalysis,
  ReferencePart,
  Voice,
  VoiceBook,
  VoiceBookUpdatePatch,
  VoiceChoice,
  VoiceClip,
  VoiceClipDeleted,
  VoiceClipsPage,
  VoiceEngineStatus,
  VoiceFilesInspection,
  VoiceFolderOwner,
  VoiceModel,
  VoiceModels,
  VoicePrefs,
  VoicePrefsPatch,
  VoiceRepoDetail,
  VoiceSearchResult,
} from "./types";

// ---- models -------------------------------------------------------------------------------

/** The installed voice models and the suggested ones. Sends nothing. */
export const voiceModels = () => invoke<VoiceModels>("voice_models");
/** Downloads a suggested model (its two files, as one download group) and returns the group's
 *  id. Pause, Resume and Cancel are the app's own download commands. */
export const voiceDownloadSuggested = (catalogId: string) =>
  invoke<string>("voice_download_suggested", { catalogId });
/** Loads a model once, so its built-in voices are known. */
export const voiceModelPrepare = (id: string) => invoke<VoiceModel>("voice_model_prepare", { id });
export const voiceModelDelete = (id: string) => invoke<void>("voice_model_delete", { id });

// ---- the engine and the preferences -------------------------------------------------------

export const voiceEngineStatus = () => invoke<VoiceEngineStatus>("voice_engine_status");
export const voiceEngineStop = () => invoke<void>("voice_engine_stop");
/** Settings → Voice. */
export const voicePrefs = () => invoke<VoicePrefs>("voice_prefs");
/** Changes only the fields `patch` sends. */
export const voiceSetPrefs = (patch: VoicePrefsPatch) => invoke<VoicePrefs>("voice_set_prefs", { patch });
/** [0.7.0 D8.3] Checks ownership state of the Voice folder. */
export const voiceFolderOwner = () => invoke<VoiceFolderOwner>("voice_folder_owner");
/** [0.7.0 D8.3] Intentionally claims the current Voice folder for this install. */
export const useVoiceFolderHere = () => invoke<void>("voice_use_folder_here");

// ---- the person's voices ------------------------------------------------------------------

/** The statement a person confirms before a voice is made from audio, with its version. */
export const voiceConsent = () => invoke<Consent>("voice_consent");
/** The voices the person made. */
export const voiceVoices = () => invoke<Voice[]>("voice_voices");
/** The audio files chosen for a new voice, decoded: each file's waveform and the clearest
 *  speech picked from them. */
export const voiceReferenceAnalyze = (paths: string[]) =>
  invoke<ReferenceAnalysis>("voice_reference_analyze", { paths });
/** *Play the reference*: exactly what the engine will hear, as a WAV. */
export const voiceReferencePreview = (paths: string[], parts: ReferencePart[]) =>
  invoke<ArrayBuffer>("voice_reference_preview", { paths, parts });
/** *Choose the clip*'s count (Task RW3): how many seconds of `parts` the reference keeps once
 *  the silence at its two ends is trimmed. Next and *Play the reference* go by it. */
export const voiceReferenceMeasure = (paths: string[], parts: ReferencePart[]) =>
  invoke<number>("voice_reference_measure", { paths, parts });
/** *Make a voice* closed without a voice saved (Task RW4): the backend lets go of the sound it
 *  read from the recordings now, instead of keeping it until the app quits. */
export const voiceReferenceForget = () => invoke<void>("voice_reference_forget");
export const voiceCreateVoice = (voice: NewVoice) => invoke<Voice>("voice_create_voice", { voice });
export const voiceRenameVoice = (id: string, name: string) => invoke<Voice>("voice_rename_voice", { id, name });
export const voiceDeleteVoice = (id: string) => invoke<void>("voice_delete_voice", { id });
/** A saved voice's reference clip, as a WAV. */
export const voiceVoiceReference = (id: string) => invoke<ArrayBuffer>("voice_voice_reference", { id });

// ---- clips --------------------------------------------------------------------------------

/** Create: records the clip and starts speaking it; its progress comes as `voice-clip`. */
export const voiceClipStart = (text: string, modelId: string, voice: VoiceChoice) =>
  invoke<VoiceClip>("voice_clip_start", { text, modelId, voice });
/** Cancel: what was made so far is kept as a shorter clip. */
export const voiceClipCancel = (id: string) => invoke<void>("voice_clip_cancel", { id });
/** One page of clips, newest first, 30 a page, after `before` (the page before's `next`). */
export const voiceClips = (before: string | null) => invoke<VoiceClipsPage>("voice_clips", { before });
/** One clip by ID (0.7.0 C6), or null if deleted. */
export const voiceClip = (id: string) => invoke<VoiceClip | null>("voice_clip", { id });
/** Deletes a clip's row and its sound file in the Voice folder, and says what became of the file. */
export const voiceClipDelete = (id: string) => invoke<VoiceClipDeleted>("voice_clip_delete", { id });
/** A clip's sound, as a WAV, for a `blob:` URL. */
export const voiceClipBytes = (id: string) => invoke<ArrayBuffer>("voice_clip_bytes", { id });
/** [0.7.0 C11] A single completed piece's WAV while a clip is still being made. */
export const voiceClipPieceBytes = (id: string, index: number) =>
  invoke<ArrayBuffer>("voice_clip_piece_bytes", { id, index });
/** *Save as…*: copies the clip to the file chosen in the save dialog. */
export const voiceClipSaveAs = (id: string, path: string) => invoke<void>("voice_clip_save_as", { id, path });

// ---- reading aloud ------------------------------------------------------------------------

/** Speaks `text` and returns the WAV; nothing is kept. `null` for the model or the voice means
 *  the defaults in the preferences. */
export const voiceSpeak = (requestId: string, text: string, modelId: string | null, voice: VoiceChoice | null) =>
  invoke<ArrayBuffer>("voice_speak", { requestId, text, modelId, voice });
/** Stops a read-aloud request; `null` stops every one. */
export const voiceSpeakCancel = (requestId: string | null) => invoke<void>("voice_speak_cancel", { requestId });

// ---- long documents / audiobooks (0.7.0 C21) ----------------------------------------------

export const voiceBookOpen = (path: string) => invoke<VoiceBook>("voice_book_open", { path });
export const voiceBooks = () => invoke<VoiceBook[]>("voice_books");
export const voiceBookUpdate = (id: string, patch: VoiceBookUpdatePatch) =>
  invoke<VoiceBook>("voice_book_update", { id, patch });
export const voiceBookStart = (id: string) => invoke<VoiceBook>("voice_book_start", { id });
export const voiceBookPause = (id: string) => invoke<VoiceBook>("voice_book_pause", { id });
export const voiceBookResume = (id: string) => invoke<VoiceBook>("voice_book_resume", { id });
export const voiceBookDelete = (id: string) => invoke<void>("voice_book_delete", { id });
export const voiceBookExport = (id: string, folder: string) => invoke<number>("voice_book_export", { id, folder });

// ---- Get models ---------------------------------------------------------------------------

/** A Hugging Face search for voice models, on Search or Enter. */
export const voiceSearch = (text: string) => invoke<VoiceSearchResult[]>("voice_search", { text });
/** A repository's pairs of files at its latest commit, when one result is opened. */
export const voiceRepo = (repo: string) => invoke<VoiceRepoDetail>("voice_repo", { repo });
/** Downloads a repository's pair of files and returns the download group's id. */
export const voiceDownloadRepo = (repo: string, revision: string, backbone: string, mmproj: string) =>
  invoke<string>("voice_download_repo", { repo, revision, backbone, mmproj });
/** *Add a model file*, once chosen: what the files are, from their headers. Sends nothing. */
export const voiceInspectFiles = (paths: string[]) => invoke<VoiceFilesInspection>("voice_inspect_files", { paths });
/** *Add*: the two files copied into the models folder, or used where they are. */
export const voiceAddFiles = (backbone: string, mmproj: string, mode: "copy" | "inPlace") =>
  invoke<VoiceModel>("voice_add_files", { backbone, mmproj, mode });

// ---- events -------------------------------------------------------------------------------

/** The voice engine's status, on every change. */
export function onVoiceEngine(handler: (status: VoiceEngineStatus) => void): Promise<UnlistenFn> {
  return listen<VoiceEngineStatus>("voice-engine", (e) => handler(e.payload));
}
/** A clip's new state; of two copies, the one with the higher `seq` is newer. */
export function onVoiceClip(handler: (clip: VoiceClip) => void): Promise<UnlistenFn> {
  return listen<VoiceClip>("voice-clip", (e) => handler(e.payload));
}
/** [0.7.0 C21] An audiobook's updated state. */
export function onVoiceBook(handler: (book: VoiceBook) => void): Promise<UnlistenFn> {
  return listen<VoiceBook>("voice-book", (e) => handler(e.payload));
}
/** A voice model was added or removed: read `voiceModels` again. It carries nothing. */
export function onVoiceModelsChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("voice-models-changed", () => handler());
}
