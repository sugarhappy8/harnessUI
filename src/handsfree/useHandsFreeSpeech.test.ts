import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useHandsFreeSpeech } from "./useHandsFreeSpeech";
import type { HandsFreeStatus } from "../lib/types";
import * as ipc from "../lib/ipc";

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    handsfreeSpeak: vi.fn(),
    handsfreeSpeakCancel: vi.fn(() => Promise.resolve()),
  };
});

const baseStatus: HandsFreeStatus = {
  phase: "idle",
  mode: "act",
  speed: "turbo",
  goal: "Find invoice",
  stepIndex: 0,
  maxSteps: 24,
  caption: "",
  lastLatencyMs: null,
  modelName: "Qwen3-VL 8B",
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
};

describe("useHandsFreeSpeech", () => {
  const origAudio = globalThis.Audio;
  const origCreateObjectURL = URL.createObjectURL;
  const origRevokeObjectURL = URL.revokeObjectURL;

  beforeEach(() => {
    vi.clearAllMocks();
    URL.createObjectURL = vi.fn(() => "blob:hf-test");
    URL.revokeObjectURL = vi.fn();
    class MockAudio {
      src = "";
      onended: (() => void) | null = null;
      onerror: (() => void) | null = null;
      play = vi.fn(() => Promise.resolve());
      pause = vi.fn();
    }
    globalThis.Audio = MockAudio as unknown as typeof Audio;
  });

  afterEach(() => {
    globalThis.Audio = origAudio;
    URL.createObjectURL = origCreateObjectURL;
    URL.revokeObjectURL = origRevokeObjectURL;
  });

  it("speaks completion caption when voice model is ready and unmuted", async () => {
    vi.mocked(ipc.handsfreeSpeak).mockResolvedValue(new ArrayBuffer(64));
    const { rerender } = renderHook(({ st }) => useHandsFreeSpeech(st), {
      initialProps: { st: baseStatus },
    });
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
});
