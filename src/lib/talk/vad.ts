// Talk mode (0.4.1): where a person's turn starts and ends, from the microphone's sound.
//
// The listener feeds the 0.4.0 recorder's samples (16 kHz mono Int16, in chunks of any length)
// into `push`; the sound is cut into 20 ms frames (the remainder is carried to the next push) and
// each frame gives:
// - `level`: how loud it is, 0..1, for the circle on screen. The frame's RMS on a dB scale,
//   -50 dB (RMS 0.003, a quiet room) -> 0 to -10 dB (RMS 0.32) -> 1, since loudness is heard
//   logarithmically; speech sits near 0.7..0.9. Not smoothed here: the circle smooths it.
// - `start`: speech began. Waiting for one, a frame is speech when its RMS is over the START bar,
//   max(3 x floor, 0.01), and speech starts after 150 ms of such frames in a row. While the reply
//   plays (`setStrict(true)`) the bar is max(6 x floor, 0.02) and speech starts once 300 ms of
//   the last 400 ms (15 of 20 frames) was over it: speech dips between syllables, and an unbroken
//   run would let no voice interrupt the reply; a short echo burst is still not enough. (Normal
//   mode keeps the unbroken 150 ms: a syllable is about that long, so speech starts as quickly,
//   and two clicks close together cannot add up to a start.) Strict gates only the start: an
//   utterance under way goes on as it would.
// - `end`: inside an utterance a frame is speech over the lower CONTINUE bar,
//   max(2 x floor, 0.006, room), so quiet words trailing off are kept ("room" is below). The
//   utterance ends once 900 ms of the last 1000 ms (45 of 50 frames) was under it: a clean pause
//   of 900 ms ends it, an 850 ms one does not, and a room that jumps about now and then over the
//   bar (typing, a TV) cannot keep it going for ever. At least 160 ms of speech must have been
//   heard (counting the frames that started it, so "yes" or "stop" is enough; with the defaults
//   every start has that already). It holds the 300 ms before the first speech frame (so the
//   first word is not cut), the speech, and at most 200 ms after the speech's last frame over the
//   continue bar (a frame in a run of at least 60 ms over it: a lone frame is the room, not a
//   word). (900 of 1000 ms is Normal, the default. Settings → Voice → *How long a pause ends my
//   turn* can make the wait Short, 600 ms of the last 700, or Long, 1400 ms of the last 1500:
//   `talkPauseVad`, below, gives them as the options to start the detector with.)
// - `cancel`: nothing to transcribe; Talk goes back to listening. Either a start that went quiet
//   before enough speech was heard (only with a `minSpeechMs` over the start's), or a "start"
//   that is a noise, not a voice: for 3 s on end, the quietest frame of the last 1.2..1.6 s was
//   over the continue bar AND over 0.35 x the loudest of them. Speech rises and falls, by far
//   more than that, even when it is fluent and loud (its dips over the bar); a fan or a hum is
//   steady. Then the floor is set to that running minimum, so the fan is learned instead of read
//   as endless speech and sent to the speech engine (which makes words out of noise).
// - `limit`: the utterance reached 60 s (pre-roll included); it is handed over as it is and the
//   detector starts afresh (the next utterance needs its own start, with no pre-roll from the one
//   just handed over, so no sound is handed over twice).
//
// Calibration: for the first 400 ms of sound after `createVad` (not again after `reset`), nothing
// can start (levels still flow), and the floor is then the 20th percentile of those frames' RMS,
// held at 0.01 at most: a steady room is learned as it is, while someone talking from the first
// moment teaches only their dips, so they are heard at once.
//
// After that, the noise floor (RMS in -1..1 units) is a slow average of the frames that are not
// speech, learned only between utterances: never from speech frames, never from the gaps inside
// an utterance (they carry the tails of words), and never in strict mode (they carry the reply's
// own sound from the speakers, which would leave the bar too high once it stops). It rises slowly
// (about 2 s to follow a louder room, so a voice building up is not learned as noise) and falls
// faster (about 0.4 s, so the bar comes back down quickly when the room quietens). While waiting
// (not in strict mode) it is also kept at or under 1.5 x the running minimum (or 0.003, if that
// is higher), so a loud start (a long "heyyy" while calibrating) cannot leave it high once the
// room is quiet again. It is held at 0.05 at most: the start bar then stays at 0.15 or under,
// which a voice near the microphone still reaches.
//
// The running minimum and maximum: the quietest and loudest frames of the last 1.2..1.6 s, kept
// always (speech or not) as the extremes of four 400 ms windows, the current one included.
//
// The room: the level 95% of the frames between utterances stay under (followed in small
// multiplicative steps; not learned in strict mode). In a steady room it is just over the floor
// and changes nothing; in a room that jumps about it lifts the continue bar over the room's
// usual peaks.
//
// Known limits: a held sound of over about 4.5 s that stays within a factor of 3 of itself (a
// long sung note, a drone) is cancelled as a noise. A room steadily louder than 0.15 (the highest
// start bar) starts and is cancelled again every few seconds: nothing is sent, but Talk shows
// *Hearing you* for a moment each time. A room hovering right at the continue bar whose quietest
// frames dip under it is neither ended nor cancelled, and runs to the 60 s limit.
//
// Pure and deterministic: no timers, no clock (time is counted in samples), and nothing allocated
// per frame but the events themselves; the audio handed over is a copy.

import type { TalkPausePref } from "../../components/voice/types";

export interface VadOptions {
  /** Samples per second of the sound pushed. */
  sampleRate: number;
  /** Samples per frame (20 ms at 16 kHz). */
  frameSamples: number;
  /** Waiting for a start, a frame is speech over max(floorMultiplier x floor, minThreshold)... */
  floorMultiplier: number;
  minThreshold: number;
  /** ...or, in strict mode, over max(strictFloorMultiplier x floor, strictMinThreshold). */
  strictFloorMultiplier: number;
  strictMinThreshold: number;
  /** In an utterance, over max(continueFloorMultiplier x floor, continueMinThreshold, room). */
  continueFloorMultiplier: number;
  continueMinThreshold: number;
  /** Speech frames in a row before speech starts... */
  startMs: number;
  /** ...in strict mode, speech frames within the last strictWindowMs. */
  strictStartMs: number;
  strictWindowMs: number;
  /** An utterance ends once this much of the last endWindowMs was under the continue bar... */
  endMs: number;
  endWindowMs: number;
  /** ...and this much speech was heard, the start's frames included (otherwise: cancel). */
  minSpeechMs: number;
  /** Kept from before the first speech frame. */
  preRollMs: number;
  /** Kept after the last speech frame. */
  trailMs: number;
  /** The longest utterance, pre-roll included. */
  limitMs: number;
  /** The noise floor before anything is learned (RMS, -1..1 units). */
  initialFloor: number;
  /** The highest the noise floor goes. */
  maxFloor: number;
  /** Per non-speech frame, how far the floor moves toward a louder frame (~2 s to follow)... */
  floorRise: number;
  /** ...and toward a quieter one (~0.4 s). */
  floorFall: number;
  /** While waiting, the floor is at most this x the running minimum (or initialFloor). */
  floorOverMin: number;
  /** The first sound after `createVad` that only teaches the floor (0: none)... */
  calibrateMs: number;
  /** ...as this quantile of its frames' RMS... */
  calibrateQuantile: number;
  /** ...held at this at most. */
  calibrateMaxFloor: number;
  /** The span of the running minimum and maximum (four windows of a quarter of it). */
  minWindowMs: number;
  /** An utterance is a noise once, for this long, the running minimum was over the continue
   *  bar and over steadyRatio x the running maximum. */
  stuckMs: number;
  steadyRatio: number;
  /** The share of the frames between utterances the room level is over. */
  roomQuantile: number;
}

export const VAD_DEFAULTS: Readonly<VadOptions> = Object.freeze({
  sampleRate: 16_000,
  frameSamples: 320,
  floorMultiplier: 3,
  minThreshold: 0.01,
  strictFloorMultiplier: 6,
  strictMinThreshold: 0.02,
  continueFloorMultiplier: 2,
  continueMinThreshold: 0.006,
  startMs: 150,
  strictStartMs: 300,
  strictWindowMs: 400,
  endMs: 900,
  endWindowMs: 1000,
  minSpeechMs: 160,
  preRollMs: 300,
  trailMs: 200,
  limitMs: 60_000,
  initialFloor: 0.003,
  maxFloor: 0.05,
  floorRise: 0.01,
  floorFall: 0.05,
  floorOverMin: 1.5,
  calibrateMs: 400,
  calibrateQuantile: 0.2,
  calibrateMaxFloor: 0.01,
  minWindowMs: 1600,
  stuckMs: 3000,
  steadyRatio: 0.35,
  roomQuantile: 0.95,
});

/** The end timings of each pause *How long a pause ends my turn* offers (0.5.0 A8.2): how much of
 *  the last `endWindowMs` must be quiet before the turn is over. Normal is the detector's own
 *  (`VAD_DEFAULTS`: 900 of 1000 ms), so it changes nothing. */
const PAUSE_TIMINGS: Readonly<Record<TalkPausePref, Readonly<Partial<VadOptions>>>> = {
  short: { endMs: 600, endWindowMs: 700 },
  normal: {},
  long: { endMs: 1400, endWindowMs: 1500 },
};

/** The detector's options for the pause chosen in Settings → Voice, to pass as `createVad`'s (or
 *  the listener's `vad`). A new object each time. A word it does not know is Normal. */
export function talkPauseVad(pause: TalkPausePref): Partial<VadOptions> {
  return { ...PAUSE_TIMINGS[pause] };
}

export type VadEvent =
  | { type: "level"; level: number }
  | { type: "start" }
  | { type: "end"; audio: Int16Array }
  | { type: "cancel" }
  | { type: "limit"; audio: Int16Array };

export interface Vad {
  /** Feeds samples (any length); returns what they made happen, in order. */
  push(samples: Int16Array): VadEvent[];
  /** Raises the bar to start (for while the reply plays through the speakers). */
  setStrict(on: boolean): void;
  /** The utterance under way, all of it so far: the pre-roll, the speech that started it and the
   *  samples still carried. A copy; empty while there is none. */
  pending(): Int16Array;
  /** Forgets the sound so far (a pending utterance, carried samples); keeps what was learned of
   *  the room (floor, running extremes, room level) and the strict setting, and does not
   *  calibrate again. */
  reset(): void;
}

const LEVEL_FLOOR_DB = -50;
const LEVEL_TOP_DB = -10;

/** A frame's RMS (-1..1 units) as 0..1: -50 dB -> 0, -10 dB -> 1, clamped. */
export function levelOf(rms: number): number {
  if (!(rms > 0)) return 0;
  const level = (20 * Math.log10(rms) - LEVEL_FLOOR_DB) / (LEVEL_TOP_DB - LEVEL_FLOOR_DB);
  return level < 0 ? 0 : level > 1 ? 1 : level;
}

/** The windows of the running minimum and maximum, the current one included. */
const MIN_WINDOWS = 4;
/** Over-bar frames in a row that make a frame part of the speech (for the trim). */
const SPEECH_RUN = 3;
/** The room level's step per frame (a fraction of itself). */
const ROOM_STEP = 0.05;

/** A fixed-size record of the last frames' yes/no, with the count of yes. */
interface Bits {
  bits: Uint8Array;
  head: number;
  count: number;
}

function bits(n: number): Bits {
  return { bits: new Uint8Array(n), head: 0, count: 0 };
}

function addBit(b: Bits, on: boolean) {
  const v = on ? 1 : 0;
  b.count += v - b.bits[b.head]!;
  b.bits[b.head] = v;
  b.head = (b.head + 1) % b.bits.length;
}

function clearBits(b: Bits) {
  b.bits.fill(0);
  b.head = 0;
  b.count = 0;
}

export function createVad(opts: Partial<VadOptions> = {}): Vad {
  const o: VadOptions = { ...VAD_DEFAULTS, ...opts };
  const F = o.frameSamples;
  const toFrames = (ms: number) => (ms * o.sampleRate) / 1000 / F;
  const frames = (ms: number) => Math.max(1, Math.ceil(toFrames(ms)));
  const startFrames = frames(o.startMs);
  const strictStartFrames = frames(o.strictStartMs);
  const strictWindowFrames = Math.max(frames(o.strictWindowMs), strictStartFrames);
  const endFrames = frames(o.endMs);
  const endWindowFrames = Math.max(frames(o.endWindowMs), endFrames);
  const minSpeechFrames = frames(o.minSpeechMs);
  const stuckFrames = frames(o.stuckMs);
  const windowFrames = frames(o.minWindowMs / MIN_WINDOWS);
  const preRollFrames = Math.round(toFrames(o.preRollMs));
  const calibrateFrames = Math.max(0, Math.round(toFrames(o.calibrateMs)));
  const trailSamples = Math.round((o.trailMs * o.sampleRate) / 1000);
  const limitSamples = Math.max(F, Math.round((o.limitMs * o.sampleRate) / 1000));

  // The frames before a start: the pre-roll plus the longest speech that starts.
  const ringFrames = preRollFrames + Math.max(startFrames, strictWindowFrames);
  const ring = new Int16Array(ringFrames * F);
  // The utterance; whole frames, at least the limit (checked after each frame) or a start's frames.
  const utt = new Int16Array(Math.max(Math.ceil(limitSamples / F), ringFrames) * F);
  // The samples of an unfinished frame, carried to the next push.
  const rem = new Int16Array(F);
  // Waiting: which of the last frames were over the start bar (strict mode's window).
  const seen = bits(strictWindowFrames);
  // In an utterance: which of the last frames were under the continue bar.
  const under = bits(endWindowFrames);
  // The calibration frames' RMS.
  const calibration = new Float64Array(calibrateFrames);
  // The extremes of the finished windows of the running minimum and maximum.
  const minima = new Float64Array(MIN_WINDOWS - 1).fill(Infinity);
  const maxima = new Float64Array(MIN_WINDOWS - 1).fill(0);

  let floor = o.initialFloor;
  let room = o.initialFloor;
  let strict = false;
  let calibrated = 0; // calibration frames heard (kept by reset)
  let windowMin = Infinity; // the current window's extremes...
  let windowMax = 0;
  let windowCount = 0; // ...over this many frames
  let windowsHead = 0;
  let remLen = 0;
  let ringHead = 0; // the slot the next frame goes in
  let ringCount = 0; // frames held (up to ringFrames)
  let run = 0; // speech frames in a row while waiting for a start
  let inUtt = false;
  let uttLen = 0;
  let heard = 0; // speech frames in the utterance, the start's run included
  let loud = 0; // frames over the continue bar in a row in the utterance
  let steady = 0; // frames in a row the sound looked like a steady noise
  let lastSpeechEnd = 0; // where the speech's last frame ends in `utt`

  function forget() {
    ringHead = 0;
    ringCount = 0;
    run = 0;
    clearBits(seen);
    clearBits(under);
    inUtt = false;
    uttLen = 0;
    heard = 0;
    loud = 0;
    steady = 0;
    lastSpeechEnd = 0;
  }

  function utterance(): Int16Array {
    return utt.slice(0, Math.min(uttLen, lastSpeechEnd + trailSamples));
  }

  function runningMin(): number {
    let m = windowMin;
    for (let k = 0; k < minima.length; k++) if (minima[k]! < m) m = minima[k]!;
    return m;
  }

  function runningMax(): number {
    let m = windowMax;
    for (let k = 0; k < maxima.length; k++) if (maxima[k]! > m) m = maxima[k]!;
    return m;
  }

  function track(rms: number) {
    if (rms < windowMin) windowMin = rms;
    if (rms > windowMax) windowMax = rms;
    if (++windowCount < windowFrames) return;
    if (minima.length > 0) {
      minima[windowsHead] = windowMin;
      maxima[windowsHead] = windowMax;
      windowsHead = (windowsHead + 1) % minima.length;
      windowMin = Infinity;
      windowMax = 0;
    } else {
      // A single window: it is the whole span, started afresh with this frame.
      windowMin = rms;
      windowMax = rms;
    }
    windowCount = 0;
  }

  function finishCalibration() {
    const sorted = calibration.slice().sort();
    const at = Math.min(sorted.length - 1, Math.max(0, Math.floor(o.calibrateQuantile * (sorted.length - 1))));
    floor = Math.min(sorted[at]!, o.calibrateMaxFloor, o.maxFloor);
    room = floor;
  }

  /** Between utterances, out of strict mode: the room teaches the floor and the room level. */
  function learn(rms: number, speech: boolean) {
    room *= rms > room ? 1 + ROOM_STEP * o.roomQuantile : 1 - ROOM_STEP * (1 - o.roomQuantile);
    if (!speech) floor += (rms > floor ? o.floorRise : o.floorFall) * (rms - floor);
    const cap = Math.max(o.floorOverMin * runningMin(), o.initialFloor);
    if (floor > cap) floor = cap;
    if (floor > o.maxFloor) floor = o.maxFloor;
  }

  function frame(src: Int16Array, off: number, out: VadEvent[]) {
    // Copies the frame (into the utterance, or the ring while waiting) and sums its power.
    const dst = inUtt ? utt : ring;
    const base = inUtt ? uttLen : ringHead * F;
    let sum = 0;
    for (let i = 0; i < F; i++) {
      const s = src[off + i]!;
      dst[base + i] = s;
      sum += s * s;
    }
    const rms = Math.sqrt(sum / F) / 32768;
    out.push({ type: "level", level: levelOf(rms) });
    track(rms);

    if (!inUtt) {
      ringHead = (ringHead + 1) % ringFrames;
      if (ringCount < ringFrames) ringCount++;
      if (calibrated < calibrateFrames) {
        calibration[calibrated++] = rms;
        if (calibrated === calibrateFrames) finishCalibration();
        return;
      }
      const bar = strict
        ? Math.max(o.strictFloorMultiplier * floor, o.strictMinThreshold)
        : Math.max(o.floorMultiplier * floor, o.minThreshold);
      const speech = rms > bar;
      addBit(seen, speech);
      run = speech ? run + 1 : 0;
      // The frames of the speech that starts: the run, or (strict) the window from its first
      // speech frame on.
      let span = 0;
      let speechFrames = 0;
      if (strict) {
        if (seen.count >= strictStartFrames) {
          span = strictWindowFrames;
          while (seen.bits[(seen.head + strictWindowFrames - span) % strictWindowFrames] === 0) span--;
          speechFrames = seen.count;
        }
      } else if (run >= startFrames) {
        span = run;
        speechFrames = run;
      }
      if (span === 0) {
        if (!strict) learn(rms, speech);
        return;
      }
      // Speech: the utterance is the pre-roll and the speech so far, oldest first.
      const n = Math.min(ringCount, span + preRollFrames);
      let slot = (ringHead - n + ringFrames) % ringFrames;
      for (let k = 0; k < n; k++) {
        utt.set(ring.subarray(slot * F, slot * F + F), k * F);
        slot = (slot + 1) % ringFrames;
      }
      inUtt = true;
      uttLen = n * F;
      heard = speechFrames;
      loud = run;
      steady = 0;
      lastSpeechEnd = uttLen;
      run = 0;
      clearBits(seen);
      out.push({ type: "start" });
    } else {
      uttLen += F;
      const bar = Math.max(o.continueFloorMultiplier * floor, o.continueMinThreshold, room);
      const over = rms > bar;
      addBit(under, !over);
      if (over) {
        heard++;
        if (++loud >= SPEECH_RUN) lastSpeechEnd = uttLen;
      } else {
        loud = 0;
      }
      const min = runningMin();
      steady = min > bar && min > o.steadyRatio * runningMax() ? steady + 1 : 0;
    }

    if (uttLen >= limitSamples) {
      out.push({ type: "limit", audio: utterance() });
      forget();
    } else if (steady >= stuckFrames) {
      // A steady sound: a noise, not a voice. The room is what its quietest moments are.
      floor = Math.min(runningMin(), o.maxFloor);
      out.push({ type: "cancel" });
      forget();
    } else if (under.count >= endFrames) {
      out.push(heard >= minSpeechFrames ? { type: "end", audio: utterance() } : { type: "cancel" });
      forget();
    }
  }

  return {
    push(samples) {
      const out: VadEvent[] = [];
      const n = samples.length;
      let i = 0;
      if (remLen > 0) {
        const take = Math.min(F - remLen, n);
        for (let k = 0; k < take; k++) rem[remLen + k] = samples[k]!;
        remLen += take;
        i = take;
        if (remLen < F) return out;
        frame(rem, 0, out);
        remLen = 0;
      }
      for (; i + F <= n; i += F) frame(samples, i, out);
      for (; i < n; i++) rem[remLen++] = samples[i]!;
      return out;
    },
    setStrict(on) {
      strict = on;
    },
    pending() {
      if (!inUtt) return new Int16Array(0);
      const out = new Int16Array(uttLen + remLen);
      out.set(utt.subarray(0, uttLen));
      out.set(rem.subarray(0, remLen), uttLen);
      return out;
    },
    reset() {
      remLen = 0;
      forget();
    },
  };
}
