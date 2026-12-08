// Talk mode (0.4.1): where a person's turn starts and ends, from the microphone's sound.
//
// The listener feeds the 0.4.0 recorder's samples (16 kHz mono Int16, in chunks of any length)
// into `push`; the sound is cut into 20 ms frames (the remainder is carried to the next push) and
// each frame gives:
// - `level`: how loud it is, 0..1, for the circle on screen. The frame's RMS on a dB scale,
//   -60 dB (RMS 0.001) -> 0 to 0 dB (full scale) -> 1, since loudness is heard logarithmically;
//   quiet speech (~0.03) sits near 0.5.
// - `start`: speech began. A frame is speech when its RMS is over max(3 x floor, 0.01) (while the
//   reply plays, `setStrict(true)`: max(6 x floor, 0.02)); speech starts after 150 ms of speech
//   frames in a row (strict: 300 ms).
// - `end`: the utterance, after 900 ms of non-speech frames once at least 300 ms of speech was
//   heard: the 300 ms before the first speech frame (so the first word is not cut), the speech,
//   and at most 200 ms after the last speech frame.
// - `cancel`: a start that went quiet for 900 ms before 300 ms of speech was heard (a cough, a
//   door, a word from the speakers). Nothing to transcribe; Talk goes back to listening.
// - `limit`: the utterance reached 60 s (pre-roll included); it is handed over as it is and the
//   detector starts afresh (the next utterance needs its own start, with no pre-roll from the one
//   just handed over, so no sound is handed over twice).
//
// Calibration: for the first 400 ms of sound after `createVad` (not again after `reset`), every
// frame teaches the floor and nothing can start (levels still flow); then the floor is the mean
// RMS of those frames, held at 0.05 at most. A room that is steadily louder than the first bar
// (a fan near the microphone) is so learned as noise instead of read as endless speech. Someone
// speaking in those first 400 ms raises the floor for a while; it falls back within a second or
// so of quiet.
//
// After that, the noise floor (RMS in -1..1 units, initially 0.003) is a slow average of the frames that are
// not speech, learned only between utterances: never from speech frames, never from the quiet
// gaps inside an utterance (they carry the tails of words), and never in strict mode (they carry
// the reply's own sound from the speakers, which would leave the bar too high once it stops). It
// rises slowly (about 2 s to follow a louder room, so a voice building up is not learned as
// noise) and falls faster (about 0.4 s, so the bar comes back down quickly when the room quietens).
// It is held at 0.05 at most: the bar then stays at 0.15 or under, which a voice near the
// microphone still reaches, so a loud room cannot make speech impossible.
//
// Pure and deterministic: no timers, no clock (time is counted in samples), and nothing allocated
// per frame but the events themselves; the audio handed over is a copy.

export interface VadOptions {
  /** Samples per second of the sound pushed. */
  sampleRate: number;
  /** Samples per frame (20 ms at 16 kHz). */
  frameSamples: number;
  /** A frame is speech over max(floorMultiplier x floor, minThreshold)... */
  floorMultiplier: number;
  minThreshold: number;
  /** ...or, in strict mode, over max(strictFloorMultiplier x floor, strictMinThreshold). */
  strictFloorMultiplier: number;
  strictMinThreshold: number;
  /** Speech frames in a row before speech starts (strict mode: strictStartMs). */
  startMs: number;
  strictStartMs: number;
  /** Non-speech frames in a row that end an utterance... */
  endMs: number;
  /** ...once this much speech was heard (otherwise it is cancelled). */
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
  /** The first sound after `createVad` that only teaches the floor (0: none). */
  calibrateMs: number;
}

export const VAD_DEFAULTS: Readonly<VadOptions> = Object.freeze({
  sampleRate: 16_000,
  frameSamples: 320,
  floorMultiplier: 3,
  minThreshold: 0.01,
  strictFloorMultiplier: 6,
  strictMinThreshold: 0.02,
  startMs: 150,
  strictStartMs: 300,
  endMs: 900,
  minSpeechMs: 300,
  preRollMs: 300,
  trailMs: 200,
  limitMs: 60_000,
  initialFloor: 0.003,
  maxFloor: 0.05,
  floorRise: 0.01,
  floorFall: 0.05,
  calibrateMs: 400,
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
   *  floor and the strict setting, and does not calibrate again. */
  reset(): void;
}

/** A frame's RMS (-1..1 units) as 0..1: -60 dB -> 0, 0 dB -> 1. */
export function levelOf(rms: number): number {
  if (!(rms > 0.001)) return 0;
  const level = (20 * Math.log10(rms) + 60) / 60;
  return level > 1 ? 1 : level;
}

export function createVad(opts: Partial<VadOptions> = {}): Vad {
  const o: VadOptions = { ...VAD_DEFAULTS, ...opts };
  const F = o.frameSamples;
  const frames = (ms: number) => Math.max(1, Math.ceil((ms * o.sampleRate) / 1000 / F));
  const startFrames = frames(o.startMs);
  const strictStartFrames = frames(o.strictStartMs);
  const endFrames = frames(o.endMs);
  const minSpeechFrames = frames(o.minSpeechMs);
  const preRollFrames = Math.round((o.preRollMs * o.sampleRate) / 1000 / F);
  const trailSamples = Math.round((o.trailMs * o.sampleRate) / 1000);
  const calibrateFrames = Math.max(0, Math.round((o.calibrateMs * o.sampleRate) / 1000 / F));
  const limitSamples = Math.max(F, Math.round((o.limitMs * o.sampleRate) / 1000));

  // The frames before a start: the pre-roll plus the longest run of speech frames that starts.
  const ringFrames = preRollFrames + Math.max(startFrames, strictStartFrames);
  const ring = new Int16Array(ringFrames * F);
  // The utterance; whole frames, at least the limit (checked after each frame) or a start's frames.
  const utt = new Int16Array(Math.max(Math.ceil(limitSamples / F), ringFrames) * F);
  // The samples of an unfinished frame, carried to the next push.
  const rem = new Int16Array(F);

  let floor = o.initialFloor;
  let strict = false;
  let calibrated = 0; // frames of calibration heard (kept by reset)
  let calibrationSum = 0;
  let remLen = 0;
  let ringHead = 0; // the slot the next frame goes in
  let ringCount = 0; // frames held (up to ringFrames)
  let run = 0; // speech frames in a row while waiting for a start
  let inUtt = false;
  let uttLen = 0;
  let heard = 0; // speech frames in the utterance
  let quiet = 0; // non-speech frames in a row in the utterance
  let lastSpeechEnd = 0; // where the last speech frame ends in `utt`

  function forget() {
    ringHead = 0;
    ringCount = 0;
    run = 0;
    inUtt = false;
    uttLen = 0;
    heard = 0;
    quiet = 0;
    lastSpeechEnd = 0;
  }

  function utterance(): Int16Array {
    return utt.slice(0, Math.min(uttLen, lastSpeechEnd + trailSamples));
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
    if (calibrated < calibrateFrames) {
      // Calibrating (never in an utterance): the frame went into the ring for the pre-roll.
      ringHead = (ringHead + 1) % ringFrames;
      if (ringCount < ringFrames) ringCount++;
      calibrationSum += rms;
      if (++calibrated === calibrateFrames) floor = Math.min(calibrationSum / calibrateFrames, o.maxFloor);
      return;
    }
    const bar = strict
      ? Math.max(o.strictFloorMultiplier * floor, o.strictMinThreshold)
      : Math.max(o.floorMultiplier * floor, o.minThreshold);
    const speech = rms > bar;

    if (!inUtt) {
      ringHead = (ringHead + 1) % ringFrames;
      if (ringCount < ringFrames) ringCount++;
      if (!speech) {
        run = 0;
        if (!strict) {
          floor += (rms > floor ? o.floorRise : o.floorFall) * (rms - floor);
          if (floor > o.maxFloor) floor = o.maxFloor;
        }
        return;
      }
      run++;
      if (run < (strict ? strictStartFrames : startFrames)) return;
      // Speech: the utterance is the pre-roll and the run, oldest first.
      const n = Math.min(ringCount, run + preRollFrames);
      let slot = (ringHead - n + ringFrames) % ringFrames;
      for (let k = 0; k < n; k++) {
        utt.set(ring.subarray(slot * F, slot * F + F), k * F);
        slot = (slot + 1) % ringFrames;
      }
      inUtt = true;
      uttLen = n * F;
      heard = run;
      quiet = 0;
      lastSpeechEnd = uttLen;
      run = 0;
      out.push({ type: "start" });
    } else {
      uttLen += F;
      if (speech) {
        heard++;
        quiet = 0;
        lastSpeechEnd = uttLen;
      } else {
        quiet++;
      }
    }

    if (uttLen >= limitSamples) {
      out.push({ type: "limit", audio: utterance() });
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
