// Talk mode (0.4.1): the microphone for a whole conversation, heard through the voice-end
// detector (src/lib/talk/vad.ts).
//
// The microphone is opened the way the 0.4.0 recorder opens it (`openMicrophone` in
// src/lib/dictate/recorder.ts: the same worklet, constraints and downsampling to 16 kHz Int16),
// once when Talk starts, and let go (every track stopped, the audio context closed) by `close`,
// when Talk ends or pauses. Every block of sound goes into the detector and every event it gives
// is handed to `onEvent` as it comes: the levels for the circle on screen, and each utterance
// (`end` / `limit`) once, for the caller to transcribe and drop. Nothing is written, logged or
// kept here.
//
// - `setStrict(on)`: the detector's higher bar to start, while the reply plays.
// - `pauseHearing(on)`: while on, only the levels are passed on (the circle still moves); no
//   start, end, cancel or limit. Turning it off forgets the sound heard meanwhile, so it can never
//   become part of an utterance. For a moment in which nothing heard may count (an approval card
//   waiting for a click, a transcription on its way) without letting the microphone go.
// - `close()`: lets everything go; safe to call more than once; no event is delivered after it,
//   not even the rest of the block being handled (it may be called from inside `onEvent`).
// - `signal`: aborting it while the microphone opens lets everything go and rejects with an
//   `AbortError` (so a Talk ended in the meantime leaves nothing open); aborting it later is
//   `close()`.
import { openMicrophone } from "../dictate/recorder";
import { createVad, type VadEvent, type VadOptions } from "./vad";

export interface Listener {
  /** The detector's higher bar to start (for while the reply plays through the speakers). */
  setStrict(on: boolean): void;
  /** While on, only `level` events are passed on; turning it off forgets the sound so far. */
  pauseHearing(on: boolean): void;
  /** Lets the microphone go. Safe to call more than once; nothing is delivered after it. */
  close(): void;
}

export interface ListenerOptions {
  /** The detector's options, over `VAD_DEFAULTS`. */
  vad?: Partial<VadOptions>;
  /** Aborted while opening: everything let go, rejected with an `AbortError`. Later: `close()`. */
  signal?: AbortSignal;
}

/** Opens the microphone and hears it until `close`. Throws a `RecorderError` (the recorder's
 *  kinds) when the microphone can't be used, with everything let go. */
export async function createListener(onEvent: (e: VadEvent) => void, opts: ListenerOptions = {}): Promise<Listener> {
  const vad = createVad(opts.vad);
  let closed = false;
  let paused = false;
  const mic = await openMicrophone(
    (pcm) => {
      if (closed) return;
      for (const event of vad.push(pcm)) {
        if (closed) return;
        if (paused && event.type !== "level") continue;
        onEvent(event);
      }
    },
    { signal: opts.signal },
  );
  const close = () => {
    if (closed) return;
    closed = true;
    opts.signal?.removeEventListener("abort", close);
    mic.close();
  };
  opts.signal?.addEventListener("abort", close, { once: true });
  return {
    setStrict: (on) => {
      if (!closed) vad.setStrict(on);
    },
    pauseHearing: (on) => {
      if (closed || on === paused) return;
      paused = on;
      if (!on) vad.reset();
    },
    close,
  };
}

export type ListenerFactory = typeof createListener;

let factory: ListenerFactory = createListener;

/** For tests: the listener (jsdom has no microphone). `null` puts back the real one. */
export function setListenerFactory(next: ListenerFactory | null): void {
  factory = next ?? createListener;
}

/** A listener from the factory in use (`createListener` unless a test set another). */
export const makeListener: ListenerFactory = (onEvent, opts) => factory(onEvent, opts);
