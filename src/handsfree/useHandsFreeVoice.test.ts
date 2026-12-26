import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setListenerFactory } from "../lib/talk/listener";
import type { VadEvent } from "../lib/talk/vad";
import * as ipc from "../lib/ipc";
import { useHandsFreeVoice } from "./useHandsFreeVoice";

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    handsfreeVoiceStart: vi.fn(() => Promise.resolve()),
    handsfreeVoiceAppend: vi.fn(() => Promise.resolve()),
    handsfreeVoiceCommit: vi.fn(() => Promise.resolve("")),
    handsfreeVoiceCancel: vi.fn(() => Promise.resolve()),
    handsfreeVoiceTranscribe: vi.fn(() => Promise.resolve("")),
  };
});

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => {
  cleanup();
  setListenerFactory(null);
  vi.useRealTimers();
});

describe("useHandsFreeVoice", () => {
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

  it("pauses hearing immediately while TTS speaks and resumes after the 400ms echo tail", async () => {
    const pauseHearing = vi.fn();
    const setStrict = vi.fn();
    const close = vi.fn();
    let capturedOpts: Record<string, unknown> | undefined;

    setListenerFactory(async (_onEvent, opts) => {
      capturedOpts = opts as Record<string, unknown>;
      return { setStrict, pauseHearing, close };
    });

    const { result } = renderHook(() =>
      useHandsFreeVoice({
        embedded: true,
        onTranscript: vi.fn(),
      }),
    );

    await act(async () => {
      await result.current.startListening();
    });
    await waitFor(() => expect(result.current.listening).toBe(true));

    expect(capturedOpts?.autoGainControl).toBe(false);
    expect(capturedOpts?.avoidLoopback).toBe(true);
    pauseHearing.mockClear();

    vi.useFakeTimers();

    act(() => {
      result.current.setSpeaking(true);
    });
    expect(setStrict).toHaveBeenLastCalledWith(true);
    expect(pauseHearing).toHaveBeenLastCalledWith(true);

    act(() => {
      result.current.setSpeaking(false);
    });
    expect(setStrict).toHaveBeenLastCalledWith(false);
    // Still paused during the echo tail cooldown.
    act(() => {
      vi.advanceTimersByTime(399);
    });
    expect(pauseHearing).toHaveBeenCalledTimes(1);

    // Resumes cleanly once the 400ms tail passes.
    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(pauseHearing).toHaveBeenLastCalledWith(false);
  });
});
