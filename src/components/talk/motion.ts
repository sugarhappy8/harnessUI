// How the talk circle moves (0.4.1 T5, design section 2: "a circle that grows with the sound of
// your voice, and with the reply's, while it speaks").
//
// The level the circle follows is on the listener's scale (src/lib/talk/vad.ts `levelOf`: the RMS
// on a dB scale, a quiet room near 0.2, speech near 0.7..0.9). It is smoothed here, quick to rise
// and slow to fall, so the circle breathes with the voice instead of flickering with each frame.
//
// The reply's sound is read from the one <audio> element reading aloud plays through
// (`readAloudAudio()`), with a WebAudio AnalyserNode. A media element can be given to
// `createMediaElementSource` only once in its life, and from then on its sound goes only where
// that source is connected: so there is one source per element (kept in a WeakMap), connected
// through the analyser to the speakers, and it is only made while the context runs (a suspended
// context would silence the reply). Anything that fails leaves the circle on a gentle pulse.
import { levelOf } from "../../lib/talk/vad";

/** The circle's growth at full level: 96 px -> about 130 px. */
export const MAX_SCALE = 1.35;
/** Rising and falling time constants of the smoothing, in milliseconds. */
export const ATTACK_MS = 60;
export const RELEASE_MS = 250;
/** Under this level the circle does not grow (a quiet room, the listener's floor). */
const QUIET = 0.3;
/** At this level and over it the circle is at its full size. */
const LOUD = 0.9;

function clamp01(x: number): number {
  return Number.isNaN(x) ? 0 : x < 0 ? 0 : x > 1 ? 1 : x;
}

/** How much a level (the listener's 0..1) shows: 0 for a quiet room, 1 for loud speech. */
export function visualLevel(level: number): number {
  return clamp01((level - QUIET) / (LOUD - QUIET));
}

/** `prev` moved toward `target` over `dtMs`: with `ATTACK_MS` rising, `RELEASE_MS` falling. */
export function smooth(prev: number, target: number, dtMs: number): number {
  if (!(dtMs > 0)) return prev;
  const tau = target > prev ? ATTACK_MS : RELEASE_MS;
  return prev + (target - prev) * (1 - Math.exp(-dtMs / tau));
}

/** The circle's scale for a shown level (0..1). */
export function scaleOf(v: number): number {
  return 1 + (MAX_SCALE - 1) * clamp01(v);
}

/** A gentle pulse (0..1) for when the reply's sound cannot be read: one breath every 1.6 s. */
export function pulse(ms: number): number {
  return 0.25 + 0.2 * (0.5 - 0.5 * Math.cos((ms / 1600) * 2 * Math.PI));
}

let context: AudioContext | null = null;
/** False once making the context failed: it is not tried again. */
let contextFailed = false;
const analysers = new WeakMap<HTMLMediaElement, AnalyserNode>();
/** Elements whose source could not be made: never asked again (a second ask would throw). */
const refused = new WeakSet<HTMLMediaElement>();

function audioContext(): AudioContext | null {
  if (context !== null || contextFailed) return context;
  try {
    const Ctor = (globalThis as { AudioContext?: typeof AudioContext }).AudioContext;
    if (typeof Ctor !== "function") {
      contextFailed = true;
      return null;
    }
    context = new Ctor();
  } catch {
    contextFailed = true;
  }
  return context;
}

function resume(ctx: AudioContext): void {
  try {
    void ctx.resume().catch(() => undefined);
  } catch {
    // Nothing to do: the circle pulses instead.
  }
}

/** Makes (or wakes) the context from the Talk button's press, so it may run: a browser lets an
 *  audio context start only from something the person did. */
export function primeTalkAudio(): void {
  const ctx = audioContext();
  if (ctx) resume(ctx);
}

/** The analyser on `el`'s sound, made the first time (one per element); `null` when it cannot
 *  be read: no WebAudio, the context not running, or the element's source refused. */
export function replyAnalyser(el: HTMLMediaElement): AnalyserNode | null {
  const have = analysers.get(el);
  if (have) return have;
  if (refused.has(el)) return null;
  const ctx = audioContext();
  if (!ctx) return null;
  if (ctx.state !== "running") {
    resume(ctx);
    return null;
  }
  let source: MediaElementAudioSourceNode;
  try {
    source = ctx.createMediaElementSource(el);
  } catch {
    refused.add(el);
    return null;
  }
  try {
    const analyser = ctx.createAnalyser();
    analyser.fftSize = 1024;
    source.connect(analyser);
    analyser.connect(ctx.destination);
    analysers.set(el, analyser);
    return analyser;
  } catch {
    // The source exists now: its sound must still reach the speakers.
    refused.add(el);
    try {
      source.connect(ctx.destination);
    } catch {
      // Nothing more can be done here.
    }
    return null;
  }
}

let samples: Float32Array<ArrayBuffer> | null = null;

/** The sound's level now, on the listener's scale (`levelOf` of its RMS). */
export function analyserLevel(analyser: AnalyserNode): number {
  const size = analyser.fftSize;
  if (samples === null || samples.length !== size) samples = new Float32Array(size);
  analyser.getFloatTimeDomainData(samples);
  let sum = 0;
  for (let i = 0; i < size; i++) sum += samples[i]! * samples[i]!;
  return levelOf(Math.sqrt(sum / size));
}

/** For tests: forget the context and what it was given. */
export function resetTalkAudioForTests(): void {
  context = null;
  contextFailed = false;
  samples = null;
}
