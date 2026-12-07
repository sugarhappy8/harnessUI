// Speaking instead of typing (0.4.0): one recording at a time, no microphone without a model,
// the words handed to the box once, and every failure said in plain words.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RecorderError, type Recorder } from "../lib/dictate/recorder";
import type { DictateStatus } from "../lib/dictate/types";
import { APACHE } from "../components/voice/testing/fixtures";
import { DICTATE } from "../lib/words";
import { setDictateApi, setRecorderFactory, useDictate, type DictateApi } from "./dictate";
import { useDownloads } from "./downloads";

const OFFER = {
  catalogId: "qwen3-asr-0.6b-q8",
  name: "Qwen3-ASR 0.6B",
  why: "Turns your speech into text, in many languages",
  languagesNote: "30 languages",
  sizeBytes: 1_019_142_080,
  repo: "ggml-org/Qwen3-ASR-0.6B-GGUF",
  licence: APACHE,
};
const READY: DictateStatus = { offer: OFFER, installed: { catalogId: OFFER.catalogId, name: OFFER.name }, downloadGroup: null };
const MISSING: DictateStatus = { offer: OFFER, installed: null, downloadGroup: null };

function fakeRecorder(samples = 16_000) {
  const rec: Recorder & { stopped: boolean; cancelled: boolean } = {
    stopped: false,
    cancelled: false,
    stop: () => {
      rec.stopped = true;
      return Promise.resolve(new Int16Array(samples).fill(1000));
    },
    cancel: () => {
      rec.cancelled = true;
    },
    seconds: () => samples / 16_000,
  };
  return rec;
}

let api: { status: ReturnType<typeof vi.fn>; transcribe: ReturnType<typeof vi.fn>; cancel: ReturnType<typeof vi.fn> };
let recorders: ReturnType<typeof fakeRecorder>[];
let factory: ReturnType<typeof vi.fn>;
let onLimit: (() => void) | null;

beforeEach(() => {
  api = {
    status: vi.fn(() => Promise.resolve(READY)),
    transcribe: vi.fn(() => Promise.resolve({ text: "hello there" })),
    cancel: vi.fn(() => Promise.resolve()),
  };
  setDictateApi(api as unknown as DictateApi);
  recorders = [];
  onLimit = null;
  factory = vi.fn((limit: () => void) => {
    onLimit = limit;
    const rec = fakeRecorder();
    recorders.push(rec);
    return Promise.resolve(rec);
  });
  setRecorderFactory(factory as never);
  useDictate.setState({ status: null, phase: "idle", where: null, seconds: 0, notice: null });
});

afterEach(() => {
  setDictateApi(null);
  setRecorderFactory(null);
  useDownloads.setState({ groups: [] });
});

describe("the dictation store", () => {
  it("never opens the microphone while no speech model is on this computer", async () => {
    api.status.mockResolvedValue(MISSING);
    await useDictate.getState().start("chat", vi.fn());
    expect(factory).not.toHaveBeenCalled();
    const s = useDictate.getState();
    expect(s.phase).toBe("idle");
    expect(s.notice).toEqual({ where: "chat", kind: "needModel", text: DICTATE.needModel("1.0 GB") });
  });

  it("says a download is on its way, or that none is offered", async () => {
    api.status.mockResolvedValue({ ...MISSING, downloadGroup: "g1" });
    await useDictate.getState().start("voice", vi.fn());
    expect(useDictate.getState().notice).toMatchObject({ where: "voice", text: DICTATE.downloading });
    api.status.mockResolvedValue({ offer: null, installed: null, downloadGroup: null });
    await useDictate.getState().start("voice", vi.fn());
    expect(useDictate.getState().notice).toMatchObject({ kind: "error", text: DICTATE.noOffer });
  });

  it("records, sends the sound as 16-bit at 16 kHz and hands the words over once", async () => {
    const onText = vi.fn();
    await useDictate.getState().start("chat", onText);
    expect(useDictate.getState()).toMatchObject({ phase: "recording", where: "chat" });
    await useDictate.getState().finish();
    expect(recorders[0]!.stopped).toBe(true);
    expect(api.transcribe).toHaveBeenCalledTimes(1);
    const [bytes, kind, id] = api.transcribe.mock.calls[0] as [Uint8Array, string, string];
    expect(bytes.byteLength).toBe(32_000);
    expect(kind).toBe("pcm16k");
    expect(id).toMatch(/^[A-Za-z0-9-]{1,64}$/);
    expect(onText).toHaveBeenCalledTimes(1);
    expect(onText).toHaveBeenCalledWith("hello there");
    expect(useDictate.getState()).toMatchObject({ phase: "idle", where: null });
  });

  it("takes one recording at a time", async () => {
    let answer: (v: { text: string }) => void = () => undefined;
    api.transcribe.mockReturnValue(new Promise((r) => (answer = r)));
    await useDictate.getState().start("chat", vi.fn());
    const finishing = useDictate.getState().finish();
    await vi.waitFor(() => expect(useDictate.getState().phase).toBe("working"));
    await useDictate.getState().start("voice", vi.fn());
    expect(factory).toHaveBeenCalledTimes(1);
    expect(useDictate.getState().where).toBe("chat");
    answer({ text: "x" });
    await finishing;
  });

  it("says why the microphone could not be used, in plain words", async () => {
    factory.mockRejectedValueOnce(new RecorderError("denied"));
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().notice?.text).toMatch(/Privacy/);
    factory.mockRejectedValueOnce(new RecorderError("none"));
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().notice?.text).toBe(DICTATE.noMicrophone);
    factory.mockRejectedValueOnce(new RecorderError("busy"));
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().notice?.text).toBe(DICTATE.micBusy);
  });

  it("says the backend's words, and nothing after a cancel", async () => {
    api.transcribe.mockRejectedValueOnce({ code: "dictate_nothing_heard", message: "I couldn't hear any words.", nextStep: "Try again." });
    await useDictate.getState().start("chat", vi.fn());
    await useDictate.getState().finish();
    expect(useDictate.getState().notice).toMatchObject({ kind: "error", text: "I couldn't hear any words. Try again." });
    useDictate.getState().dismissNotice();
    api.transcribe.mockRejectedValueOnce({ code: "dictate_cancelled", message: "Stopped.", nextStep: "" });
    await useDictate.getState().start("chat", vi.fn());
    await useDictate.getState().finish();
    expect(useDictate.getState().notice).toBeNull();
  });

  it("throws a recording away on cancel, and stops one being turned into text", async () => {
    const onText = vi.fn();
    await useDictate.getState().start("chat", onText);
    useDictate.getState().cancel();
    expect(recorders[0]!.cancelled).toBe(true);
    expect(useDictate.getState().phase).toBe("idle");
    expect(api.transcribe).not.toHaveBeenCalled();

    api.transcribe.mockReturnValue(new Promise(() => undefined));
    await useDictate.getState().start("chat", onText);
    void useDictate.getState().finish();
    await vi.waitFor(() => expect(useDictate.getState().phase).toBe("working"));
    const id = (api.transcribe.mock.calls[0] as [Uint8Array, string, string])[2];
    useDictate.getState().cancel();
    expect(api.cancel).toHaveBeenCalledWith(id);
    expect(useDictate.getState().phase).toBe("idle");
    expect(onText).not.toHaveBeenCalled();
  });

  it("lets the microphone go, sending nothing, when it is stopped before it has opened", async () => {
    let open: (rec: Recorder) => void = () => undefined;
    factory.mockReturnValueOnce(new Promise<Recorder>((r) => (open = r)));
    const onText = vi.fn();
    const starting = useDictate.getState().start("chat", onText);
    await vi.waitFor(() => expect(factory).toHaveBeenCalledTimes(1));
    // The keys are let go (or the window loses the keyboard) while the microphone is opening.
    await useDictate.getState().finish();
    const rec = fakeRecorder();
    open(rec);
    await starting;
    expect(rec.cancelled).toBe(true);
    expect(rec.stopped).toBe(false);
    expect(api.transcribe).not.toHaveBeenCalled();
    expect(onText).not.toHaveBeenCalled();
    expect(useDictate.getState()).toMatchObject({ phase: "idle", where: null, notice: null });
    // The next press records as before.
    await useDictate.getState().start("chat", onText);
    await useDictate.getState().finish();
    expect(onText).toHaveBeenCalledWith("hello there");
  });

  it("opens no microphone when stopped or cancelled while it still asks whether a model is here", async () => {
    let answer: (s: DictateStatus) => void = () => undefined;
    api.status.mockReturnValueOnce(new Promise<DictateStatus>((r) => (answer = r)));
    const starting = useDictate.getState().start("chat", vi.fn());
    await useDictate.getState().finish();
    answer(READY);
    await starting;
    expect(factory).not.toHaveBeenCalled();
    expect(useDictate.getState()).toMatchObject({ phase: "idle", where: null, notice: null });

    useDictate.setState({ status: null });
    api.status.mockReturnValueOnce(new Promise<DictateStatus>((r) => (answer = r)));
    const again = useDictate.getState().start("chat", vi.fn());
    useDictate.getState().cancel();
    answer(READY);
    await again;
    expect(factory).not.toHaveBeenCalled();
    expect(useDictate.getState().phase).toBe("idle");
  });

  it("keeps a new recording when the microphone of a cancelled one opens late", async () => {
    let openFirst: (rec: Recorder) => void = () => undefined;
    let openSecond: (rec: Recorder) => void = () => undefined;
    factory.mockReturnValueOnce(new Promise<Recorder>((r) => (openFirst = r)));
    factory.mockReturnValueOnce(new Promise<Recorder>((r) => (openSecond = r)));
    const first = useDictate.getState().start("chat", vi.fn());
    await vi.waitFor(() => expect(factory).toHaveBeenCalledTimes(1));
    useDictate.getState().cancel();
    const onText = vi.fn();
    const second = useDictate.getState().start("voice", onText);
    await vi.waitFor(() => expect(factory).toHaveBeenCalledTimes(2));
    const late = fakeRecorder();
    openFirst(late);
    await first;
    expect(late.cancelled).toBe(true);
    expect(useDictate.getState()).toMatchObject({ phase: "recording", where: "voice" });
    const rec = fakeRecorder();
    openSecond(rec);
    await second;
    await useDictate.getState().finish();
    expect(rec.stopped).toBe(true);
    expect(onText).toHaveBeenCalledWith("hello there");
  });

  it("turns what it has into text at five minutes", async () => {
    const onText = vi.fn();
    await useDictate.getState().start("voice", onText);
    onLimit?.();
    await vi.waitFor(() => expect(onText).toHaveBeenCalledWith("hello there"));
  });

  it("turns an attached audio file into text, its bytes sent as a file", async () => {
    const file = new File([new Uint8Array([1, 2, 3])], "memo.mp3", { type: "audio/mpeg" });
    await expect(useDictate.getState().transcribeFile(file)).resolves.toBe("hello there");
    const [bytes, kind] = api.transcribe.mock.calls[0] as [Uint8Array, string];
    expect(Array.from(bytes)).toEqual([1, 2, 3]);
    expect(kind).toBe("file");
    api.transcribe.mockRejectedValueOnce({ code: "dictate_bad_audio", message: "This audio file can't be read.", nextStep: "Use a WAV, MP3, FLAC or Ogg file." });
    await expect(useDictate.getState().transcribeFile(file)).rejects.toThrow("This audio file can't be read. Use a WAV, MP3, FLAC or Ogg file.");
  });

  it("asks again once the speech model's download finishes", async () => {
    api.status.mockResolvedValue(MISSING);
    await useDictate.getState().refresh();
    api.status.mockResolvedValue(READY);
    const group = {
      id: "g1",
      repo: OFFER.repo,
      label: OFFER.name,
      fileCount: 2,
      bytesDone: 1,
      bytesTotal: 2,
      status: "downloading" as const,
      error: null,
      bytesPerSecond: null,
      unverified: false,
    };
    useDownloads.setState({ groups: [group] });
    useDownloads.setState({ groups: [{ ...group, status: "done" }] });
    await vi.waitFor(() => expect(useDictate.getState().status?.installed).not.toBeNull());
  });
});
