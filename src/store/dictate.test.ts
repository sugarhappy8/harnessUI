// Speaking instead of typing (0.4.0): one recording at a time, no microphone without a model,
// the words handed to the box once, and every failure said in plain words.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RecorderError, type Recorder } from "../lib/dictate/recorder";
import type { DownloadGroup } from "../lib/types";
import type { DictateStatus } from "../lib/dictate/types";
import { APACHE } from "../components/voice/testing/fixtures";
import { DICTATE } from "../lib/words";
import { dictateCommands, setDictateApi, setMicTaken, setRecorderFactory, useDictate, type DictateApi } from "./dictate";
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

let api: { status: ReturnType<typeof vi.fn>; download: ReturnType<typeof vi.fn>; transcribe: ReturnType<typeof vi.fn>; cancel: ReturnType<typeof vi.fn> };
let recorders: ReturnType<typeof fakeRecorder>[];
let factory: ReturnType<typeof vi.fn>;
let onLimit: (() => void) | null;

beforeEach(() => {
  api = {
    status: vi.fn(() => Promise.resolve(READY)),
    transcribe: vi.fn(() => Promise.resolve({ text: "hello there" })),
    cancel: vi.fn(() => Promise.resolve()),
    download: vi.fn(() => Promise.resolve("g1")),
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
  // Ends a download the line still follows.
  useDictate.getState().dismissNotice();
  setDictateApi(null);
  setRecorderFactory(null);
  useDownloads.setState({ groups: [] });
});

describe("the dictation store", () => {
  it("starts no recording while something else holds the microphone (Talk mode, 0.4.1)", async () => {
    setMicTaken(() => true);
    try {
      await useDictate.getState().start("chat", vi.fn());
    } finally {
      setMicTaken(null);
    }
    expect(factory).not.toHaveBeenCalled();
    expect(useDictate.getState().phase).toBe("idle");
    await useDictate.getState().start("chat", vi.fn());
    expect(factory).toHaveBeenCalledTimes(1);
  });

  it("hands out the commands in use, for Talk mode to turn its words into text the same way", () => {
    expect(dictateCommands()).toBe(api);
  });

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
    expect(useDictate.getState().notice).toMatchObject({ where: "voice", kind: "downloading", text: DICTATE.gettingModel(null) });
    useDictate.getState().dismissNotice();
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

function group(over: Partial<DownloadGroup> = {}): DownloadGroup {
  return {
    id: "g1",
    repo: OFFER.repo,
    label: OFFER.name,
    fileCount: 2,
    bytesDone: 0,
    bytesTotal: 1000,
    status: "downloading",
    error: null,
    bytesPerSecond: null,
    unverified: false,
    ...over,
  };
}

const NETWORK = { code: "network", message: "Hugging Face could not be reached.", nextStep: "Check your connection.", details: "" };

/** Every subscription to the downloads store from now on, each with a spy on its stop. */
async function subscriptions() {
  // The status watch subscribes once, on the first refresh: done before counting.
  await useDictate.getState().refresh();
  const real = useDownloads.subscribe;
  const stops: ReturnType<typeof vi.fn>[] = [];
  const spy = vi.spyOn(useDownloads, "subscribe").mockImplementation((listener) => {
    const stop = vi.fn(real(listener));
    stops.push(stop);
    return stop;
  });
  return { stops, restore: () => spy.mockRestore() };
}

describe("getModel (the line's Get the speech model)", () => {
  beforeEach(() => {
    api.status.mockResolvedValue(MISSING);
  });

  it("downloads the offered model, shows the percent, then says it is ready", async () => {
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalledWith(OFFER.catalogId));
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "downloading", text: DICTATE.gettingModel(null) });
    useDownloads.getState().put(group({ bytesDone: 340 }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: "Getting the speech model... 34%" });
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ bytesDone: 1000, status: "done" }));
    await getting;
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "info", text: DICTATE.ready });
  });

  it("says a download that could not start in the failure's words, and Try again starts it again", async () => {
    api.download.mockRejectedValueOnce(NETWORK);
    await useDictate.getState().getModel("chat");
    expect(useDictate.getState().notice).toEqual({
      where: "chat",
      kind: "downloadFailed",
      text: DICTATE.getModelFailed("Hugging Face could not be reached. Check your connection."),
    });
    const again = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalledTimes(2));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading" });
    useDictate.getState().dismissNotice();
    await again;
  });

  it("says a download that failed on its way, with Try again, and stops following it", async () => {
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    useDownloads.getState().put(group({ bytesDone: 200 }));
    useDownloads.getState().put(group({ bytesDone: 200, status: "error", error: NETWORK }));
    await getting;
    expect(useDictate.getState().notice).toEqual({
      where: "chat",
      kind: "downloadFailed",
      text: DICTATE.getModelFailed("Hugging Face could not be reached. Check your connection."),
    });
    // Followed no longer: a later change of that group leaves the line as it is.
    useDownloads.getState().put(group({ bytesDone: 300, status: "error", error: NETWORK }));
    expect(useDictate.getState().notice?.kind).toBe("downloadFailed");
    api.download.mockResolvedValueOnce("g2");
    const again = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalledTimes(2));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: DICTATE.gettingModel(null) });
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ id: "g2", bytesDone: 1000, status: "done" }));
    await again;
    expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready });
  });

  it("follows only its own download: an old finished or cancelled one of the same model does not end it", async () => {
    useDownloads.setState({
      groups: [group({ id: "g-old", status: "cancelled", bytesDone: 10 }), group({ id: "g-done", status: "done", bytesDone: 1000 })],
    });
    let ended = false;
    const getting = useDictate
      .getState()
      .getModel("chat")
      .then(() => {
        ended = true;
      });
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    await Promise.resolve();
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: DICTATE.gettingModel(null) });
    useDownloads.getState().put(group({ bytesDone: 200 }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: "Getting the speech model... 20%" });
    expect(ended).toBe(false);
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ bytesDone: 1000, status: "done" }));
    await getting;
    expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready });
  });

  it("asks for the download even when one of the model's is running, paused or failed (the app joins, resumes or replaces it)", async () => {
    for (const status of ["downloading", "paused", "error"] as const) {
      api.download.mockClear();
      useDownloads.setState({ groups: [group({ id: "g9", bytesDone: 500, status, error: status === "error" ? NETWORK : null })] });
      api.status.mockResolvedValue({ ...MISSING, downloadGroup: "g9" });
      useDictate.setState({ status: null });
      api.download.mockResolvedValueOnce(status === "error" ? "g10" : "g9");
      const getting = useDictate.getState().getModel("chat");
      await vi.waitFor(() => expect(api.download).toHaveBeenCalledWith(OFFER.catalogId));
      useDictate.getState().dismissNotice();
      await getting;
    }
  });

  it("follows a download already running: the line shows how far it got", async () => {
    useDownloads.setState({ groups: [group({ id: "g9", bytesDone: 500 })] });
    api.status.mockResolvedValue({ ...MISSING, downloadGroup: "g9" });
    api.download.mockResolvedValue("g9");
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(useDictate.getState().notice?.text).toBe("Getting the speech model... 50%"));
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ id: "g9", bytesDone: 1000, status: "done" }));
    await getting;
    expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready });
  });

  it("says a paused download with Resume, and follows it again once it goes on", async () => {
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    useDownloads.getState().put(group({ bytesDone: 340, status: "paused" }));
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "paused", text: DICTATE.modelPaused(34) });
    useDownloads.getState().put(group({ bytesDone: 500 }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: "Getting the speech model... 50%" });
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ bytesDone: 1000, status: "done" }));
    await getting;
    expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready });
  });

  it("says the model is being checked while its files are checked, not 100%", async () => {
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    useDownloads.getState().put(group({ bytesDone: 1000, status: "verifying" }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: DICTATE.checkingModel });
    useDownloads.getState().put(group({ bytesDone: 1000, checking: true }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: DICTATE.checkingModel });
    useDictate.getState().dismissNotice();
    await getting;
  });

  it("offers the button again when the download is cancelled, or is gone from the list", async () => {
    for (const end of ["cancelled", "gone"] as const) {
      api.download.mockClear();
      useDownloads.setState({ groups: [] });
      const getting = useDictate.getState().getModel("chat");
      await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
      useDownloads.getState().put(group({ bytesDone: 300 }));
      if (end === "cancelled") useDownloads.getState().put(group({ bytesDone: 300, status: "cancelled" }));
      else useDownloads.setState({ groups: [] });
      await getting;
      expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "needModel", text: DICTATE.needModel("1.0 GB") });
    }
  });

  it("asks once more a moment later when the model is not counted as installed the moment its download ends", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout"] });
    try {
      const getting = useDictate.getState().getModel("chat");
      await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
      useDownloads.getState().put(group({ bytesDone: 1000, status: "done" }));
      await vi.advanceTimersByTimeAsync(100);
      expect(useDictate.getState().notice?.kind).toBe("downloading");
      api.status.mockResolvedValue(READY);
      await vi.advanceTimersByTimeAsync(2000);
      await getting;
      expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready });
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps the progress and the ready line when the mic is pressed during the download", async () => {
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    useDownloads.getState().put(group({ bytesDone: 300 }));
    await useDictate.getState().start("chat", vi.fn());
    expect(factory).not.toHaveBeenCalled();
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "downloading", text: "Getting the speech model... 30%" });
    useDownloads.getState().put(group({ bytesDone: 600 }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: "Getting the speech model... 60%" });
    // Pressed in Voice's box: the line moves there and goes on.
    await useDictate.getState().start("voice", vi.fn());
    expect(useDictate.getState().notice).toEqual({ where: "voice", kind: "downloading", text: "Getting the speech model... 60%" });
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ bytesDone: 1000, status: "done" }));
    await getting;
    expect(useDictate.getState().notice).toEqual({ where: "voice", kind: "info", text: DICTATE.ready });
  });

  it("stops following the first press's download when a second press replaces it", async () => {
    const subs = await subscriptions();
    try {
      const first = useDictate.getState().getModel("chat");
      await vi.waitFor(() => expect(subs.stops).toHaveLength(1));
      const second = useDictate.getState().getModel("chat");
      expect(subs.stops[0]).toHaveBeenCalled();
      await first;
      await vi.waitFor(() => expect(subs.stops).toHaveLength(2));
      expect(subs.stops[1]).not.toHaveBeenCalled();
      // A dismiss stops it at once, not at the next change of the downloads.
      useDictate.getState().dismissNotice();
      expect(subs.stops[1]).toHaveBeenCalled();
      await second;
    } finally {
      subs.restore();
    }
  });

  it("keeps the line hidden when it was dismissed, whatever the download does then", async () => {
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    useDictate.getState().dismissNotice();
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ status: "done" }));
    await getting;
    expect(useDictate.getState().notice).toBeNull();
  });

  it("keeps the line hidden when it was dismissed before the download failed, to start or on its way", async () => {
    api.status.mockResolvedValue(MISSING);
    let refuse: (err: unknown) => void = () => undefined;
    api.download.mockReturnValueOnce(new Promise((_, reject) => (refuse = reject)));
    const refused = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    useDictate.getState().dismissNotice();
    refuse(NETWORK);
    await refused;
    expect(useDictate.getState().notice).toBeNull();

    const failing = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalledTimes(2));
    useDictate.getState().dismissNotice();
    useDownloads.getState().put(group({ status: "error", error: NETWORK }));
    await failing;
    expect(useDictate.getState().notice).toBeNull();
  });

  it("keeps following the model's running download when asking for it again is refused", async () => {
    useDownloads.setState({ groups: [group({ id: "g4", bytesDone: 400 })] });
    api.download.mockRejectedValueOnce(NETWORK);
    const getting = useDictate.getState().getModel("chat");
    await vi.waitFor(() => expect(api.download).toHaveBeenCalled());
    await Promise.resolve();
    await Promise.resolve();
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "downloading", text: "Getting the speech model... 40%" });
    useDownloads.getState().put(group({ id: "g4", bytesDone: 800 }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: "Getting the speech model... 80%" });
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ id: "g4", bytesDone: 1000, status: "done" }));
    await getting;
    expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready });
  });

  it("says the refusal when the model's only download is paused or failed (nothing runs to follow)", async () => {
    useDownloads.setState({ groups: [group({ id: "g4", status: "paused", bytesDone: 400 })] });
    api.download.mockRejectedValueOnce(NETWORK);
    await useDictate.getState().getModel("chat");
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloadFailed" });
  });

  it("says nothing is offered when the catalog offers no speech model", async () => {
    api.status.mockResolvedValue({ offer: null, installed: null, downloadGroup: null });
    await useDictate.getState().getModel("chat");
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "error", text: DICTATE.noOffer });
    expect(api.download).not.toHaveBeenCalled();
  });
});

describe("a mic press while the speech model's download is not done", () => {
  it("says a failed download with Try again instead of 'downloading'", async () => {
    useDownloads.setState({ groups: [group({ id: "g5", status: "error", error: NETWORK })] });
    api.status.mockResolvedValue({ ...MISSING, downloadGroup: "g5" });
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().notice).toEqual({
      where: "chat",
      kind: "downloadFailed",
      text: DICTATE.getModelFailed("Hugging Face could not be reached. Check your connection."),
    });
    expect(api.download).not.toHaveBeenCalled();
  });

  it("says a paused download with Resume", async () => {
    useDownloads.setState({ groups: [group({ id: "g5", status: "paused", bytesDone: 340 })] });
    api.status.mockResolvedValue({ ...MISSING, downloadGroup: "g5" });
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "paused", text: DICTATE.modelPaused(34) });
    expect(api.download).not.toHaveBeenCalled();
  });

  it("follows a download started elsewhere even while the download list is not read yet", async () => {
    api.status.mockResolvedValue({ ...MISSING, downloadGroup: "g9" });
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "downloading", text: DICTATE.gettingModel(null) });
    useDownloads.getState().put(group({ id: "g9", bytesDone: 450 }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: "Getting the speech model... 45%" });
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ id: "g9", bytesDone: 1000, status: "done" }));
    await vi.waitFor(() => expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready }));
    expect(api.download).not.toHaveBeenCalled();
  });

  it("follows a download started elsewhere (Voice's card) in the line, without asking for another", async () => {
    useDownloads.setState({ groups: [group({ id: "g7", bytesDone: 200 })] });
    api.status.mockResolvedValue({ ...MISSING, downloadGroup: "g7" });
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().notice).toEqual({ where: "chat", kind: "downloading", text: "Getting the speech model... 20%" });
    useDownloads.getState().put(group({ id: "g7", bytesDone: 700 }));
    expect(useDictate.getState().notice).toMatchObject({ kind: "downloading", text: "Getting the speech model... 70%" });
    api.status.mockResolvedValue(READY);
    useDownloads.getState().put(group({ id: "g7", bytesDone: 1000, status: "done" }));
    await vi.waitFor(() => expect(useDictate.getState().notice).toMatchObject({ kind: "info", text: DICTATE.ready }));
    expect(api.download).not.toHaveBeenCalled();
  });

  it("does not transcribe cancelled audio when cancel() runs while rec.stop() is pending (FE-H07)", async () => {
    let resolveStop!: (audio: Uint8Array) => void;
    api.status.mockResolvedValue(READY);
    const fakeRec = {
      stop: vi.fn(
        () =>
          new Promise<Uint8Array>((res) => {
            resolveStop = res;
          }),
      ),
      cancel: vi.fn(),
      seconds: vi.fn(() => 1),
    };
    setRecorderFactory(vi.fn(() => Promise.resolve(fakeRec)) as never);
    await useDictate.getState().start("chat", vi.fn());
    expect(useDictate.getState().phase).toBe("recording");
    const finishPromise = useDictate.getState().finish();
    useDictate.getState().cancel();
    expect(useDictate.getState().phase).toBe("idle");
    resolveStop(new Uint8Array([1, 2, 3, 4]));
    await finishPromise;
    expect(api.transcribe).not.toHaveBeenCalled();
  });
});
