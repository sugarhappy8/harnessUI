import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setListenerFactory } from "../lib/talk/listener";
import type { VadEvent } from "../lib/talk/vad";
import * as ipc from "../lib/ipc";
import { useHandsFreeVoice } from "./useHandsFreeVoice";

const tauriListeners = new Map<string, (e: { payload: unknown }) => void>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: (e: { payload: unknown }) => void) => {
    tauriListeners.set(name, cb);
    return () => tauriListeners.delete(name);
  }),
}));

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

  /** Listens with a microphone the test speaks for; every utterance goes to the batch request. */
  async function listening(embedded = true) {
    let emitVad!: (e: VadEvent) => void;
    let hear!: (pcm: Int16Array) => void;
    setListenerFactory(async (onEvent, opts) => {
      emitVad = onEvent;
      hear = opts!.onSpeechChunk!;
      return { setStrict: vi.fn(), pauseHearing: vi.fn(), close: vi.fn() };
    });
    vi.mocked(ipc.handsfreeVoiceStart).mockResolvedValue(undefined);
    vi.mocked(ipc.handsfreeVoiceCommit).mockResolvedValue("");
    const onTranscript = vi.fn();
    const onError = vi.fn();
    const { result } = renderHook(() => useHandsFreeVoice({ embedded, onTranscript, onError }));
    await act(() => result.current.startListening());
    const say = () =>
      act(() => {
        emitVad({ type: "start" });
        emitVad({ type: "end", audio: new Int16Array(16_000) });
      });
    return { result, say, emit: (e: VadEvent) => act(() => emitVad(e)), hear: (pcm: Int16Array) => hear(pcm), onTranscript, onError };
  }

  it("sends the sound in order, one append at a time, and all of it before the commit", async () => {
    let appended!: () => void;
    const { emit, hear, onTranscript } = await listening();
    vi.mocked(ipc.handsfreeVoiceAppend).mockImplementationOnce(() => new Promise((res) => (appended = () => res())));
    vi.mocked(ipc.handsfreeVoiceCommit).mockResolvedValue("Open my calendar");
    emit({ type: "start" });
    // The microphone uses its buffer again for the next chunk.
    const buffer = Int16Array.of(1);
    hear(buffer);
    await waitFor(() => expect(ipc.handsfreeVoiceAppend).toHaveBeenCalledTimes(1));
    buffer[0] = 2;
    hear(buffer);
    buffer[0] = 3;
    hear(buffer);
    emit({ type: "end", audio: new Int16Array(16_000) });
    await act(async () => undefined);
    // The first append is still on its way: nothing overtakes it.
    expect(ipc.handsfreeVoiceAppend).toHaveBeenCalledTimes(1);
    expect(ipc.handsfreeVoiceCommit).not.toHaveBeenCalled();

    await act(async () => appended());
    await waitFor(() => expect(onTranscript).toHaveBeenCalledWith("Open my calendar"));
    expect(vi.mocked(ipc.handsfreeVoiceAppend).mock.calls.map((c) => c[1])).toEqual([[1, 0], [2, 0, 3, 0]]);
    expect(ipc.handsfreeVoiceTranscribe).not.toHaveBeenCalled();
  });

  it("throws away words still being written down when listening is stopped", async () => {
    let answer!: (text: string) => void;
    vi.mocked(ipc.handsfreeVoiceTranscribe).mockImplementationOnce(() => new Promise((res) => (answer = res)));
    const { result, say, onTranscript, onError } = await listening();
    say();
    await waitFor(() => expect(ipc.handsfreeVoiceTranscribe).toHaveBeenCalledTimes(1));

    act(() => result.current.stopListening());
    // The next session is under way when the old words come.
    await act(() => result.current.startListening());
    await act(async () => answer("stop"));
    expect(onTranscript).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalled();
    expect(result.current.listening).toBe(true);
  });

  it("closes a live session that only opened after listening was stopped", async () => {
    let opened!: () => void;
    const { result, say } = await listening();
    vi.mocked(ipc.handsfreeVoiceStart).mockImplementationOnce(() => new Promise((res) => (opened = () => res())));
    say();
    act(() => result.current.stopListening());
    await act(async () => opened());
    expect(ipc.handsfreeVoiceCancel).toHaveBeenCalledTimes(1);
    expect(ipc.handsfreeVoiceCommit).not.toHaveBeenCalled();
    expect(ipc.handsfreeVoiceTranscribe).not.toHaveBeenCalled();
  });

  it("listens on without an error after a sound with no words, and still shows real failures", async () => {
    vi.mocked(ipc.handsfreeVoiceTranscribe).mockRejectedValueOnce({
      code: "dictate_nothing_heard",
      message: "I couldn't hear any words.",
    });
    const { result, say, onError } = await listening();
    say();
    await waitFor(() => expect(ipc.handsfreeVoiceTranscribe).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(result.current.transcribing).toBe(false));
    expect(onError).not.toHaveBeenCalled();
    expect(result.current.listening).toBe(true);

    vi.mocked(ipc.handsfreeVoiceTranscribe).mockRejectedValueOnce({ code: "dictate_failed", message: "It broke." });
    say();
    await waitFor(() => expect(onError).toHaveBeenCalledWith("It broke."));
  });

  it("adds up the live words, and keeps all of them when no transcript comes", async () => {
    vi.mocked(ipc.handsfreeVoiceTranscribe).mockRejectedValueOnce(new Error("engine gone"));
    const { result, emit, onTranscript, onError } = await listening(false);
    emit({ type: "start" });
    const id = vi.mocked(ipc.handsfreeVoiceStart).mock.calls[0]![0];
    const delta = (text: string) => act(() => tauriListeners.get("dictate-live-delta")!({ payload: { id, text } }));
    delta("Open my ");
    delta("calendar.");
    expect(result.current.liveWords).toBe("Open my calendar.");

    emit({ type: "end", audio: new Int16Array(16_000) });
    await waitFor(() => expect(onTranscript).toHaveBeenCalledWith("Open my calendar."));
    expect(onError).not.toHaveBeenCalled();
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

  it("reopens cleanly with the new deviceId when switching microphone while listening", async () => {
    const seenDeviceIds: Array<string | null | undefined> = [];
    const closes: Array<ReturnType<typeof vi.fn>> = [];
    setListenerFactory(async (_onEvent, opts) => {
      seenDeviceIds.push(opts?.deviceId);
      const close = vi.fn();
      closes.push(close);
      return { setStrict: vi.fn(), pauseHearing: vi.fn(), close };
    });

    const { result, rerender } = renderHook(
      ({ deviceId }: { deviceId: string | null }) =>
        useHandsFreeVoice({ deviceId, embedded: true, onTranscript: vi.fn() }),
      { initialProps: { deviceId: "mic-1" as string | null } },
    );

    await act(async () => {
      await result.current.startListening();
    });
    expect(result.current.listening).toBe(true);
    expect(seenDeviceIds).toEqual(["mic-1"]);

    await act(async () => {
      rerender({ deviceId: "mic-2" });
    });

    await waitFor(() => expect(seenDeviceIds).toEqual(["mic-1", "mic-2"]));
    expect(closes[0]).toHaveBeenCalledTimes(1);
    expect(result.current.listening).toBe(true);
  });

  it("does not leave hearing paused when stopped during echo tail and restarted", async () => {
    const pauseHearing = vi.fn();
    setListenerFactory(async () => ({
      setStrict: vi.fn(),
      pauseHearing,
      close: vi.fn(),
    }));

    const { result } = renderHook(() =>
      useHandsFreeVoice({ embedded: true, onTranscript: vi.fn() }),
    );

    await act(async () => {
      await result.current.startListening();
    });
    vi.useFakeTimers();

    act(() => {
      result.current.setSpeaking(true);
      result.current.setSpeaking(false);
      result.current.stopListening();
    });

    pauseHearing.mockClear();
    await act(async () => {
      await result.current.startListening();
    });
    expect(pauseHearing).toHaveBeenLastCalledWith(false);
  });

  it("treats initial setSpeaking(false) as a no-op without starting an echo tail timer", () => {
    vi.useFakeTimers();
    const setTimeoutSpy = vi.spyOn(window, "setTimeout");
    const { result } = renderHook(() =>
      useHandsFreeVoice({ embedded: true, onTranscript: vi.fn() }),
    );
    act(() => {
      result.current.setSpeaking(false);
    });
    expect(setTimeoutSpy).not.toHaveBeenCalled();
  });
});
