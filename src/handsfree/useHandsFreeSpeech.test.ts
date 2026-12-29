import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { HandsFreeStatus } from "../lib/types";
import * as ipc from "../lib/ipc";
import { clipForSpeech, useHandsFreeSpeech } from "./useHandsFreeSpeech";

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    handsfreeSpeak: vi.fn(),
    handsfreeSpeakCancel: vi.fn(() => Promise.resolve()),
  };
});

class FakeAudio {
  static instances: FakeAudio[] = [];
  src = "";
  onended: (() => void) | null = null;
  onerror: (() => void) | null = null;
  play = vi.fn(() => Promise.resolve());
  pause = vi.fn();
  constructor() {
    FakeAudio.instances.push(this);
  }
  finish() {
    this.onended?.();
  }
}

const baseStatus: HandsFreeStatus = {
  phase: "idle",
  mode: "act",
  speed: "balanced",
  goal: "Test goal",
  stepIndex: 0,
  maxSteps: 24,
  caption: "",
  lastLatencyMs: null,
  modelName: "Ornith 1.5 9B",
  supportsVision: true,
  computerAvailable: true,
  pendingConfirmation: null,
  pausedReason: null,
  error: null,
  errorCode: null,
  guideMessage: null,
  speakStatus: true,
  voiceReady: true,
  voiceModelName: "Kokoro Fast",
  speechReady: true,
  speechModelName: "Qwen3-ASR 0.6B",
};

function wavBuffer(): ArrayBuffer {
  return new ArrayBuffer(64);
}

beforeEach(() => {
  vi.clearAllMocks();
  FakeAudio.instances = [];
  vi.stubGlobal("Audio", FakeAudio);
  vi.stubGlobal("URL", {
    ...URL,
    createObjectURL: vi.fn(() => "blob:mock-audio"),
    revokeObjectURL: vi.fn(),
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("clipForSpeech", () => {
  it("clips at sentence boundary without cutting mid-word", () => {
    const text = "First complete sentence here. Second sentence is also quite nice. Third trailing words exceed the budget.";
    const clipped = clipForSpeech(text, 68);
    expect(clipped).toBe("First complete sentence here. Second sentence is also quite nice.");
  });

  it("falls back to word boundary when no sentence end fits", () => {
    const text = "alpha beta gamma delta epsilon zeta eta theta iota";
    const clipped = clipForSpeech(text, 24);
    expect(clipped).toBe("alpha beta gamma delta");
    expect(clipped.endsWith(" ")).toBe(false);
  });
});

describe("useHandsFreeSpeech", () => {
  it("does not interrupt actively playing speech and drains latest update afterwards", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(wavBuffer());

    const { result, rerender } = renderHook(
      ({ status }: { status: HandsFreeStatus }) => useHandsFreeSpeech(status),
      { initialProps: { status: { ...baseStatus, phase: "acting", caption: "First step" } as HandsFreeStatus } },
    );

    await waitFor(() => expect(result.current.speaking).toBe(true));
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1);
    expect(ipc.handsfreeSpeak).toHaveBeenLastCalledWith(expect.any(String), "First step");

    // Two rapid normal updates arrive while First step is still playing.
    rerender({ status: { ...baseStatus, phase: "acting", caption: "Intermediate step" } });
    rerender({ status: { ...baseStatus, phase: "acting", caption: "Latest step" } });

    expect(ipc.handsfreeSpeakCancel).not.toHaveBeenCalled();
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1);

    // Finish playing the first clip -> skips Intermediate and speaks Latest step.
    act(() => {
      FakeAudio.instances[0]!.finish();
    });

    await waitFor(() => {
      expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(2);
      expect(ipc.handsfreeSpeak).toHaveBeenLastCalledWith(expect.any(String), "Latest step");
    });
  });

  it("queues done milestone until active speech ends and does not let normal overwrite it", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(wavBuffer());

    const { result, rerender } = renderHook(
      ({ status }: { status: HandsFreeStatus }) => useHandsFreeSpeech(status),
      { initialProps: { status: { ...baseStatus, phase: "acting", caption: "Clicking Save" } as HandsFreeStatus } },
    );

    await waitFor(() => expect(result.current.speaking).toBe(true));

    rerender({ status: { ...baseStatus, phase: "done", caption: "All finished!" } });
    rerender({ status: { ...baseStatus, phase: "acting", caption: "Late action" } });

    expect(ipc.handsfreeSpeakCancel).not.toHaveBeenCalled();

    act(() => {
      FakeAudio.instances[0]!.finish();
    });

    await waitFor(() => {
      expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(2);
      expect(ipc.handsfreeSpeak).toHaveBeenLastCalledWith(expect.any(String), "All finished!");
    });
  });

  it("preempts unplayed normal synthesis when an important done milestone arrives", async () => {
    let resolveFirst!: (buf: ArrayBuffer) => void;
    vi.mocked(ipc.handsfreeSpeak)
      .mockImplementationOnce(() => new Promise((res) => { resolveFirst = res; }))
      .mockResolvedValueOnce(wavBuffer());

    const { rerender } = renderHook(
      ({ status }: { status: HandsFreeStatus }) => useHandsFreeSpeech(status),
      { initialProps: { status: { ...baseStatus, phase: "acting", caption: "Opening menu" } as HandsFreeStatus } },
    );

    await waitFor(() => expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1));

    // Audio has NOT started playing yet when done arrives.
    rerender({ status: { ...baseStatus, phase: "done", caption: "Saved your note." } });

    await waitFor(() => {
      expect(ipc.handsfreeSpeakCancel).toHaveBeenCalledTimes(1);
      expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(2);
      expect(ipc.handsfreeSpeak).toHaveBeenLastCalledWith(expect.any(String), "Saved your note.");
    });

    // Late resolution of the cancelled request must be ignored.
    act(() => resolveFirst(wavBuffer()));
  });

  it("keeps playing during thinking and hard-stops on mute or explicit stopSpeaking", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(wavBuffer());

    const { result, rerender } = renderHook(
      ({ status }: { status: HandsFreeStatus }) => useHandsFreeSpeech(status),
      { initialProps: { status: { ...baseStatus, phase: "acting", caption: "Opening browser" } as HandsFreeStatus } },
    );

    await waitFor(() => expect(result.current.speaking).toBe(true));

    // Transitioning to thinking must NOT cut off speech.
    rerender({ status: { ...baseStatus, phase: "thinking", caption: "Step 2: checking screen…" } });
    expect(result.current.speaking).toBe(true);
    expect(ipc.handsfreeSpeakCancel).not.toHaveBeenCalled();

    // Explicit mute stops immediately.
    act(() => {
      result.current.toggleMute();
    });
    expect(result.current.muted).toBe(true);
    expect(result.current.speaking).toBe(false);
    expect(ipc.handsfreeSpeakCancel).toHaveBeenCalledTimes(1);
  });

  it("speaks completion caption when voice model is ready and unmuted", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(wavBuffer());
    const { rerender } = renderHook(
      ({ st }: { st: HandsFreeStatus }) => useHandsFreeSpeech(st),
      { initialProps: { st: baseStatus } },
    );
    expect(ipc.handsfreeSpeak).not.toHaveBeenCalled();

    rerender({
      st: {
        ...baseStatus,
        phase: "done",
        caption: "Found your invoice!",
      },
    });
    await waitFor(() => {
      expect(ipc.handsfreeSpeak).toHaveBeenCalledWith(expect.any(String), "Found your invoice!");
    });
  });

  it("does not synthesize when voiceReady is false or speakStatus is false", () => {
    renderHook(() =>
      useHandsFreeSpeech({
        ...baseStatus,
        voiceReady: false,
        phase: "done",
        caption: "All done",
      }),
    );
    expect(ipc.handsfreeSpeak).not.toHaveBeenCalled();
  });

  it("stops active playback immediately when speakStatus toggles to false", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(wavBuffer());
    const { result, rerender } = renderHook(
      ({ status }: { status: HandsFreeStatus }) => useHandsFreeSpeech(status),
      { initialProps: { status: { ...baseStatus, phase: "acting", caption: "Clicking Save" } as HandsFreeStatus } },
    );

    await waitFor(() => expect(result.current.speaking).toBe(true));

    rerender({ status: { ...baseStatus, speakStatus: false, phase: "acting", caption: "Clicking Save" } });
    expect(result.current.speaking).toBe(false);
    expect(ipc.handsfreeSpeakCancel).toHaveBeenCalledTimes(1);
  });

  it("does not read the last result out again when the pill is closed and reopened", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(wavBuffer());
    const done = { ...baseStatus, phase: "done", caption: "Found your invoice!" } as HandsFreeStatus;
    const { result, rerender } = renderHook(
      ({ status }: { status: HandsFreeStatus }) => useHandsFreeSpeech(status),
      { initialProps: { status: done } },
    );
    await waitFor(() => expect(result.current.speaking).toBe(true));

    // Closing silences it; reopening brings the same result as a new object.
    act(() => result.current.stopSpeaking());
    rerender({ status: { ...done } });
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1);

    // The same goal asked for once more is a new result.
    act(() => result.current.forgetSpoken());
    rerender({ status: { ...done } });
    expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(2);
  });

  it("speaks All done again for a new task with a different goal", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(wavBuffer());
    const { rerender } = renderHook(
      ({ status }: { status: HandsFreeStatus }) => useHandsFreeSpeech(status),
      { initialProps: { status: { ...baseStatus, goal: "Task one", phase: "done", caption: "All done." } as HandsFreeStatus } },
    );

    await waitFor(() => expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(1));

    act(() => {
      FakeAudio.instances[0]!.finish();
    });

    rerender({ status: { ...baseStatus, goal: "Task two", phase: "done", caption: "All done." } });
    await waitFor(() => expect(ipc.handsfreeSpeak).toHaveBeenCalledTimes(2));
  });
});
