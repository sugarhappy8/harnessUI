// How the talk circle moves (0.4.1 T5, design section 2: "a circle that grows with the sound of
// your voice, and with the reply's, while it speaks").
//
// The level the circle follows is on the listener's scale (src/lib/talk/vad.ts `levelOf`: the RMS
// on a dB scale, a quiet room near 0.2, speech near 0.7..0.9). It is smoothed here, quick to rise
// and slow to fall, so the circle breathes with the voice instead of flickering with each frame.
//
// The reply's sound is read aloud's own loudness envelope (`readAloudLevel()`, from each piece's
// WAV bytes), not a Web Audio graph on its <audio> element: how the reply plays is never touched.
// When it cannot be known (a sound that is not plain 16-bit PCM), the circle pulses gently.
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

/** What the circle follows while the reply speaks: read aloud's RMS now (`readAloudLevel()`) on
 *  the listener's scale, or, when that cannot be known (`null`), the pulse at `ms`. */
export function speakingLevel(rms: number | null, ms: number): number {
  return rms === null ? pulse(ms) : visualLevel(levelOf(rms));
}
