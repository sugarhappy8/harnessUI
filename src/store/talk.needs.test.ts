// Talk's needs with the real voice and dictation stores and their followers, the app's downloads
// as the backend says them (0.4.1 final review): a voice model downloaded from Talk's list lets
// Talk start by itself, whether or not Voice was ever opened (I-2); the speech model downloaded
// from it leaves no "ready" line behind under the box (M-1).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DownloadGroup } from "../lib/types";

const h = vi.hoisted(() => ({ heard: new Set<(g: unknown) => void>() }));
vi.mock("../lib/ipc", () => ({
  isTauri: () => true,
  onDownloadProgress: vi.fn(async (cb: (g: unknown) => void) => {
    h.heard.add(cb);
    return () => void h.heard.delete(cb);
  }),
  listDownloads: vi.fn(async () => []),
  getChat: vi.fn(),
  listChats: vi.fn(async () => []),
  sendMessage: vi.fn(),
  stopGeneration: vi.fn(async () => undefined),
}));
vi.mock("../components/voice/api");

const api = await import("../components/voice/api");
const { KOKORO, models } = await import("../components/voice/testing/fixtures");
const { setListenerFactory } = await import("../lib/talk/listener");
const { useApp } = await import("./app");
const { setDictateApi, useDictate } = await import("./dictate");
const { DICTATE } = await import("../lib/words");
const { useStudio } = await import("./studio");
const { followVoice, useVoice } = await import("./voice");
const { useTalk } = await import("./talk");

/** The backend says how a download is going. */
function progress(g: DownloadGroup) {
  for (const cb of [...h.heard]) cb(g);
}

async function flush() {
  for (let i = 0; i < 50; i++) await Promise.resolve();
}

/** Whether the backend lists Kokoro as installed yet. */
let installed = false;
let unfollow: () => void = () => undefined;
let opened = 0;

function done(): DownloadGroup & { voiceModelId: string } {
  return {
    id: "vg1",
    repo: "ggml-org/Kokoro-82M-GGUF",
    label: "Kokoro",
    fileCount: 2,
    bytesDone: 270_000_000,
    bytesTotal: 270_000_000,
    status: "done",
    error: null,
    bytesPerSecond: null,
    unverified: false,
    voiceModelId: KOKORO.id,
  };
}

beforeEach(async () => {
  installed = false;
  opened = 0;
  vi.mocked(api.onVoiceEngine).mockResolvedValue(() => undefined);
  vi.mocked(api.onVoiceClip).mockResolvedValue(() => undefined);
  vi.mocked(api.onVoiceModelsChanged).mockResolvedValue(() => undefined);
  vi.mocked(api.voiceModels).mockImplementation(async () => (installed ? models([KOKORO]) : models([], { "kokoro-82m": { downloadGroup: "vg1" } })));
  vi.mocked(api.voiceDownloadSuggested).mockResolvedValue("vg1");
  // Voice was never opened this session: nothing has read it.
  useVoice.setState({ loaded: false, models: null, modelId: null, doneDownloads: [], error: null });
  unfollow = followVoice();
  await flush();
  setDictateApi({
    status: async () => ({ offer: null, installed: { catalogId: "x", name: "x" }, downloadGroup: null }),
    transcribe: async () => ({ text: "" }),
    cancel: async () => undefined,
    download: async () => "g",
  } as never);
  setListenerFactory(async () => {
    opened += 1;
    return { setStrict: () => undefined, pauseHearing: () => undefined, close: () => undefined };
  });
  useStudio.setState({ view: "chat" });
  useApp.setState({
    activeChatId: 1,
    detail: { chat: { id: 1, title: "c", modelRef: "local:/m.gguf", systemPrompt: null, leafMessageId: null, createdAt: 0, updatedAt: 0, thinking: true, workingFolder: null }, messages: [] },
    generation: null,
    runningTurn: null,
    approvals: [],
    error: null,
  });
});

afterEach(() => {
  useTalk.getState().end();
  unfollow();
  setListenerFactory(null);
  setDictateApi(null);
});

describe("a voice model Talk needs, Voice never opened", () => {
  it("downloaded from Talk's list: once it is done the models are read again and Talk starts by itself", async () => {
    await useTalk.getState().start();
    await flush();
    expect(useTalk.getState().phase).toBe("needs");
    expect(useTalk.getState().needs.map((n) => n.need)).toEqual(["voice"]);
    await useTalk.getState().getNeed("voice");
    await flush();
    expect(api.voiceDownloadSuggested).toHaveBeenCalledWith("kokoro-82m");
    expect(useVoice.getState().loaded).toBe(false);

    installed = true;
    progress(done());
    await flush();
    expect(useVoice.getState().models?.installed).toEqual([KOKORO]);
    expect(useTalk.getState()).toMatchObject({ phase: "listening", needs: [] });
    expect(opened).toBe(1);
    // Voice is still not read as a whole: it is when it opens.
    expect(useVoice.getState().loaded).toBe(false);
  });

  it("a models read that fails then is no Voice banner (Voice never asked for it); Talk keeps saying what it needs", async () => {
    await useTalk.getState().start();
    await flush();
    await useTalk.getState().getNeed("voice");
    await flush();
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    vi.mocked(api.voiceModels).mockRejectedValue({ code: "x", message: "No.", nextStep: "", details: "" });
    progress(done());
    await flush();
    expect(useVoice.getState().error).toBeNull();
    expect(warn).toHaveBeenCalled();
    expect(useTalk.getState().phase).toBe("needs");
    warn.mockRestore();
  });
});

describe("the speech model Talk needs", () => {
  const OFFER = { catalogId: "qwen3-asr", name: "Qwen3-ASR", why: "", languagesNote: "", sizeBytes: 1_000_000_000, repo: "ggml-org/Qwen3-ASR", licence: null };
  let speech = false;

  beforeEach(() => {
    speech = false;
    installed = true;
    useDictate.setState({ status: null, phase: "idle", where: null, seconds: 0, notice: null });
    setDictateApi({
      status: async () => ({ offer: OFFER, installed: speech ? { catalogId: OFFER.catalogId, name: OFFER.name } : null, downloadGroup: null }),
      transcribe: async () => ({ text: "" }),
      cancel: async () => undefined,
      download: async () => "sg1",
    } as never);
  });

  it("downloaded from Talk's list: Talk starts, and no 'ready' line is left under the box for when it ends", async () => {
    await useTalk.getState().start();
    await flush();
    expect(useTalk.getState().needs.map((n) => n.need)).toEqual(["speech"]);
    const getting = useTalk.getState().getNeed("speech");
    await flush();
    expect(useDictate.getState().notice?.kind).toBe("downloading");
    speech = true;
    progress({ id: "sg1", repo: OFFER.repo, label: "Speech", fileCount: 1, bytesDone: 1, bytesTotal: 1, status: "done", error: null, bytesPerSecond: null, unverified: false });
    await getting;
    await flush();
    expect(useTalk.getState().phase).toBe("listening");
    expect(useDictate.getState().notice).toBeNull();
    useTalk.getState().end();
    expect(useDictate.getState().notice).toBeNull();
  });

  it("the mic button's own download still ends with the ready line (Talk off)", async () => {
    const getting = useDictate.getState().getModel("chat");
    await flush();
    speech = true;
    progress({ id: "sg1", repo: OFFER.repo, label: "Speech", fileCount: 1, bytesDone: 1, bytesTotal: 1, status: "done", error: null, bytesPerSecond: null, unverified: false });
    await getting;
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "info", text: DICTATE.ready });
  });
});
