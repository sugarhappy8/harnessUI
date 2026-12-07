// Speaking instead of typing (0.4.0): the microphone, recorded in memory.
//
// The microphone is asked for only when the person starts a recording, and let go (every track
// stopped, the audio context closed) as soon as it ends: stopped, thrown away or at its limit.
// The sound comes from an AudioWorklet (public/dictate-worklet.js, a file of the app's own, as
// the page's rules allow), is brought down to 16 kHz mono and kept as 16-bit samples in memory.
// Nothing is written anywhere: `stop` hands the samples to the caller, which sends them to the
// app's own speech engine and drops them.

/** The rate the speech engine is sent: 16-bit mono at 16 kHz. */
export const PCM_RATE = 16_000;
/** The longest recording, in seconds (`MAX_RECORD_SECONDS` in src-tauri/src/dictate/transcribe.rs). */
export const MAX_RECORD_SECONDS = 300;
/** The worklet's file, served with the page. */
export const WORKLET_URL = "/dictate-worklet.js";

/** Why the microphone could not be used. */
export type RecorderErrorKind = "denied" | "none" | "busy" | "failed";

export class RecorderError extends Error {
  readonly kind: RecorderErrorKind;
  constructor(kind: RecorderErrorKind) {
    super(`microphone: ${kind}`);
    this.name = "RecorderError";
    this.kind = kind;
  }
}

/** The browser's error from `getUserMedia` (or the worklet) as one of the four kinds. */
export function mapError(err: unknown): RecorderError {
  if (err instanceof RecorderError) return err;
  const name = typeof err === "object" && err !== null && "name" in err ? String(err.name) : "";
  switch (name) {
    case "NotAllowedError":
    case "SecurityError":
    case "PermissionDeniedError":
      return new RecorderError("denied");
    case "NotFoundError":
    case "OverconstrainedError":
    case "DevicesNotFoundError":
      return new RecorderError("none");
    case "NotReadableError":
    case "AbortError":
    case "TrackStartError":
      return new RecorderError("busy");
    default:
      return new RecorderError("failed");
  }
}

/** Where a box filter from one rate to `PCM_RATE` is between two blocks of sound. */
export interface Downsampler {
  /** Source samples per output sample. */
  ratio: number;
  sum: number;
  count: number;
  progress: number;
}

export function downsampler(fromRate: number): Downsampler {
  return { ratio: fromRate / PCM_RATE, sum: 0, count: 0, progress: 0 };
}

/** `chunk` at `PCM_RATE`: each output sample the mean of the source samples that fall in it.
 *  What is left over at the end of a block is carried into the next one by `state`. */
export function downsample(chunk: Float32Array, state: Downsampler): Float32Array {
  const out: number[] = [];
  for (const x of chunk) {
    state.sum += x;
    state.count += 1;
    state.progress += 1;
    if (state.progress >= state.ratio) {
      const value = state.sum / state.count;
      while (state.progress >= state.ratio) {
        out.push(value);
        state.progress -= state.ratio;
      }
      state.sum = 0;
      state.count = 0;
    }
  }
  return Float32Array.from(out);
}

/** `samples` (-1 to 1) as 16-bit samples, clipped. */
export function toInt16(samples: Float32Array): Int16Array {
  const out = new Int16Array(samples.length);
  for (let i = 0; i < samples.length; i++) {
    const s = Math.max(-1, Math.min(1, samples[i] ?? 0));
    out[i] = s < 0 ? Math.round(s * 0x8000) : Math.round(s * 0x7fff);
  }
  return out;
}

/** `parts` one after the other. */
export function concat(parts: readonly Int16Array[]): Int16Array {
  const out = new Int16Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

/** A recording on its way. */
export interface Recorder {
  /** Ends it and lets the microphone go: the sound, 16-bit mono at `PCM_RATE`. */
  stop(): Promise<Int16Array>;
  /** Ends it, lets the microphone go and drops the sound. */
  cancel(): void;
  /** How long it has run, in seconds of sound. */
  seconds(): number;
}

/** Makes a recorder; `onLimit` is called once at `MAX_RECORD_SECONDS`. */
export type RecorderFactory = (onLimit: () => void) => Promise<Recorder>;

/** Opens the microphone and records until `stop` or `cancel`. Throws a `RecorderError`. */
export const createRecorder: RecorderFactory = async (onLimit) => {
  const media = typeof navigator !== "undefined" ? navigator.mediaDevices : undefined;
  if (!media?.getUserMedia) throw new RecorderError("failed");
  let stream: MediaStream;
  try {
    stream = await media.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
  } catch (err) {
    throw mapError(err);
  }
  const release = (ctx: AudioContext | null) => {
    for (const track of stream.getTracks()) track.stop();
    if (ctx) void ctx.close().catch(() => undefined);
  };
  let ctx: AudioContext | null = null;
  try {
    ctx = new AudioContext();
    await ctx.audioWorklet.addModule(WORKLET_URL);
  } catch (err) {
    release(ctx);
    throw mapError(err);
  }
  const source = ctx.createMediaStreamSource(stream);
  const node = new AudioWorkletNode(ctx, "dictate-capture");
  const parts: Int16Array[] = [];
  const state = downsampler(ctx.sampleRate);
  const max = MAX_RECORD_SECONDS * PCM_RATE;
  let samples = 0;
  let ended = false;
  let limited = false;
  node.port.onmessage = (event: MessageEvent<Float32Array>) => {
    if (ended || samples >= max) return;
    const part = toInt16(downsample(event.data, state)).subarray(0, max - samples);
    parts.push(part);
    samples += part.length;
    if (samples >= max && !limited) {
      limited = true;
      onLimit();
    }
  };
  // Not connected to the speakers: nothing is heard back.
  source.connect(node);
  const end = () => {
    ended = true;
    node.port.onmessage = null;
    source.disconnect();
    node.disconnect();
    release(ctx);
  };
  return {
    stop: () => {
      if (!ended) end();
      return Promise.resolve(concat(parts.splice(0)));
    },
    cancel: () => {
      if (!ended) end();
      parts.length = 0;
    },
    seconds: () => samples / PCM_RATE,
  };
};
