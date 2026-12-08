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
// - `end`: inside an utterance a frame is speech over the lower CONTINUE bar, max(2 x floor,
//   0.006), so quiet words trailing off are kept. The utterance ends after 900 ms of frames under
//   it, once at least 160 ms of speech was heard (counting the frames that started it, so "yes"
//   or "stop" is enough; with the defaults every start has that already). It holds the 300 ms before the first speech frame (so the first word is
//   not cut), the speech, and at most 200 ms after the last frame over the continue bar.
// - `cancel`: nothing to transcribe; Talk goes back to listening. Either a start that went quiet
//   before enough speech was heard (only with a `minSpeechMs` over the start's), or a "start" that is a noise, not a voice:
//   2 s without a single frame under the continue bar (speech always dips between words). Then
//   the floor is set to the room's running minimum (below), so a fan that comes on is learned
//   instead of read as endless speech and sent to the speech engine (which makes words out of
//   noise).
// - `limit`: the utterance reached 60 s (pre-roll included); it is handed over as it is and the
//   detector starts afresh (the next utterance needs its own start, with no pre-roll from the one
//   just handed over, so no sound is handed over twice).
//
// Calibration: for the first 400 ms of sound after `createVad` (not again after `reset`), nothing
// can start (levels still flow), and the floor is then the 20th percentile of those frames' RMS,
// held at 0.02 at most: a steady room (even louder than the first bar) is learned as it is, while
// someone talking from the first moment teaches only their dips, so they are heard at once.
//
// After that, the noise floor (RMS in -1..1 units) is a slow average of the frames that are not
// speech, learned only between utterances: never from speech frames, never from the gaps inside
// an utterance (they carry the tails of words), and never in strict mode (they carry the reply's
// own sound from the speakers, which would leave the bar too high once it stops). It rises slowly
// (about 2 s to follow a louder room, so a voice building up is not learned as noise) and falls
// faster (about 0.4 s, so the bar comes back down quickly when the room quietens). It is held at
// 0.05 at most: the start bar then stays at 0.15 or under, which a voice near the microphone
// still reaches, so a loud room cannot make speech impossible.
//
// The running minimum: the quietest frame of the last 1.2..1.6 s, kept always (speech or not) as
// the minima of four 400 ms windows, the current one included.
//
// Known limits: fluent speech with no dip under the continue bar for 2 s (a very reverberant
// room, run-on speech) is cancelled as a noise; and a room steadily over about 0.1 RMS (twice the
// highest floor, louder than most speech) stays over the continue bar, so an utterance there only
// stops at the 60 s limit.
//
// Pure and deterministic: no timers, no clock (time is counted in samples), and nothing allocated
// per frame but the events themselves; the audio handed over is a copy.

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
  /** In an utterance, over max(continueFloorMultiplier x floor, continueMinThreshold). */
  continueFloorMultiplier: number;
  continueMinThreshold: number;
  /** Speech frames in a row before speech starts... */
  startMs: number;
  /** ...in strict mode, speech frames within the last strictWindowMs. */
  strictStartMs: number;
  strictWindowMs: number;
  /** Frames under the continue bar in a row that end an utterance... */
  endMs: number;
  /** ...once this much speech was heard, the start's frames included (otherwise: cancel). */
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
  /** The first sound after `createVad` that only teaches the floor (0: none)... */
  calibrateMs: number;
  /** ...as this quantile of its frames' RMS... */
  calibrateQuantile: number;
  /** ...held at this at most. */
  calibrateMaxFloor: number;
  /** The span of the running minimum (four windows of a quarter of it). */
  minWindowMs: number;
  /** An utterance with no frame under the continue bar for this long is a noise: cancelled. */
  stuckMs: number;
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
  minSpeechMs: 160,
  preRollMs: 300,
  trailMs: 200,
  limitMs: 60_000,
  initialFloor: 0.003,
  maxFloor: 0.05,
  floorRise: 0.01,
  floorFall: 0.05,
  calibrateMs: 400,
  calibrateQuantile: 0.2,
  calibrateMaxFloor: 0.02,
  minWindowMs: 1600,
  stuckMs: 2000,
});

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
  /** Forgets the sound so far (a pending utterance, carried samples); keeps the learned noise
   *  floor, the running minimum and the strict setting, and does not calibrate again. */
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

/** The windows of the running minimum, the current one included. */
const MIN_WINDOWS = 4;

export function createVad(opts: Partial<VadOptions> = {}): Vad {
  const o: VadOptions = { ...VAD_DEFAULTS, ...opts };
  const F = o.frameSamples;
  const toFrames = (ms: number) => (ms * o.sampleRate) / 1000 / F;
  const frames = (ms: number) => Math.max(1, Math.ceil(toFrames(ms)));
  const startFrames = frames(o.startMs);
  const strictWindowFrames = Math.max(frames(o.strictWindowMs), frames(o.strictStartMs));
  const strictStartFrames = frames(o.strictStartMs);
  const endFrames = frames(o.endMs);
  const minSpeechFrames = frames(o.minSpeechMs);
  const stuckFrames = frames(o.stuckMs);
  const windowFrames = frames(o.minWindowMs / MIN_WINDOWS);
  const preRollFrames = Math.round(toFrames(o.preRollMs));
  const calibrateFrames = Math.max(0, Math.round(toFrames(o.calibrateMs)));
  const trailSamples = Math.round((o.trailMs * o.sampleRate) / 1000);
  const limitSamples = Math.max(F, Math.round((o.limitMs * o.sampleRate) / 1000));

  // The frames before a start: the pre-roll plus the longest run of speech frames that starts.
  const ringFrames = preRollFrames + Math.max(startFrames, strictWindowFrames);
  const ring = new Int16Array(ringFrames * F);
  // The utterance; whole frames, at least the limit (checked after each frame) or a start's frames.
  const utt = new Int16Array(Math.max(Math.ceil(limitSamples / F), ringFrames) * F);
  // The samples of an unfinished frame, carried to the next push.
  const rem = new Int16Array(F);
  // Which of the last strictWindowFrames frames were over the start bar (1), oldest at `seenHead`.
  const seen = new Uint8Array(strictWindowFrames);
  // The calibration frames' RMS.
  const calibration = new Float64Array(calibrateFrames);
  // The minima of the finished windows of the running minimum.
  const minima = new Float64Array(MIN_WINDOWS - 1).fill(Infinity);

  let floor = o.initialFloor;
  let strict = false;
  let calibrated = 0; // calibration frames heard (kept by reset)
  let windowMin = Infinity; // the current window's minimum...
  let windowCount = 0; // ...over this many frames
  let minimaHead = 0;
  let remLen = 0;
  let ringHead = 0; // the slot the next frame goes in
  let ringCount = 0; // frames held (up to ringFrames)
  let run = 0; // speech frames in a row while waiting for a start
  let seenHead = 0;
  let seenCount = 0; // speech frames in `seen`
  let inUtt = false;
  let uttLen = 0;
  let heard = 0; // speech frames in the utterance, the start's run included
  let quiet = 0; // frames under the continue bar in a row in the utterance
  let loud = 0; // frames over the continue bar in a row in the utterance, the start's run included
  let lastSpeechEnd = 0; // where the last speech frame ends in `utt`

  function forget() {
    ringHead = 0;
    ringCount = 0;
    run = 0;
    seen.fill(0);
    seenHead = 0;
    seenCount = 0;
    inUtt = false;
    uttLen = 0;
    heard = 0;
    quiet = 0;
    loud = 0;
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

  function track(rms: number) {
    if (rms < windowMin) windowMin = rms;
    if (++windowCount < windowFrames) return;
    if (minima.length > 0) {
      minima[minimaHead] = windowMin;
      minimaHead = (minimaHead + 1) % minima.length;
      windowMin = Infinity;
    } else {
      // A single window: it is the whole span, started afresh with this frame.
      windowMin = rms;
    }
    windowCount = 0;
  }

  function finishCalibration() {
    const sorted = calibration.slice().sort();
    const at = Math.min(sorted.length - 1, Math.max(0, Math.floor(o.calibrateQuantile * (sorted.length - 1))));
    floor = Math.min(sorted[at]!, o.calibrateMaxFloor, o.maxFloor);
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
      const speech = rms > bar ? 1 : 0;
      seenCount += speech - seen[seenHead]!;
      seen[seenHead] = speech;
      seenHead = (seenHead + 1) % strictWindowFrames;
      if (!speech) {
        run = 0;
        if (!strict) {
          floor += (rms > floor ? o.floorRise : o.floorFall) * (rms - floor);
          if (floor > o.maxFloor) floor = o.maxFloor;
        }
        return;
      }
      run++;
      // The frames of the speech that started: the run, or (strict) the window from its first
      // speech frame on.
      let span = run;
      let speechFrames = run;
      if (strict) {
        if (seenCount < strictStartFrames) return;
        span = strictWindowFrames;
        while (seen[(seenHead + strictWindowFrames - span) % strictWindowFrames] === 0) span--;
        speechFrames = seenCount;
      } else if (run < startFrames) {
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
      quiet = 0;
      lastSpeechEnd = uttLen;
      run = 0;
      seen.fill(0);
      seenCount = 0;
      out.push({ type: "start" });
    } else {
      uttLen += F;
      if (rms > Math.max(o.continueFloorMultiplier * floor, o.continueMinThreshold)) {
        heard++;
        loud++;
        quiet = 0;
        lastSpeechEnd = uttLen;
      } else {
        loud = 0;
        quiet++;
      }
    }

    if (uttLen >= limitSamples) {
      out.push({ type: "limit", audio: utterance() });
      forget();
    } else if (loud >= stuckFrames) {
      // Never a dip: a noise, not a voice. The room is what its quietest moments are.
      floor = Math.min(runningMin(), o.maxFloor);
      out.push({ type: "cancel" });
      forget();
    } else if (quiet >= endFrames) {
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
    reset() {
      remLen = 0;
      forget();
    },
  };
}
