// Speaking instead of typing (0.4.0): the microphone, recorded in memory.
//
// The microphone is asked for only when the person starts a recording, and let go (every track
// stopped, the audio context closed) as soon as it ends: stopped, thrown away or at its limit.
// The sound comes from an AudioWorklet (public/dictate-worklet.js, a file of the app's own, as
// the page's rules allow), is brought down to 16 kHz mono and kept as 16-bit samples in memory.
// Opening the microphone (`openMicrophone`) is shared with Talk's listener (0.4.1,
// src/lib/talk/listener.ts), which keeps the stream open for a whole conversation instead.
// Nothing is written anywhere: `stop` hands the samples to the caller, which sends them to the
// app's own speech engine and drops them.

import { isLoopbackAudioInput, listMicrophones, loadVoiceMicId, pickPhysicalMicrophone } from "./devices";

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

/** The microphone, open: its sound handed over a block at a time until `close`. */
export interface Microphone {
  /** Lets it go: every track stopped, the audio context closed. Safe to call more than once;
   *  no block is handed over after it. */
  close(): void;
}

export interface OpenMicrophoneOptions {
  /** Aborting it while the microphone opens lets everything go at once and rejects with the
   *  signal's reason (an `AbortError` unless another was given); aborting it once open is `close`. */
  signal?: AbortSignal;
  /** Called once, with `RecorderError("none")`, when the microphone goes away while open
   *  (unplugged, taken for exclusive use, permission revoked, the computer asleep): everything is
   *  let go first. Never called after `close`. Lost while opening, it rejects with that error
   *  instead. */
  onLost?: (err: RecorderError) => void;
  /** The browser's automatic gain too (Talk only). The mic button keeps 0.4.0's microphone
   *  without it: gain raised in the pauses would change what the speech engine's silence check
   *  hears (final review M-3). */
  autoGainControl?: boolean;
  /** Optional explicit audio input `deviceId` to open (`{ exact: deviceId }`). */
  deviceId?: string | null;
  /** When true and no explicit `deviceId` is given, avoid known system-audio/loopback inputs. */
  avoidLoopback?: boolean;
  /** Reports which microphone track was opened (and any skipped loopback input label). */
  onDeviceResolved?: (info: {
    deviceId: string;
    label: string;
    skippedLoopbackLabel?: string;
  }) => void;
}

/** The browser's own echo and noise handling on, one channel: the same for dictation and for
 *  Talk (whose echo cancellation keeps the reply's sound from the speakers out). Talk adds the
 *  browser's automatic gain (`autoGainControl`). */
function micConstraints(
  autoGainControl: boolean | undefined,
  deviceId?: string | null,
): MediaStreamConstraints {
  const audio: MediaTrackConstraints = {
    channelCount: 1,
    echoCancellation: true,
    noiseSuppression: true,
  };
  if (autoGainControl !== undefined) {
    audio.autoGainControl = autoGainControl;
  }
  const id = deviceId?.trim();
  if (id) {
    audio.deviceId = { exact: id };
  }
  return { audio };
}

function isDeviceNotFoundError(err: unknown): boolean {
  const name = typeof err === "object" && err !== null && "name" in err ? String(err.name) : "";
  return name === "OverconstrainedError" || name === "NotFoundError";
}

function stopStream(stream: MediaStream): void {
  for (const track of stream.getTracks()) track.stop();
}

function primaryAudioTrack(stream: MediaStream): MediaStreamTrack | undefined {
  const audioTracks =
    typeof stream.getAudioTracks === "function" ? stream.getAudioTracks() : stream.getTracks();
  return audioTracks[0];
}

/** Opens the microphone and hands each block of its sound to `onChunk`, at `PCM_RATE` as 16-bit
 *  samples, until `close`. Used by the recorder and by Talk's listener (src/lib/talk/listener.ts).
 *  Throws a `RecorderError` when the microphone can't be used, with everything let go. */
export async function openMicrophone(
  onChunk: (pcm: Int16Array) => void,
  opts: OpenMicrophoneOptions = {},
): Promise<Microphone> {
  const { signal, onLost, autoGainControl, avoidLoopback = false, onDeviceResolved } = opts;
  /** The microphone asked for; `null` for the system's own choice, or once it is not there. */
  let explicitDeviceId = opts.deviceId?.trim() || null;
  const aborted = () => signal?.aborted === true;
  const abortReason = (): unknown => signal?.reason ?? new DOMException("The microphone was let go.", "AbortError");
  if (aborted()) throw abortReason();
  const media = typeof navigator !== "undefined" ? navigator.mediaDevices : undefined;
  if (!media?.getUserMedia) throw new RecorderError("failed");

  let requestedId: string | null = explicitDeviceId;
  let skippedLoopbackLabel: string | undefined;

  if (avoidLoopback && !requestedId) {
    const devices = await listMicrophones();
    if (aborted()) throw abortReason();
    const hasLabels = devices.some((d) => d.hasLabel);
    if (hasLabels) {
      const osDefault = devices.find((d) => d.isDefault);
      if (osDefault?.isLoopback) {
        const phys = pickPhysicalMicrophone(devices);
        if (phys) {
          requestedId = phys.deviceId;
          skippedLoopbackLabel = osDefault.label;
        }
      }
    }
  }

  let stream: MediaStream;
  try {
    stream = await media.getUserMedia(micConstraints(autoGainControl, requestedId));
    if (aborted()) {
      stopStream(stream);
      throw abortReason();
    }
  } catch (err) {
    if (aborted()) throw abortReason();
    if (requestedId && isDeviceNotFoundError(err)) {
      try {
        requestedId = null;
        // The system's default from here on, checked below like any automatic choice.
        explicitDeviceId = null;
        skippedLoopbackLabel = undefined;
        stream = await media.getUserMedia(micConstraints(autoGainControl, null));
        if (aborted()) {
          stopStream(stream);
          throw abortReason();
        }
      } catch (retryErr) {
        throw aborted() ? abortReason() : mapError(retryErr);
      }
    } else {
      throw mapError(err);
    }
  }

  // Post-open loopback guard: when labels were hidden before permission was granted,
  // re-enumerate now and switch away from a loopback/system-audio default input.
  const firstTrack = primaryAudioTrack(stream);
  const openedLabel = firstTrack?.label ?? "";
  if (avoidLoopback && !explicitDeviceId && openedLabel && isLoopbackAudioInput(openedLabel)) {
    const devices = await listMicrophones();
    if (aborted()) {
      stopStream(stream);
      throw abortReason();
    }
    const openedId = firstTrack?.getSettings?.().deviceId;
    const phys = pickPhysicalMicrophone(devices, null, {
      ignoreDefault: true,
      excludeDeviceId: openedId ?? null,
    });
    if (phys && !phys.isLoopback && phys.deviceId !== openedId) {
      stopStream(stream);
      skippedLoopbackLabel = openedLabel;
      try {
        stream = await media.getUserMedia(micConstraints(autoGainControl, phys.deviceId));
        if (aborted()) {
          stopStream(stream);
          throw abortReason();
        }
      } catch (err) {
        throw aborted() ? abortReason() : mapError(err);
      }
    }
  }

  const resolvedTrack = primaryAudioTrack(stream);
  const resolvedDeviceId =
    resolvedTrack?.getSettings?.().deviceId ?? requestedId ?? "";
  const resolvedLabel = resolvedTrack?.label ?? "";

  const tracks = stream.getTracks();
  let ctx: AudioContext | null = null;
  let source: MediaStreamAudioSourceNode | null = null;
  let node: AudioWorkletNode | null = null;
  let closed = false;
  let opened = false;
  let lost = false;
  const close = () => {
    if (closed) return;
    closed = true;
    signal?.removeEventListener("abort", close);
    for (const track of tracks) track.removeEventListener("ended", onEnded);
    if (node) {
      node.port.onmessage = null;
      node.disconnect();
    }
    source?.disconnect();
    for (const track of tracks) track.stop();
    if (ctx) void ctx.close().catch(() => undefined);
  };
  function onEnded() {
    if (closed) return;
    lost = true;
    close();
    if (opened) onLost?.(new RecorderError("none"));
  }
  // From here on an abort or a lost microphone lets everything go at once, even while the worklet
  // loads (a module that never loads would otherwise keep the microphone).
  signal?.addEventListener("abort", close, { once: true });
  for (const track of tracks) track.addEventListener("ended", onEnded);
  /** Why opening stopped, when it was not a step failing. */
  const stopped = (): unknown => (aborted() ? abortReason() : lost ? new RecorderError("none") : null);
  try {
    if (closed || aborted()) throw stopped();
    const context = new AudioContext();
    ctx = context;
    // Made without a recent click (Talk starts by itself once its downloads finish) it may start
    // suspended. Not awaited: WebKit's resume can stay pending.
    if (context.state !== "running") void context.resume().catch(() => undefined);
    await context.audioWorklet.addModule(WORKLET_URL);
    if (closed || aborted()) throw stopped();
    const input = context.createMediaStreamSource(stream);
    source = input;
    const worklet = new AudioWorkletNode(context, "dictate-capture");
    node = worklet;
    const state = downsampler(context.sampleRate);
    worklet.port.onmessage = (event: MessageEvent<Float32Array>) => {
      if (closed) return;
      const pcm = toInt16(downsample(event.data, state));
      if (pcm.length > 0) onChunk(pcm);
    };
    // Not connected to the speakers: nothing is heard back.
    input.connect(worklet);
  } catch (err) {
    close();
    throw stopped() ?? mapError(err);
  }
  opened = true;
  onDeviceResolved?.({
    deviceId: resolvedDeviceId,
    label: resolvedLabel,
    ...(skippedLoopbackLabel ? { skippedLoopbackLabel } : {}),
  });
  return { close };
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

/** Opens the microphone and records until `stop` or `cancel`. Throws a `RecorderError`.
 *  A microphone lost mid-recording is let go by `openMicrophone` and the recording simply hears
 *  nothing more: `stop` still hands over what it heard (as in 0.4.0). */
export const createRecorder: RecorderFactory = async (onLimit) => {
  const parts: Int16Array[] = [];
  const max = MAX_RECORD_SECONDS * PCM_RATE;
  let samples = 0;
  let ended = false;
  let limited = false;
  const mic = await openMicrophone(
    (pcm) => {
      if (ended || samples >= max) return;
      const part = pcm.subarray(0, max - samples);
      parts.push(part);
      samples += part.length;
      if (samples >= max && !limited) {
        limited = true;
        onLimit();
      }
    },
    { avoidLoopback: true, deviceId: loadVoiceMicId() },
  );
  const end = () => {
    ended = true;
    mic.close();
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
