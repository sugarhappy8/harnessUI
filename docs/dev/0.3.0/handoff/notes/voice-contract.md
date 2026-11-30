# Part 2: Voice

**Spec:** `docs/dev/0.3.0/voice-design.md`. Read the sections each task names.

**Maps (read the sections each task names; check line references against the code):**
- Code map: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-codemap.md`
- Engine facts at b12774: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-engine.md`
- Cloning check (may still be running when early tasks start): `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-clone.md`
- Real model files for tests, git-ignored: `/home/user/harnessUI/.cache/models/voice/` (Soprano, Kokoro and Tiny Voca pairs).

**Two lanes.** Tasks V1 to V10 are Rust and run one after another in the main checkout. Tasks W1 to W5 are the webview and run in a side checkout against the contract below, with the IPC layer mocked. Task X1 joins them.

**Privacy rule for every Voice task:** no log line, error `details`, or event may carry a path, a file name, a voice's name or any text to be spoken. Name things by id.

## The Voice contract

The webview's types live in `src/components/voice/types.ts`; the Rust DTOs in `src-tauri/src/voice/dto.rs` serialise to exactly these shapes (`#[serde(rename_all = "camelCase")]`, a Rust `Option` is `null`). `ErrorInfo` and `Licence` are the existing types (`src/lib/types.ts`, `src/components/studio/types.ts`).

```ts
export type CantRunReason = "noSpeechPart" | "newerEngine" | "songs" | "liveOnly" | "noBackbone" | "notRead";
export type VoiceVerdict =
  | { kind: "works"; family: string; familyName: string; clones: boolean; tried: boolean }
  | { kind: "cantRun"; reason: CantRunReason; projector: string | null };

export interface VoiceModel {                 // an installed voice model
  id: string;                                 // "catalog:<id>", "repo:<sha16>" or "local:<sha16>"
  name: string;
  family: string;                             // the projector type, e.g. "kokoro"
  familyName: string;                         // "Kokoro"
  clones: boolean;
  tried: boolean;
  voices: string[] | null;                    // built-in voices; null until the model has been loaded once
  defaultVoice: string | null;
  languages: string[];                        // language codes; empty when unknown
  sizeBytes: number;
  source: "catalog" | "search" | "import";
}
export interface SuggestedVoiceModel {
  catalogId: string; name: string; familyName: string; repo: string;
  clones: boolean; voicesNote: string; languagesNote: string; why: string;
  sizeBytes: number; licence: Licence;
  installedId: string | null;                 // the VoiceModel id when it is installed
  downloadGroup: string | null;               // the download group while it downloads
}
export interface VoiceModels { installed: VoiceModel[]; suggested: SuggestedVoiceModel[] }

export interface Voice {                      // a voice the person made
  id: string; name: string; language: string | null; transcript: string | null;
  seconds: number; createdAt: string;
}
export type VoiceChoice = { kind: "own"; voiceId: string } | { kind: "builtIn"; name: string } | { kind: "default" };

export interface VoiceClip {
  id: string; seq: number;                    // keep only an update with a higher seq
  text: string; firstLine: string;
  modelId: string | null; modelName: string;
  voiceLabel: string;                         // "Mira", "af_heart", "Mira, Tom", or "voice deleted"
  state: "working" | "done" | "stopped" | "failed";
  piecesDone: number; piecesTotal: number;
  seconds: number; error: ErrorInfo | null; notes: string[]; createdAt: string;
}
export interface VoiceClipsPage { clips: VoiceClip[]; next: string | null }

export interface VoicePrefs {
  prefsVersion: number; defaultModelId: string | null; defaultVoice: VoiceChoice;
  readAloud: boolean; readSpeed: number;      // 0.75 to 1.5
  keepLoadedMinutes: number;                  // 0 to 60, 0 = until quit
  runOn: "auto" | "processor"; folder: string | null;
}
export type VoicePrefsPatch = Partial<Omit<VoicePrefs, "prefsVersion">>;

export type ProcessorNote = "chatFillsCard" | "studioWorking" | "cardFailed";
export interface VoiceEngineStatus {
  state: "stopped" | "starting" | "ready" | "failed";
  modelId: string | null; onProcessor: boolean; note: ProcessorNote | null; error: ErrorInfo | null;
}

export interface ReferenceFile { index: number; name: string; seconds: number; peaks: number[]; error: string | null } // peaks: at most 1000 values from 0 to 1
export interface ReferencePart { file: number; start: number; end: number }  // seconds within that file
export interface ReferenceAnalysis { files: ReferenceFile[]; picked: ReferencePart[]; speechSeconds: number; problem: string | null }
export interface NewVoice { name: string; language: string | null; transcript: string | null; paths: string[]; parts: ReferencePart[]; consentVersion: number }
export interface Consent { version: number; text: string; warning: string }

export interface VoiceSearchResult { repo: string; downloads: number; likes: number; updated: string | null; licence: string | null; gated: boolean; verdict: VoiceVerdict | null } // null = not read yet
export interface VoicePair { backbone: string; mmproj: string; sizeBytes: number; label: string; fit: "comfortable" | "tight" | "tooBig" | "unknown" }
export interface VoiceRepoDetail { repo: string; revision: string; verdict: VoiceVerdict; pairs: VoicePair[]; chosen: number | null; licence: Licence | null; gated: boolean; installedId: string | null }
export interface VoiceFilesInspection { backbone: string | null; mmproj: string | null; verdict: VoiceVerdict; name: string; sizeBytes: number; insideModels: boolean }
```

Commands (`invoke` name, arguments in the webview's camelCase, result). Every command's first statement is `only_main_window(window.label())?;`.

| Command | Arguments | Result |
|---|---|---|
| `voice_models` | | `VoiceModels` |
| `voice_download_suggested` | `catalogId` | `string` (the download group) |
| `voice_model_prepare` | `id` | `VoiceModel` (loads it once so its voices are known) |
| `voice_model_delete` | `id` | |
| `voice_engine_status` | | `VoiceEngineStatus` |
| `voice_engine_stop` | | |
| `voice_prefs` | | `VoicePrefs` |
| `voice_set_prefs` | `patch: VoicePrefsPatch` | `VoicePrefs` |
| `voice_consent` | | `Consent` |
| `voice_voices` | | `Voice[]` |
| `voice_reference_analyze` | `paths: string[]` | `ReferenceAnalysis` |
| `voice_reference_preview` | `paths: string[]`, `parts: ReferencePart[]` | bytes (a WAV) |
| `voice_create_voice` | `voice: NewVoice` | `Voice` |
| `voice_rename_voice` | `id`, `name` | `Voice` |
| `voice_delete_voice` | `id` | |
| `voice_voice_reference` | `id` | bytes (a WAV) |
| `voice_clip_start` | `text`, `modelId`, `voice: VoiceChoice` | `VoiceClip` |
| `voice_clip_cancel` | `id` | |
| `voice_clips` | `before: string \| null` | `VoiceClipsPage` (30 a page, newest first) |
| `voice_clip_delete` | `id` | |
| `voice_clip_bytes` | `id` | bytes (a WAV) |
| `voice_clip_save_as` | `id`, `path` | |
| `voice_speak` | `requestId`, `text`, `modelId: string \| null`, `voice: VoiceChoice \| null` | bytes (a WAV); `null` means the defaults in the prefs |
| `voice_speak_cancel` | `requestId: string \| null` | (`null` cancels every read-aloud request) |
| `voice_search` | `text` | `VoiceSearchResult[]` |
| `voice_repo` | `repo` | `VoiceRepoDetail` |
| `voice_download_repo` | `repo`, `revision`, `backbone`, `mmproj` | `string` (the download group) |
| `voice_inspect_files` | `paths: string[]` | `VoiceFilesInspection` |
| `voice_add_files` | `backbone`, `mmproj`, `mode: "copy" \| "inPlace"` | `VoiceModel` |

Events to the main window: `voice-engine` (`VoiceEngineStatus`), `voice-clip` (`VoiceClip`), `voice-models-changed` (no payload: re-read `voice_models`). Download progress is the existing `download-progress` event; `DownloadGroupDto` gains `voiceModelId: string | null`.

Error codes the webview may test: `voice_no_model` (nothing installed, or the default is gone), `voice_not_cloning` (an own voice asked of a model that does not clone), `voice_engine_failed`, `voice_cancelled`, `voice_text_empty`, `voice_name_taken`, `voice_name_invalid`, `voice_consent_missing`, `voice_audio_too_short`, `voice_audio_unreadable`, `voice_cant_run`.

Words. Every sentence the webview shows is in a `VOICE` block of `src/lib/words.ts` and pinned in `src/lib/words.test.ts` (map 2.10). Rust error sentences are in `src-tauri/src/voice/errors.rs`, one function a sentence, in the style of `studio/errors.rs`.

---

