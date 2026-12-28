import { beforeEach, describe, expect, it, vi } from "vitest";
import * as dictateApi from "../lib/dictate/api";
import * as ipc from "../lib/ipc";
import { useTranscribe } from "./transcribe";

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    isTauri: vi.fn(() => true),
  };
});

vi.mock("../lib/dictate/api", () => ({
  dictateCancel: vi.fn(() => Promise.resolve()),
  dictateHoldQuit: vi.fn(() => Promise.resolve()),
  onDictateFileProgress: vi.fn(),
  dictateTranscribeFile: vi.fn(),
  dictateSaveTranscript: vi.fn(() => Promise.resolve()),
}));

describe("useTranscribe", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(ipc.isTauri).mockReturnValue(true);
    useTranscribe.setState({
      filePath: null,
      requestId: null,
      working: false,
      doneSeconds: 0,
      totalSeconds: 0,
      segments: [],
      text: "",
      partial: false,
      unsaved: false,
      error: null,
      notice: null,
    });
  });

  it("ignores stale progress events after clear() and does not re-enable quit hold", async () => {
    let progressCb!: (p: { requestId: string; segment: { startS: number; endS: number; text: string }; doneSeconds: number; totalSeconds: number | null }) => void;
    let resolveTranscribe!: (res: { segments: []; text: string; seconds: number }) => void;
    let startedId = "";

    vi.mocked(dictateApi.onDictateFileProgress).mockImplementation(async (cb) => {
      progressCb = cb;
      return () => undefined;
    });
    vi.mocked(dictateApi.dictateTranscribeFile).mockImplementation((id) => {
      startedId = id;
      return new Promise((res) => {
        resolveTranscribe = res as typeof resolveTranscribe;
      });
    });

    const p = useTranscribe.getState().start("/tmp/a.wav");
    await vi.waitFor(() => expect(startedId).not.toBe(""));
    vi.mocked(dictateApi.dictateHoldQuit).mockClear();

    useTranscribe.getState().clear();
    expect(useTranscribe.getState().requestId).toBeNull();

    // Deliver stale progress event after clear.
    progressCb({
      requestId: startedId,
      segment: { startS: 0, endS: 1, text: "ghost words" },
      doneSeconds: 1,
      totalSeconds: 10,
    });
    resolveTranscribe({ segments: [], text: "", seconds: 1 });
    await p;

    expect(useTranscribe.getState().segments).toEqual([]);
    expect(useTranscribe.getState().unsaved).toBe(false);
    expect(dictateApi.dictateHoldQuit).not.toHaveBeenCalledWith(true);
  });

  it("knows a transcript of only part of a recording, until the next one", async () => {
    vi.mocked(dictateApi.onDictateFileProgress).mockResolvedValue(() => undefined);
    const heard = { segments: [{ startS: 0, endS: 1, text: "Hello" }], text: "Hello", seconds: 1 };
    vi.mocked(dictateApi.dictateTranscribeFile).mockResolvedValueOnce({ ...heard, whole: false });
    await useTranscribe.getState().start("/tmp/a.mp3");
    expect(useTranscribe.getState().partial).toBe(true);
    // A result that says nothing about it is of the whole recording.
    vi.mocked(dictateApi.dictateTranscribeFile).mockResolvedValueOnce(heard);
    await useTranscribe.getState().start("/tmp/b.mp3");
    expect(useTranscribe.getState().partial).toBe(false);
    useTranscribe.setState({ partial: true });
    useTranscribe.getState().clear();
    expect(useTranscribe.getState().partial).toBe(false);
  });

  it("does not clear unsaved state in save() if transcript changed while saving", async () => {
    let resolveSave!: () => void;
    vi.mocked(dictateApi.dictateSaveTranscript).mockImplementation(
      () =>
        new Promise<void>((res) => {
          resolveSave = res;
        }),
    );

    const oldSegs = [{ startS: 0, endS: 1, text: "old" }];
    useTranscribe.setState({ filePath: "/old.wav", segments: oldSegs, text: "old", unsaved: true });

    const savePromise = useTranscribe.getState().save("txt", "/out.txt");
    useTranscribe.setState({
      filePath: "/new.wav",
      segments: [{ startS: 0, endS: 2, text: "new" }],
      text: "new",
      unsaved: true,
    });
    resolveSave();
    await savePromise;

    expect(useTranscribe.getState().unsaved).toBe(true);
  });

  it("says so when the recording holds no words", async () => {
    vi.mocked(dictateApi.onDictateFileProgress).mockResolvedValue(() => undefined);
    vi.mocked(dictateApi.dictateTranscribeFile).mockResolvedValue({ segments: [], text: "", seconds: 30 });
    await useTranscribe.getState().start("/tmp/music.mp3");
    expect(useTranscribe.getState()).toMatchObject({
      working: false,
      unsaved: false,
      error: { code: "dictate_nothing_heard", message: "No words were found in this recording." },
    });

    vi.mocked(dictateApi.dictateTranscribeFile).mockResolvedValue({ segments: [{ startS: 0, endS: 1, text: "Hi" }], text: "Hi", seconds: 1 });
    await useTranscribe.getState().start("/tmp/voice.mp3");
    expect(useTranscribe.getState()).toMatchObject({ unsaved: true, error: null });
  });
});
