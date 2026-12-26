import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useHandsFreeVoice } from "./useHandsFreeVoice";
import { setListenerFactory } from "../lib/talk/listener";
import type { VadEvent } from "../lib/talk/vad";
import * as ipc from "../lib/ipc";

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    handsfreeVoiceStart: vi.fn(),
    handsfreeVoiceAppend: vi.fn(() => Promise.resolve()),
    handsfreeVoiceCommit: vi.fn(),
    handsfreeVoiceCancel: vi.fn(() => Promise.resolve()),
    handsfreeVoiceTranscribe: vi.fn(),
  };
});

afterEach(() => {
  setListenerFactory(null);
});

describe("useHandsFreeVoice", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("falls back to batch handsfreeVoiceTranscribe when live WebSocket start fails", async () => {
    let emitVad!: (e: VadEvent) => void;
    const close = vi.fn();
    setListenerFactory(async (onEvent) => {
      emitVad = onEvent;
      return { setStrict: vi.fn(), pauseHearing: vi.fn(), close };
    });
    vi.mocked(ipc.handsfreeVoiceStart).mockRejectedValue(new Error("ws unsupported"));
    vi.mocked(ipc.handsfreeVoiceTranscribe).mockResolvedValue("Check my calendar");
    const onTranscript = vi.fn();

    const { result, unmount } = renderHook(() =>
      useHandsFreeVoice({ embedded: true, onTranscript }),
    );
    await act(async () => {
      await result.current.startListening();
    });
    expect(result.current.listening).toBe(true);

    act(() => {
      emitVad({ type: "start" });
      emitVad({ type: "end", audio: new Int16Array(16_000) });
    });

    await waitFor(() => {
      expect(ipc.handsfreeVoiceTranscribe).toHaveBeenCalledTimes(1);
    });
    await waitFor(() => {
      expect(onTranscript).toHaveBeenCalledWith("Check my calendar");
    });

    unmount();
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("drops short blank audio hallucinations without submitting", async () => {
    let emitVad!: (e: VadEvent) => void;
    setListenerFactory(async (onEvent) => {
      emitVad = onEvent;
      return { setStrict: vi.fn(), pauseHearing: vi.fn(), close: vi.fn() };
    });
    vi.mocked(ipc.handsfreeVoiceStart).mockResolvedValue(undefined);
    vi.mocked(ipc.handsfreeVoiceCommit).mockResolvedValue("[BLANK_AUDIO]");
    const onTranscript = vi.fn();

    const { result } = renderHook(() =>
      useHandsFreeVoice({ embedded: true, onTranscript }),
    );
    await act(async () => {
      await result.current.startListening();
    });
    act(() => {
      emitVad({ type: "start" });
      emitVad({ type: "end", audio: new Int16Array(8_000) });
    });

    await waitFor(() => expect(ipc.handsfreeVoiceCommit).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(result.current.transcribing).toBe(false));
    expect(onTranscript).not.toHaveBeenCalled();
  });
});
