// Talk mode (0.4.1): the microphone for a whole conversation, heard through the voice-end
// detector (src/lib/talk/vad.ts).
//
// The microphone is opened the way the 0.4.0 recorder opens it (`openMicrophone` in
// src/lib/dictate/recorder.ts: the same worklet, constraints with the browser's automatic gain
// added, and downsampling to 16 kHz Int16),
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
//   waiting for a click, a transcription on its way) without letting the microphone go. Turned on
//   while an utterance is under way (a `start` delivered, no `end`, `cancel` or `limit` yet), it
//   delivers exactly one `cancel` first, so every `start` the caller sees is closed by one of them.
// - `close()`: lets everything go; safe to call more than once; no event is delivered after it,
//   not even the rest of the block being handled (it may be called from inside `onEvent`).
// - `signal`: aborting it while the microphone opens lets everything go at once and rejects with
//   the signal's reason (an `AbortError` unless another was given), so a Talk ended in the
//   meantime leaves nothing open and gets no listener back; aborting it later is `close()`.
// - `onLost`: the microphone went away mid-conversation (unplugged, taken, permission revoked,
//   the computer asleep): everything is let go, then it is called once with `RecorderError("none")`.
//   Never called after `close()`.
import { openMicrophone, type OpenMicrophoneOptions, type RecorderError } from "../dictate/recorder";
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
  /** Aborted while opening: everything let go, rejected with the signal's reason. Later: `close()`. */
  signal?: AbortSignal;
  /** The microphone was lost while open: called once, everything already let go. */
  onLost?: (err: RecorderError) => void;
  /** [0.6.0 D7.3] Streams 16 kHz mono Int16 chunks while VAD detects speech (in memory only).
   *  The first after a `start` holds the utterance so far (its pre-roll and the speech that
   *  started it), so the chunks together are the whole utterance, as `end` / `limit` give it. */
  onSpeechChunk?: (pcm: Int16Array) => void;
  /** Automatic gain control (defaults to `true` for Talk; Hands Free disables it). */
  autoGainControl?: boolean;
  /** Explicit audio input `deviceId` to open. */
  deviceId?: string | null;
  /** Avoid known loopback/system-audio capture devices when `deviceId` is unset. */
  avoidLoopback?: boolean;
  /** Called once the microphone stream opens with the resolved device metadata. */
  onDeviceResolved?: OpenMicrophoneOptions["onDeviceResolved"];
}

/** Opens the microphone and hears it until `close`. Throws a `RecorderError` (the recorder's
 *  kinds) when the microphone can't be used, with everything let go. */
export async function createListener(onEvent: (e: VadEvent) => void, opts: ListenerOptions = {}): Promise<Listener> {
  const { signal } = opts;
  const vad = createVad(opts.vad);
  let closed = false;
  let paused = false;
  /** A `start` was delivered and no `end`, `cancel` or `limit` after it yet. */
  let speaking = false;
  /** Samples of the utterance under way streamed to `onSpeechChunk` so far. */
  let streamed = 0;
  const deliver = (event: VadEvent) => {
    if (event.type === "start") {
      speaking = true;
      streamed = 0;
    } else if (event.type !== "level") speaking = false;
    onEvent(event);
  };
  const stream = (pcm: Int16Array) => {
    streamed += pcm.length;
    if (pcm.length > 0) opts.onSpeechChunk?.(pcm);
  };
  const micOpts: OpenMicrophoneOptions = {
    signal,
    // The browser's automatic gain, for Talk by default: a quiet voice across the room still clears
    // the detector's bar. Hands Free opts out so speaker/room bleed is not amplified.
    autoGainControl: opts.autoGainControl ?? true,
    onLost: (err) => {
      if (closed) return;
      closed = true;
      signal?.removeEventListener("abort", close);
      opts.onLost?.(err);
    },
  };
  if (opts.deviceId !== undefined) micOpts.deviceId = opts.deviceId;
  if (opts.avoidLoopback !== undefined) micOpts.avoidLoopback = opts.avoidLoopback;
  if (opts.onDeviceResolved !== undefined) micOpts.onDeviceResolved = opts.onDeviceResolved;

  const mic = await openMicrophone(
    (pcm) => {
      if (closed) return;
      for (const event of vad.push(pcm)) {
        if (closed) return;
        if (paused && event.type !== "level") continue;
        // The last of the utterance (all of it, when it began in this very block).
        if ((event.type === "end" || event.type === "limit") && speaking) stream(event.audio.subarray(streamed));
        deliver(event);
      }
      if (!closed && !paused && speaking) stream(streamed === 0 ? vad.pending() : pcm);
    },
    micOpts,
  );
  // Aborted as the microphone finished opening: no listener is handed back.
  if (signal?.aborted) {
    closed = true;
    mic.close();
    throw signal.reason;
  }
  function close() {
    if (closed) return;
    closed = true;
    signal?.removeEventListener("abort", close);
    mic.close();
  }
  signal?.addEventListener("abort", close, { once: true });
  return {
    setStrict: (on) => {
      if (!closed) vad.setStrict(on);
    },
    pauseHearing: (on) => {
      if (closed || on === paused) return;
      paused = on;
      if (on && speaking) deliver({ type: "cancel" });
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
