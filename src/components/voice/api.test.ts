// Voice's wire (0.3.0 Task W1): each wrapper sends the command the Voice contract names, with
// the contract's argument names, and each event wrapper listens for the contract's event. The
// Rust commands are built against the same contract, so a name changed here alone would only
// show when the two halves are joined.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NewVoice, ReferencePart, VoiceChoice, VoiceClip, VoiceEngineStatus } from "./types";

const core = vi.hoisted(() => ({ invoke: vi.fn<(name: string, args?: Record<string, unknown>) => Promise<unknown>>() }));
vi.mock("@tauri-apps/api/core", () => core);
const event = vi.hoisted(() => ({
  listen: vi.fn<(name: string, handler: (e: { payload: unknown }) => void) => Promise<() => void>>(),
}));
vi.mock("@tauri-apps/api/event", () => event);

const api = await import("./api");

const PARTS: ReferencePart[] = [{ file: 0, start: 1.5, end: 9 }];
const NEW_VOICE: NewVoice = {
  name: "Mira",
  language: "en",
  transcript: null,
  paths: ["/home/me/mira.wav"],
  parts: PARTS,
  consentVersion: 1,
};
const OWN: VoiceChoice = { kind: "own", voiceId: "voice-mira" };

/** Every command of the contract: its name, the call that sends it, and its arguments
 *  (`undefined`: it takes none). */
const COMMANDS: [name: string, send: () => Promise<unknown>, args: Record<string, unknown> | undefined][] = [
  ["voice_models", () => api.voiceModels(), undefined],
  ["voice_download_suggested", () => api.voiceDownloadSuggested("kokoro-82m"), { catalogId: "kokoro-82m" }],
  ["voice_model_prepare", () => api.voiceModelPrepare("catalog:kokoro-82m"), { id: "catalog:kokoro-82m" }],
  ["voice_model_delete", () => api.voiceModelDelete("catalog:kokoro-82m"), { id: "catalog:kokoro-82m" }],
  ["voice_engine_status", () => api.voiceEngineStatus(), undefined],
  ["voice_engine_stop", () => api.voiceEngineStop(), undefined],
  ["voice_prefs", () => api.voicePrefs(), undefined],
  ["voice_set_prefs", () => api.voiceSetPrefs({ readAloud: true, readSpeed: 1.25 }), { patch: { readAloud: true, readSpeed: 1.25 } }],
  ["voice_consent", () => api.voiceConsent(), undefined],
  ["voice_voices", () => api.voiceVoices(), undefined],
  ["voice_reference_analyze", () => api.voiceReferenceAnalyze(["/home/me/mira.wav"]), { paths: ["/home/me/mira.wav"] }],
  ["voice_reference_preview", () => api.voiceReferencePreview(["/home/me/mira.wav"], PARTS), { paths: ["/home/me/mira.wav"], parts: PARTS }],
  ["voice_reference_measure", () => api.voiceReferenceMeasure(["/home/me/mira.wav"], PARTS), { paths: ["/home/me/mira.wav"], parts: PARTS }],
  ["voice_reference_forget", () => api.voiceReferenceForget(), undefined],
  ["voice_create_voice", () => api.voiceCreateVoice(NEW_VOICE), { voice: NEW_VOICE }],
  ["voice_rename_voice", () => api.voiceRenameVoice("voice-mira", "Mira B"), { id: "voice-mira", name: "Mira B" }],
  ["voice_delete_voice", () => api.voiceDeleteVoice("voice-mira"), { id: "voice-mira" }],
  ["voice_voice_reference", () => api.voiceVoiceReference("voice-mira"), { id: "voice-mira" }],
  ["voice_clip_start", () => api.voiceClipStart("Hello.", "catalog:kokoro-82m", OWN), { text: "Hello.", modelId: "catalog:kokoro-82m", voice: OWN }],
  ["voice_clip_cancel", () => api.voiceClipCancel("clip-1"), { id: "clip-1" }],
  ["voice_clips", () => api.voiceClips(null), { before: null }],
  ["voice_clip", () => api.voiceClip("clip-1"), { id: "clip-1" }],
  ["voice_clip_delete", () => api.voiceClipDelete("clip-1"), { id: "clip-1" }],
  ["voice_clip_bytes", () => api.voiceClipBytes("clip-1"), { id: "clip-1" }],
  ["voice_clip_piece_bytes", () => api.voiceClipPieceBytes("clip-1", 0), { id: "clip-1", index: 0 }],
  ["voice_clip_save_as", () => api.voiceClipSaveAs("clip-1", "/home/me/hello.wav"), { id: "clip-1", path: "/home/me/hello.wav" }],
  ["voice_speak", () => api.voiceSpeak("req-1", "Hello.", null, null), { requestId: "req-1", text: "Hello.", modelId: null, voice: null }],
  ["voice_speak_cancel", () => api.voiceSpeakCancel(null), { requestId: null }],
  ["voice_folder_owner", () => api.voiceFolderOwner(), undefined],
  ["voice_use_folder_here", () => api.useVoiceFolderHere(), undefined],
  ["voice_book_open", () => api.voiceBookOpen("/home/me/book.epub"), { path: "/home/me/book.epub" }],
  ["voice_books", () => api.voiceBooks(), undefined],
  ["voice_book_update", () => api.voiceBookUpdate("book-1", { title: "New" }), { id: "book-1", patch: { title: "New" } }],
  ["voice_book_start", () => api.voiceBookStart("book-1"), { id: "book-1" }],
  ["voice_book_pause", () => api.voiceBookPause("book-1"), { id: "book-1" }],
  ["voice_book_resume", () => api.voiceBookResume("book-1"), { id: "book-1" }],
  ["voice_book_delete", () => api.voiceBookDelete("book-1"), { id: "book-1" }],
  ["voice_book_export", () => api.voiceBookExport("book-1", "/home/me/out"), { id: "book-1", folder: "/home/me/out" }],
  ["voice_search", () => api.voiceSearch("kokoro"), { text: "kokoro" }],
  ["voice_repo", () => api.voiceRepo("ggml-org/Kokoro-82M-GGUF"), { repo: "ggml-org/Kokoro-82M-GGUF" }],
  [
    "voice_download_repo",
    () => api.voiceDownloadRepo("ggml-org/Kokoro-82M-GGUF", "0123456789abcdef0123456789abcdef01234567", "Kokoro-82M-F32.gguf", "mmproj-Kokoro-82M-F16.gguf"),
    { repo: "ggml-org/Kokoro-82M-GGUF", revision: "0123456789abcdef0123456789abcdef01234567", backbone: "Kokoro-82M-F32.gguf", mmproj: "mmproj-Kokoro-82M-F16.gguf" },
  ],
  ["voice_inspect_files", () => api.voiceInspectFiles(["/home/me/a.gguf", "/home/me/mmproj-a.gguf"]), { paths: ["/home/me/a.gguf", "/home/me/mmproj-a.gguf"] }],
  ["voice_add_files", () => api.voiceAddFiles("/home/me/a.gguf", "/home/me/mmproj-a.gguf", "inPlace"), { backbone: "/home/me/a.gguf", mmproj: "/home/me/mmproj-a.gguf", mode: "inPlace" }],
];

beforeEach(() => {
  vi.clearAllMocks();
  core.invoke.mockResolvedValue(undefined);
  event.listen.mockResolvedValue(() => undefined);
});

describe("Voice's commands", () => {
  it.each(COMMANDS)("%s is sent by name with the contract's arguments", async (name, send, args) => {
    await send();
    expect(core.invoke).toHaveBeenCalledTimes(1);
    expect(core.invoke.mock.calls[0]).toEqual(args === undefined ? [name] : [name, args]);
  });

  it("a read of a second page sends the cursor the page before gave", async () => {
    await api.voiceClips("2026-11-30T09:00:00Z|clip-1");
    expect(core.invoke).toHaveBeenLastCalledWith("voice_clips", { before: "2026-11-30T09:00:00Z|clip-1" });
  });

  it("gives back what the command answered", async () => {
    core.invoke.mockResolvedValueOnce("voice-group-1");
    await expect(api.voiceDownloadSuggested("kokoro-82m")).resolves.toBe("voice-group-1");
  });
});

/** The app's own source files of Voice (not their tests or test helpers), by path from here. */
function voiceSources(): Record<string, string> {
  const here = dirname(fileURLToPath(import.meta.url));
  const files = readdirSync(here)
    .filter((f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f))
    .map((f) => join(here, f));
  files.push(join(here, "../../store/voice.ts"));
  return Object.fromEntries(files.map((f) => [f.slice(here.length + 1), readFileSync(f, "utf8")]));
}

describe("the wrapper file", () => {
  it("has one wrapper for every command of the contract and sends no other command", () => {
    const source = voiceSources()["api.ts"] ?? "";
    const sent = [...source.matchAll(/invoke(?:<[^>]*>)?\(\s*"([a-z_]+)"/g)].map((m) => m[1]);
    expect(sent.sort()).toEqual(COMMANDS.map(([name]) => name).sort());
    expect(sent).toHaveLength(43);
  });

  it("is the only Voice file that reaches the backend", () => {
    const reaching = Object.entries(voiceSources())
      .filter(([, source]) => /@tauri-apps\/api\/(core|event)["']/.test(source.replace(/import type [^;]+;/g, "")))
      .map(([file]) => file);
    expect(reaching).toEqual(["api.ts"]);
  });
});

describe("Voice's events", () => {
  /** What the wrapper listens for, and the handler Tauri would call. */
  function listened(): { name: string; fire: (payload: unknown) => void } {
    const [name, handler] = event.listen.mock.calls[0]!;
    return { name, fire: (payload) => handler({ payload }) };
  }

  it("voice-engine gives the engine's status", async () => {
    const handler = vi.fn();
    await api.onVoiceEngine(handler);
    const status: VoiceEngineStatus = { state: "ready", modelId: "catalog:kokoro-82m", onProcessor: true, note: "studioWorking", error: null, behindClip: false };
    expect(listened().name).toBe("voice-engine");
    listened().fire(status);
    expect(handler).toHaveBeenCalledWith(status);
  });

  it("voice-clip gives the clip", async () => {
    const handler = vi.fn();
    await api.onVoiceClip(handler);
    expect(listened().name).toBe("voice-clip");
    const clip = { id: "clip-1", seq: 2 } as VoiceClip;
    listened().fire(clip);
    expect(handler).toHaveBeenCalledWith(clip);
  });

  it("voice-models-changed carries nothing: it only says to read the models again", async () => {
    const handler = vi.fn();
    await api.onVoiceModelsChanged(handler);
    expect(listened().name).toBe("voice-models-changed");
    listened().fire(null);
    expect(handler).toHaveBeenCalledWith();
  });

  it("gives back what stops listening", async () => {
    const unlisten = vi.fn();
    event.listen.mockResolvedValueOnce(unlisten);
    const stop = await api.onVoiceEngine(() => undefined);
    stop();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });
});
