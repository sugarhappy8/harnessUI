// Voice's records for tests and for the preview harness (0.3.0 Task W1), in the shapes of the
// Voice contract (../types.ts): the four suggested models of design 6.3, Kokoro and Qwen3-TTS as
// installed models, two voices a person made, the preferences as they start, the engine at rest,
// and a clip in each state. Made up by hand until the Rust side writes a fixture (Task X1).
// Task W2 adds a model of each kind of voices, as the real engine has them: many named voices
// (Kokoro), one voice named "default" and cloning (Chatterbox Turbo), no voice of its own and
// cloning (Qwen3-TTS, once loaded), one voice and no cloning (Soprano).
// Task W3 adds what reading a person's recordings answers (`analysis`) and the consent statement.
// Task W5 adds what a Hugging Face search finds (`RESULTS`: one of each verdict), a repository's
// page (`repoDetail`) and what reading a person's model files finds (`inspection`).
import type { DownloadGroup } from "../../../lib/types";
import { kokoroVoiceName } from "../../../lib/voiceNames";
import type { Licence } from "../../studio/types";
import type {
  Consent,
  ReferenceAnalysis,
  SuggestedVoiceModel,
  Voice,
  VoiceClip,
  VoiceDownloadGroup,
  VoiceEngineStatus,
  VoiceFilesInspection,
  VoiceModel,
  VoiceModels,
  VoicePrefs,
  VoiceRepoDetail,
  VoiceSearchResult,
} from "../types";

export const APACHE: Licence = {
  id: "apache-2.0",
  name: "Apache License 2.0",
  url: "https://www.apache.org/licenses/LICENSE-2.0",
  sha256: "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
  badge: "green",
  commercial: "yes",
  revenueLimitUsd: null,
  plainWords: "Free for any use, including commercial.",
  obligations: ["Keep the licence and copyright notices with the files."],
};

export const MIT: Licence = {
  id: "mit",
  name: "MIT License",
  url: "https://opensource.org/license/mit",
  sha256: "c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4",
  badge: "green",
  commercial: "yes",
  revenueLimitUsd: null,
  plainWords: "Free for any use, including commercial.",
  obligations: ["Keep the licence and copyright notice with the files."],
};

/** The four suggested models (design 6.3), none installed, none downloading. */
export const SUGGESTED: SuggestedVoiceModel[] = [
  {
    catalogId: "kokoro-82m",
    name: "Kokoro 82M",
    familyName: "Kokoro",
    repo: "ggml-org/Kokoro-82M-GGUF",
    clones: false,
    talk: false,
    voicesNote: "54 voices",
    languagesNote: "English",
    why: "Reading aloud: 54 voices, fast on any computer",
    sizeBytes: 270_000_000,
    licence: APACHE,
    installedId: null,
    downloadGroup: null,
  },
  {
    catalogId: "soprano-1.1-80m",
    name: "Soprano 1.1 80M",
    familyName: "Soprano",
    repo: "ggml-org/Soprano-1.1-80M-GGUF",
    clones: false,
    talk: false,
    voicesNote: "One voice",
    languagesNote: "English",
    why: "The smallest and fastest, one voice",
    sizeBytes: 145_742_432,
    licence: APACHE,
    installedId: null,
    downloadGroup: null,
  },
  {
    catalogId: "qwen3-tts-1.7b-base",
    name: "Qwen3-TTS 1.7B Base",
    familyName: "Qwen3-TTS",
    repo: "ggml-org/Qwen3-TTS-12Hz-1.7B-Base-GGUF",
    clones: true,
    talk: false,
    voicesNote: "Clones your own voices",
    languagesNote: "10 languages",
    why: "Cloning your own voices, 10 languages",
    sizeBytes: 1_500_000_000,
    licence: APACHE,
    installedId: null,
    downloadGroup: null,
  },
  {
    catalogId: "chatterbox-turbo",
    name: "Chatterbox Turbo",
    familyName: "Chatterbox",
    repo: "ggml-org/chatterbox-turbo-GGUF",
    clones: true,
    talk: false,
    voicesNote: "Clones your own voices",
    languagesNote: "English",
    why: "Cloning in English, lighter than Qwen3-TTS",
    sizeBytes: 1_000_000_000,
    licence: MIT,
    installedId: null,
    downloadGroup: null,
  },
];

/** Kokoro, installed from the catalog and loaded once, so its voices are known. */
export const KOKORO: VoiceModel = {
  id: "catalog:kokoro-82m",
  name: "Kokoro 82M",
  family: "kokoro",
  familyName: "Kokoro",
  clones: false,
  tried: true,
  voices: ["af_heart", "af_bella", "af_nicole", "am_adam", "am_michael", "bf_emma", "bm_george"],
  defaultVoice: "af_heart",
  languages: ["en"],
  sizeBytes: 270_000_000,
  source: "catalog",
};

/** Qwen3-TTS, installed and never loaded: a cloning model with no built-in voices known yet. */
export const QWEN: VoiceModel = {
  id: "catalog:qwen3-tts-1.7b-base",
  name: "Qwen3-TTS 1.7B Base",
  family: "qwen3tts_gen",
  familyName: "Qwen3-TTS",
  clones: true,
  tried: true,
  voices: null,
  defaultVoice: null,
  languages: ["zh", "en", "de", "it", "pt", "es", "ja", "ko", "fr", "ru"],
  sizeBytes: 1_500_000_000,
  source: "catalog",
};

/** Qwen3-TTS loaded once: it clones, and has no voice of its own (without one of the person's
 *  it would speak in a voice that changes with every clip). */
export const QWEN_READY: VoiceModel = { ...QWEN, voices: [], defaultVoice: null };

/** Chatterbox Turbo, loaded once: it clones, and has one voice of its own, named "default". */
export const CHATTERBOX: VoiceModel = {
  id: "catalog:chatterbox-turbo",
  name: "Chatterbox Turbo",
  family: "chatterbox",
  familyName: "Chatterbox",
  clones: true,
  tried: true,
  voices: ["default"],
  defaultVoice: "default",
  languages: ["en"],
  sizeBytes: 1_000_000_000,
  source: "catalog",
};

/** Soprano, loaded once: one voice with no name, and no cloning. There is nothing to pick. */
export const SOPRANO: VoiceModel = {
  id: "catalog:soprano-1.1-80m",
  name: "Soprano 1.1 80M",
  family: "soprano",
  familyName: "Soprano",
  clones: false,
  tried: true,
  voices: [],
  defaultVoice: null,
  languages: ["en"],
  sizeBytes: 145_742_432,
  source: "catalog",
};

/** The models as Voice reads them: `installed` on this computer, and the suggested ones marked
 *  installed where they are. */
export function models(installed: VoiceModel[] = [], patch: Record<string, Partial<SuggestedVoiceModel>> = {}): VoiceModels {
  return {
    installed,
    suggested: SUGGESTED.map((s) => ({
      ...s,
      installedId: installed.find((m) => m.id === `catalog:${s.catalogId}`)?.id ?? null,
      ...patch[s.catalogId],
    })),
  };
}

export const VOICES: Voice[] = [
  { id: "voice-mira", name: "Mira", language: "en", transcript: "The quick brown fox jumps over the lazy dog.", seconds: 18.4, createdAt: "2026-11-28T10:12:00Z" },
  { id: "voice-tom", name: "Tom", language: null, transcript: null, seconds: 12.1, createdAt: "2026-11-29T16:40:00Z" },
];

/** The preferences as they start: no default model, the model's own voice, read aloud off. */
export const PREFS: VoicePrefs = {
  prefsVersion: 1,
  defaultModelId: null,
  defaultVoice: { kind: "default" },
  readAloud: false,
  readSpeed: 1,
  keepLoadedMinutes: 5,
  runOn: "auto",
  folder: null,
  talkPause: "normal",
  voiceNamesHintClosed: false,
  readOn: null,
};

/** The voice engine at rest. */
export const ENGINE: VoiceEngineStatus = { state: "stopped", modelId: null, onProcessor: false, note: null, error: null, behindClip: false };

/** A finished clip; `patch` makes it another one. */
export function clip(patch: Partial<VoiceClip> = {}): VoiceClip {
  return {
    id: "clip-1",
    seq: 1,
    text: "Good morning. Here is the news for today.",
    firstLine: "Good morning. Here is the news for today.",
    modelId: KOKORO.id,
    modelName: KOKORO.name,
    voiceLabel: "af_heart",
    state: "done",
    piecesDone: 2,
    piecesTotal: 2,
    seconds: 4.2,
    error: null,
    notes: [],
    createdAt: "2026-11-30T09:00:00Z",
    ...patch,
  };
}

/** A clip in each state, newest first, as `voice_clips` pages them. */
export const CLIPS: VoiceClip[] = [
  clip({
    id: "clip-4",
    seq: 3,
    text: "Mira: Where were you?\nTom: I missed the last train, so I walked along the river.",
    firstLine: "Mira: Where were you?",
    modelId: QWEN.id,
    modelName: QWEN.name,
    voiceLabel: "Mira, Tom",
    state: "working",
    piecesDone: 3,
    piecesTotal: 12,
    seconds: 9.5,
    createdAt: "2026-11-30T09:30:00Z",
  }),
  clip({ id: "clip-3", seq: 9, firstLine: "Chapter one. The house stood at the end of the lane.", text: "Chapter one. The house stood at the end of the lane.", voiceLabel: "bm_george", seconds: 6.8, createdAt: "2026-11-30T09:20:00Z" }),
  clip({
    id: "clip-2",
    seq: 7,
    firstLine: "Bob: This line has no voice of its own.",
    text: "Bob: This line has no voice of its own.\nAnd the rest was stopped before it was made.",
    voiceLabel: "Mira",
    modelId: QWEN.id,
    modelName: QWEN.name,
    state: "stopped",
    piecesDone: 1,
    piecesTotal: 2,
    seconds: 3.1,
    notes: ["No voice called 'Bob'"],
    createdAt: "2026-11-30T09:10:00Z",
  }),
  clip({
    id: "clip-1",
    seq: 5,
    firstLine: "A long story that could not be finished.",
    text: "A long story that could not be finished.",
    voiceLabel: "voice deleted",
    state: "failed",
    piecesDone: 0,
    piecesTotal: 4,
    seconds: 0,
    error: {
      code: "voice_engine_failed",
      message: "The voice engine stopped while it was speaking.",
      nextStep: "Make it again. If it keeps happening, try a smaller model.",
      details: "llama-server exited with status 1",
    },
    createdAt: "2026-11-30T09:00:00Z",
  }),
];

/** Kokoro's download, 81 MB of 270 MB done at 9 MB/s: 21 s left. */
export function download(patch: Partial<VoiceDownloadGroup> = {}): DownloadGroup {
  const group: VoiceDownloadGroup = {
    id: "voice-group-1",
    repo: "ggml-org/Kokoro-82M-GGUF",
    label: "Kokoro 82M",
    fileCount: 2,
    bytesDone: 81_000_000,
    bytesTotal: 270_000_000,
    status: "downloading",
    error: null,
    bytesPerSecond: 9_000_000,
    unverified: false,
    checking: false,
    voiceModelId: KOKORO.id,
    ...patch,
  };
  return group;
}

/** Why a recording could not be read, as the backend says it of an Ogg file (the broken one is
 *  "voice-memo.ogg": it may hold Opus sound, which is not read; `errors::FILE_OGG_UNREADABLE`). */
export const UNREADABLE =
  "This file can't be read. It may be damaged, or its sound may be Opus, which isn't read. Use MP3, WAV or FLAC.";

/** A file's sound as peaks from 0 to 1: speech in bursts, with quiet between them. */
export function peaks(seed: number, count = 420): number[] {
  return Array.from({ length: count }, (_, i) => {
    const quiet = (i + seed * 13) % 60 > 47;
    const level = 0.2 + 0.75 * Math.abs(Math.sin(i * 0.37 + seed) * Math.cos(i * 0.11 + seed * 2));
    return Math.round((quiet ? level * 0.08 : level) * 1000) / 1000;
  });
}

/** What `voice_reference_analyze` answers for `paths` (Task W3): a file whose name has "memo" in
 *  it could not be read; every other one is 42 seconds long. The clearest speech is picked in
 *  the first file read: 3.7 s and 5.5 s, 9.2 s in all. `speechSeconds` is the speech found in
 *  all the files read. */
export function analysis(paths: string[], speechSeconds = 42): ReferenceAnalysis {
  const files = paths.map((path, index) => {
    const name = path.split(/[\\/]/).pop() ?? path;
    const broken = name.includes("memo");
    return { index, name, seconds: broken ? 0 : 42, peaks: broken ? [] : peaks(index), error: broken ? UNREADABLE : null };
  });
  const first = files.find((f) => f.error === null);
  return {
    files,
    picked: first
      ? [
          { file: first.index, start: 2.4, end: 6.1 },
          { file: first.index, start: 8, end: 13.5 },
        ]
      : [],
    speechSeconds: first ? speechSeconds : 0,
    problem: null,
  };
}

/** The consent statement, as the backend words it (`voice_consent`). */
export const CONSENT: Consent = {
  version: 1,
  text: "This is my voice, or I have the speaker's permission to clone it. I won't use it to pretend to be someone or to deceive people.",
  warning: "Cloning a public figure, or anyone who has not agreed, is not allowed.",
};

/** What a Hugging Face search finds (Task W5): a model that clones, one with built-in voices, one
 *  with one voice, a family the engine lists but this app has not run, one that makes songs, a
 *  gated one, and one whose files are still being read. */
export const RESULTS: VoiceSearchResult[] = [
  {
    repo: "ggml-org/chatterbox-turbo-GGUF",
    downloads: 48_210,
    likes: 312,
    updated: "2026-11-20T10:00:00Z",
    licence: "mit",
    gated: false,
    verdict: { kind: "works", family: "chatterbox", familyName: "Chatterbox", clones: true, tried: true },
  },
  {
    repo: "ggml-org/tiny-voca-GGUF",
    downloads: 2_140,
    likes: 41,
    updated: "2026-10-30T10:00:00Z",
    licence: "apache-2.0",
    gated: false,
    verdict: { kind: "works", family: "tiny_voca", familyName: "Tiny Voca", clones: false, tried: true },
  },
  {
    repo: "ggml-org/Soprano-1.1-80M-GGUF",
    downloads: 9_800,
    likes: 120,
    updated: "2026-11-02T10:00:00Z",
    licence: "apache-2.0",
    gated: false,
    verdict: { kind: "works", family: "soprano", familyName: "Soprano", clones: false, tried: true },
  },
  {
    repo: "ggml-org/ZONOS3-Mini-GGUF",
    downloads: 1_020,
    likes: 33,
    updated: "2026-11-25T10:00:00Z",
    licence: "apache-2.0",
    gated: false,
    verdict: { kind: "works", family: "zonos3_gen", familyName: "ZONOS3", clones: true, tried: false },
  },
  {
    repo: "ggml-org/YuE2-GGUF",
    downloads: 640,
    likes: 18,
    updated: "2026-09-14T10:00:00Z",
    licence: null,
    gated: false,
    verdict: { kind: "cantRun", reason: "songs", projector: "yue2_gen" },
  },
  {
    repo: "someone/voice-experiments-GGUF",
    downloads: 75,
    likes: 2,
    updated: null,
    licence: null,
    gated: true,
    verdict: null,
  },
  {
    repo: "someone/new-voice-GGUF",
    downloads: 12,
    likes: 1,
    updated: null,
    licence: "other",
    gated: false,
    verdict: null,
  },
];

/** A repository's page (`voice_repo`): Chatterbox Turbo, two pairs of files, the smaller chosen. */
export function repoDetail(patch: Partial<VoiceRepoDetail> = {}): VoiceRepoDetail {
  return {
    repo: "ggml-org/chatterbox-turbo-GGUF",
    revision: "3f1c0de2a9b84e7f6a5d4c3b2a1908f7e6d5c4b3",
    verdict: { kind: "works", family: "chatterbox", familyName: "Chatterbox", clones: true, tried: true },
    pairs: [
      {
        backbone: "chatterbox-turbo-Q4_K_M.gguf",
        mmproj: "mmproj-chatterbox-turbo-F16.gguf",
        sizeBytes: 640_000_000,
        label: "Q4_K_M",
        fit: "comfortable",
        installedId: null,
      },
      {
        backbone: "chatterbox-turbo-Q8_0.gguf",
        mmproj: "mmproj-chatterbox-turbo-F16.gguf",
        sizeBytes: 1_000_000_000,
        label: "Q8_0",
        fit: "tight",
        installedId: null,
      },
    ],
    chosen: 0,
    licence: MIT,
    gated: false,
    ...patch,
  };
}

/** What reading a person's model files finds (`voice_inspect_files`): Kokoro's two files, side by
 *  side in the Downloads folder, outside the models folder. */
export function inspection(patch: Partial<VoiceFilesInspection> = {}): VoiceFilesInspection {
  return {
    backbone: "/home/me/Downloads/kokoro/Kokoro-82M-F32.gguf",
    mmproj: "/home/me/Downloads/kokoro/mmproj-Kokoro-82M-F16.gguf",
    verdict: { kind: "works", family: "kokoro", familyName: "Kokoro", clones: false, tried: true },
    name: "Kokoro 82M F32",
    sizeBytes: 270_000_000,
    insideModels: false,
    ...patch,
  };
}

/** [0.7.0 C11.1] How a Kokoro voice id reads in the picker: its friendly name. */
export const kokoroName = (id: string): string => kokoroVoiceName(id) ?? id;

/** Kokoro's built-in voices as the picker and Settings list them. */
export const KOKORO_VOICE_NAMES: string[] = (KOKORO.voices ?? []).map(kokoroName);
