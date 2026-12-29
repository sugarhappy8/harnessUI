// Talk mode (0.4.1): voice-end detection on synthetic sound (nobody can speak into a microphone
// on the build machine). All sound here is 16 kHz mono Int16, as the 0.4.0 recorder hands it.
import { describe, expect, it } from "vitest";
import { createVad, levelOf, talkPauseVad, VAD_DEFAULTS, type Vad, type VadEvent } from "./vad";

const RATE = 16_000;
const FRAME = 320;
const ms = (n: number) => Math.round((n * RATE) / 1000);

/** A small seeded generator (mulberry32), so the noise is the same on every run. */
function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function silence(length: number): Int16Array {
  return new Int16Array(length);
}

/** White noise with the given RMS (in -1..1 units). */
function noise(length: number, rms: number, seed = 1): Int16Array {
  const rand = prng(seed);
  const peak = rms * Math.sqrt(3) * 32768;
  const out = new Int16Array(length);
  for (let i = 0; i < length; i++) out[i] = Math.round((rand() * 2 - 1) * peak);
  return out;
}

/** A 400 Hz tone (a whole number of periods per 20 ms frame) with the given RMS. */
function tone(length: number, rms: number, hz = 400): Int16Array {
  const peak = rms * Math.SQRT2 * 32768;
  const out = new Int16Array(length);
  for (let i = 0; i < length; i++) out[i] = Math.round(Math.sin((2 * Math.PI * hz * i) / RATE) * peak);
  return out;
}

/** Speech-like sound (the review's generator): syllables of 160 ms at `rms` with 60 ms dips
 *  between them at a tenth of that (or the room's `bg`, if louder). 3 syllables: 600 ms. */
function word(rms: number, syllables = 3, bg = 0.003, seed = 1): Int16Array {
  const parts: Int16Array[] = [];
  for (let i = 0; i < syllables; i++) {
    parts.push(noise(ms(160), rms, seed * 100 + i * 2));
    if (i < syllables - 1) parts.push(noise(ms(60), Math.max(bg, rms * 0.1), seed * 100 + i * 2 + 1));
  }
  return join(...parts);
}

/** Fluent speech (the re-review's): words of three 160 ms syllables with 60 ms dips at `dip` x
 *  `rms`, joined by 80 ms at `dip` x `rms` (words run together), for at least `length` ms. */
function fluent(length: number, rms: number, dip: number, seed = 1): Int16Array {
  const parts: Int16Array[] = [];
  let at = 0;
  for (let k = 0; at < length; k++) {
    for (let i = 0; i < 3; i++) {
      parts.push(noise(ms(160), rms, seed * 1000 + k * 10 + i));
      parts.push(noise(ms(i < 2 ? 60 : 80), rms * dip, seed * 1000 + k * 10 + i + 5));
    }
    at += 3 * 160 + 2 * 60 + 80;
  }
  return join(...parts);
}

/** A room whose level jumps every 20 ms, log-uniformly between `lo` and `hi` (typing, a TV). */
function flutter(length: number, lo: number, hi: number, seed = 1): Int16Array {
  const rand = prng(seed);
  const parts: Int16Array[] = [];
  for (let t = 0; t < length; t += 20) parts.push(noise(ms(20), lo * (hi / lo) ** rand(), seed * 100_000 + t));
  return join(...parts);
}

/** Words of 600 ms with `pause` ms of the room between them, at least `length` ms long. */
function sentence(length: number, rms: number, pause = 300, bg = 0.003, seed = 1): Int16Array {
  const parts: Int16Array[] = [];
  let at = 0;
  for (let i = 0; at < length; i++) {
    if (i > 0) {
      parts.push(noise(ms(pause), bg, seed * 1000 + i));
      at += pause;
    }
    parts.push(word(rms, 3, bg, seed * 1000 + i + 500));
    at += 600;
  }
  return join(...parts);
}

function join(...parts: Int16Array[]): Int16Array {
  const out = new Int16Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

function rmsOf(s: Int16Array): number {
  let sum = 0;
  for (const v of s) sum += (v / 32768) ** 2;
  return Math.sqrt(sum / s.length);
}

/** Pushes `sound` in chunks of the given sizes (cycled), or all at once. */
function feed(vad: Vad, sound: Int16Array, sizes?: number[]): VadEvent[] {
  if (!sizes) return vad.push(sound);
  const out: VadEvent[] = [];
  let at = 0;
  let k = 0;
  while (at < sound.length) {
    const n = Math.min(sizes[k++ % sizes.length]!, sound.length - at);
    out.push(...vad.push(sound.subarray(at, at + n)));
    at += n;
  }
  return out;
}

const notLevel = (events: VadEvent[]) => events.filter((e) => e.type !== "level");
const types = (events: VadEvent[]) => notLevel(events).map((e) => e.type);
const levels = (events: VadEvent[]) => events.filter((e) => e.type === "level");
function audioOf(e: VadEvent | undefined): Int16Array {
  if (!e || (e.type !== "end" && e.type !== "limit")) throw new Error(`no audio in ${e?.type}`);
  return e.audio;
}

describe("the defaults", () => {
  it("are the plan's values", () => {
    expect(VAD_DEFAULTS).toMatchObject({
      sampleRate: 16_000,
      frameSamples: 320,
      floorMultiplier: 3,
      minThreshold: 0.01,
      strictFloorMultiplier: 6,
      strictMinThreshold: 0.02,
      startMs: 150,
      strictStartMs: 300,
      endMs: 900,
      minSpeechMs: 160,
      endWindowMs: 1000,
      preRollMs: 300,
      trailMs: 200,
      limitMs: 60_000,
      initialFloor: 0.003,
      maxFloor: 0.05,
      calibrateMs: 400,
      calibrateQuantile: 0.2,
      calibrateMaxFloor: 0.01,
      continueFloorMultiplier: 2,
      continueMinThreshold: 0.006,
      minWindowMs: 1600,
      stuckMs: 3000,
      steadyRatio: 0.35,
      floorOverMin: 1.5,
      roomQuantile: 0.95,
      strictWindowMs: 400,
    });
  });
});

describe("the level", () => {
  it("maps -50 dB..-10 dB to 0..1", () => {
    expect(levelOf(0)).toBe(0);
    expect(levelOf(0.002)).toBe(0);
    expect(levelOf(10 ** (-50 / 20))).toBeCloseTo(0, 6);
    expect(levelOf(0.01)).toBeCloseTo(0.25, 6);
    expect(levelOf(0.1)).toBeCloseTo(0.75, 6);
    expect(levelOf(10 ** (-10 / 20))).toBeCloseTo(1, 6);
    expect(levelOf(1)).toBe(1);
    // A quiet room is near 0, speech near 0.7..0.9.
    expect(levelOf(0.003)).toBe(0);
    expect(levelOf(0.06)).toBeGreaterThan(0.6);
  });

  it("comes once per 20 ms frame, carried across chunks", () => {
    const vad = createVad();
    const events = feed(vad, noise(12_345, 0.004), [1, 7, 319, 321, 1000, 33]);
    expect(levels(events).length).toBe(Math.floor(12_345 / FRAME));
    // The 185 samples left over make a frame with 135 more.
    expect(levels(vad.push(noise(134, 0.004))).length).toBe(0);
    expect(levels(vad.push(noise(1, 0.004))).length).toBe(1);
  });

  it("follows the loudness of each frame", () => {
    const vad = createVad();
    const events = levels(vad.push(join(silence(FRAME), tone(FRAME, 0.1))));
    expect(events.map((e) => e.level)).toEqual([0, expect.closeTo(0.75, 2)]);
  });
});

describe("nothing is heard", () => {
  it("in silence", () => {
    const events = createVad().push(silence(ms(3000)));
    expect(types(events)).toEqual([]);
    expect(levels(events).length).toBe(150);
  });

  it("in steady low noise", () => {
    expect(types(createVad().push(noise(ms(5000), 0.005)))).toEqual([]);
  });

  it("from a 100 ms click", () => {
    const vad = createVad();
    expect(types(vad.push(join(noise(ms(1000), 0.002), tone(ms(100), 0.3), noise(ms(2000), 0.002, 2))))).toEqual([]);
  });
});

describe("a 1 s burst", () => {
  const quiet = 0.002;
  const sound = join(noise(ms(1010), quiet), tone(ms(1000), 0.1), noise(ms(1500), quiet, 2));

  it("starts and ends", () => {
    const events = createVad().push(sound);
    expect(types(events)).toEqual(["start", "end"]);
    // Start after 150 ms of speech (8 frames), end after 900 ms quiet.
    const startAt = events.findIndex((e) => e.type === "start");
    const endAt = events.findIndex((e) => e.type === "end");
    const framesBefore = (i: number) => levels(events.slice(0, i)).length;
    expect(framesBefore(startAt) * 20).toBeGreaterThanOrEqual(1010 + 150);
    expect(framesBefore(startAt) * 20).toBeLessThanOrEqual(1010 + 150 + 40);
    expect(framesBefore(endAt) * 20).toBeGreaterThanOrEqual(2010 + 900);
    expect(framesBefore(endAt) * 20).toBeLessThanOrEqual(2010 + 900 + 40);
  });

  it("hands over pre-roll + speech + at most 200 ms after it", () => {
    const audio = audioOf(notLevel(createVad().push(sound))[1]);
    expect(audio.length).toBeGreaterThanOrEqual(ms(300 + 1000 + 200) - FRAME);
    expect(audio.length).toBeLessThanOrEqual(ms(300 + 1000 + 200) + FRAME);
  });

  it("keeps the 300 ms before the speech", () => {
    const audio = audioOf(notLevel(createVad().push(sound))[1]);
    // The burst begins 10 ms into a frame; the pre-roll is the 15 frames before that frame.
    const burstAt = ms(300) + ms(10);
    expect(rmsOf(audio.subarray(0, ms(300)))).toBeLessThan(quiet * 1.5);
    expect(rmsOf(audio.subarray(burstAt, burstAt + ms(1000)))).toBeGreaterThan(0.09);
    expect(rmsOf(audio.subarray(burstAt + ms(1000)))).toBeLessThan(quiet * 1.5);
  });

  it("is the same in odd-sized chunks", () => {
    const whole = createVad().push(sound);
    const chunked = feed(createVad(), sound, [1, 7, 319, 321, 1000, 33, 4097]);
    expect(chunked).toEqual(whole);
  });
});

describe("a start without enough speech", () => {
  it("is cancelled, not ended", () => {
    // With the defaults every start has the 160 ms it needs; asked for 300 ms, 170 ms is short.
    const vad = createVad({ minSpeechMs: 300 });
    const events = vad.push(join(silence(ms(500)), tone(ms(170), 0.1), silence(ms(1500))));
    expect(types(events)).toEqual(["start", "cancel"]);
  });
});

describe("strict mode", () => {
  // The floor learns 0.005 from 5 s of noise; a burst at 3.5x that is over 3x (normal) but under
  // 6x (strict).
  const sound = join(noise(ms(5000), 0.005), tone(ms(1000), 0.0175), noise(ms(1500), 0.005, 2));

  it("normal mode takes a burst at 3.5x the floor", () => {
    expect(types(createVad().push(sound))).toEqual(["start", "end"]);
  });

  it("ignores the same burst while the reply plays", () => {
    const vad = createVad();
    vad.setStrict(true);
    expect(types(vad.push(sound))).toEqual([]);
  });

  it("still hears a loud voice, after 300 ms rather than 150 ms", () => {
    const vad = createVad();
    vad.setStrict(true);
    const events = vad.push(join(noise(ms(2000), 0.002), tone(ms(1000), 0.2), noise(ms(1500), 0.002, 2)));
    expect(types(events)).toEqual(["start", "end"]);
    const startAt = events.findIndex((e) => e.type === "start");
    expect(levels(events.slice(0, startAt)).length * 20).toBeGreaterThanOrEqual(2000 + 300);
  });

  it("ignores a 200 ms burst that normal mode would start on", () => {
    const sound2 = join(silence(ms(500)), tone(ms(200), 0.2), silence(ms(1500)));
    expect(types(createVad().push(sound2))).toEqual(["start", "end"]);
    const vad = createVad();
    vad.setStrict(true);
    expect(types(vad.push(sound2))).toEqual([]);
  });
});

describe("the 60 s limit", () => {
  it("hands over 60 s and keeps working", () => {
    const vad = createVad();
    // 400 ms of quiet to calibrate on, then 62 s of talk: the first utterance is 0.1 s..60.1 s.
    const talk = sentence(62_000, 0.1);
    const events = vad.push(join(silence(ms(400)), talk, silence(ms(1500))));
    expect(types(events)).toEqual(["start", "limit", "start", "end"]);
    const [, limit, , end] = notLevel(events);
    expect(audioOf(limit).length).toBe(ms(60_000));
    // Nothing handed over twice: the next utterance is at most what is left after 60.1 s.
    const left = ms(400) + talk.length - ms(60_100);
    expect(audioOf(end).length).toBeGreaterThan(left - ms(1000));
    expect(audioOf(end).length).toBeLessThanOrEqual(left + ms(200));
  });
});

describe("the noise floor", () => {
  it("does not climb while speech goes on", () => {
    const vad = createVad();
    // 10 s of talk at 0.02; were it learned, the bar would still be over 0.011 after the 600 ms
    // of quiet left once it ends.
    const first = vad.push(join(silence(ms(500)), sentence(10_000, 0.02, 300, 0), silence(ms(1500))));
    expect(types(first)).toEqual(["start", "end"]);
    const second = vad.push(join(tone(ms(1000), 0.011), silence(ms(1500))));
    expect(types(second)).toEqual(["start", "end"]);
  });

  it("follows a room that gets louder, but no higher than 0.05", () => {
    const vad = createVad();
    // 30 s of noise rising from 0.003 to 0.08, then 2 s at 0.08: no speech heard in it. (A room
    // over 0.1, twice the highest floor, would stay over the continue bar: very loud, not handled.)
    const parts: Int16Array[] = [];
    for (let i = 0; i < 300; i++) parts.push(noise(ms(100), 0.003 * (0.08 / 0.003) ** (i / 299), i + 10));
    parts.push(noise(ms(2000), 0.08, 999));
    expect(types(vad.push(join(...parts)))).toEqual([]);
    // With the floor held at 0.05, the bar is 0.15: a voice at 0.2 is heard (at 0.08 x 3 it would not be).
    expect(types(vad.push(join(tone(ms(1000), 0.2), noise(ms(1500), 0.08, 1000))))).toEqual(["start", "end"]);
  });

  it("does not learn the reply's sound while it plays", () => {
    const vad = createVad();
    vad.push(silence(ms(400)));
    vad.setStrict(true);
    // The reply coming back at 0.015: under the strict bar, so not speech, and not learned.
    expect(types(vad.push(tone(ms(5000), 0.015, 600)))).toEqual([]);
    vad.setStrict(false);
    // Learned, the bar would be near 0.045 and this voice unheard.
    expect(types(vad.push(join(tone(ms(1000), 0.025), silence(ms(1500)))))).toEqual(["start", "end"]);
  });

  it("settles back down when the room goes quiet", () => {
    const vad = createVad();
    vad.push(noise(ms(10_000), 0.008));
    // The floor near 0.008 puts the bar near 0.024; 2 s of near silence brings it back to 0.01.
    vad.push(noise(ms(2000), 0.0005, 3));
    expect(types(vad.push(join(tone(ms(1000), 0.015), silence(ms(1500)))))).toEqual(["start", "end"]);
  });
});

describe("reset", () => {
  it("drops a pending utterance and the carried samples", () => {
    const vad = createVad();
    expect(types(vad.push(join(silence(ms(500)), tone(ms(500), 0.1))))).toEqual(["start"]);
    vad.reset();
    expect(types(vad.push(silence(ms(2000))))).toEqual([]);
    vad.push(silence(100));
    vad.reset();
    expect(levels(vad.push(silence(FRAME - 100))).length).toBe(0);
  });

  it("keeps the learned floor and the strict setting", () => {
    // 0.012 is over the first bar (0.01) but under the one learned from noise at 0.005 (~0.0145).
    const soft = join(tone(ms(1000), 0.012), noise(ms(1500), 0.005, 2));
    const calibrated = createVad();
    calibrated.push(silence(ms(400)));
    expect(types(calibrated.push(soft))).toEqual(["start", "end"]);
    const vad = createVad();
    vad.push(noise(ms(5000), 0.005));
    vad.reset();
    expect(types(vad.push(soft))).toEqual([]);
    // 0.0175 is heard in normal mode, not in strict.
    const firm = join(tone(ms(1000), 0.0175), noise(ms(1500), 0.005, 3));
    vad.setStrict(true);
    vad.reset();
    expect(types(vad.push(firm))).toEqual([]);
    vad.setStrict(false);
    expect(types(vad.push(firm))).toEqual(["start", "end"]);
  });
});

describe("calibration", () => {
  it("learns a steady noise from the first 400 ms, so it never starts", () => {
    // 0.012 is over the first bar (0.01): without calibration it would read as speech.
    expect(types(createVad().push(noise(ms(20_000), 0.012)))).toEqual([]);
    expect(types(createVad({ calibrateMs: 0 }).push(noise(ms(20_000), 0.012)))).toContain("start");
  });

  it("then hears a voice at 4x that noise", () => {
    const vad = createVad();
    const sound = join(noise(ms(2000), 0.012), tone(ms(1000), 0.048), noise(ms(1500), 0.012, 2));
    expect(types(vad.push(sound))).toEqual(["start", "end"]);
  });

  it("does not start inside the first 400 ms, though levels flow", () => {
    const vad = createVad();
    const events = vad.push(join(tone(ms(300), 0.1), silence(ms(3000))));
    expect(types(events)).toEqual([]);
    expect(levels(events.slice(0, 15)).every((e) => e.level > 0.6)).toBe(true);
    expect(levels(events).length).toBe(165);
  });

  it("does not start until calibration is over, in chunks too", () => {
    // Speech from 200 ms on: the run counts only from 400 ms, so the start comes 150 ms after that.
    const sound = join(silence(ms(200)), tone(ms(1000), 0.2), silence(ms(1500)));
    const events = feed(createVad(), sound, [97, 641]);
    expect(types(events)).toEqual(["start", "end"]);
    const startAt = events.findIndex((e) => e.type === "start");
    expect(levels(events.slice(0, startAt)).length * 20).toBe(400 + 160);
  });

  it("is not repeated on reset", () => {
    const vad = createVad();
    vad.push(silence(ms(400)));
    vad.reset();
    expect(types(vad.push(join(tone(ms(1000), 0.1), silence(ms(1500)))))).toEqual(["start", "end"]);
  });
});

describe("speech-like sound", () => {
  const bg = 0.003;
  const room = (length: number, seed = 7) => noise(ms(length), bg, seed);

  it.each([200, 600, 850])("keeps a %i ms pause inside one utterance", (pause) => {
    const vad = createVad();
    vad.push(room(1000));
    const events = vad.push(join(word(0.05), room(pause, 8), word(0.05, 3, bg, 2), room(2000, 9)));
    expect(types(events)).toEqual(["start", "end"]);
    expect(audioOf(notLevel(events)[1]).length).toBeGreaterThanOrEqual(ms(300 + 600 + pause + 600));
  });

  it.each([900, 1000])("splits at a %i ms pause", (pause) => {
    const vad = createVad();
    vad.push(room(1000));
    const events = vad.push(join(word(0.05), room(pause, 8), word(0.05, 3, bg, 2), room(2000, 9)));
    expect(types(events)).toEqual(["start", "end", "start", "end"]);
  });

  it("keeps quiet words trailing off at the end", () => {
    const vad = createVad();
    vad.push(room(1000));
    // Words at 0.05 from 1.0 s, 200 ms of room, then quiet words at 0.008 and 0.009 (under the
    // start bar, 0.01) to 3.6 s.
    const quietWords = join(word(0.008, 3, bg, 3), word(0.009, 3, bg, 4));
    const events = vad.push(join(word(0.05), word(0.05, 3, bg, 2), room(200, 8), quietWords, room(3000, 9)));
    expect(types(events)).toEqual(["start", "end"]);
    // From 300 ms before the speech (0.7 s) to 200 ms after the last quiet word (3.8 s).
    const audio = audioOf(notLevel(events)[1]);
    expect(audio.length).toBeGreaterThanOrEqual(ms(3600 - 700));
    expect(audio.length).toBeLessThanOrEqual(ms(3800 - 700) + FRAME);
  });

  it("hears a one-word answer of 160 ms or 220 ms, not a 100 ms click", () => {
    const vad = createVad();
    vad.push(room(1000));
    expect(types(vad.push(join(noise(ms(160), 0.06, 1), room(2000, 7))))).toEqual(["start", "end"]);
    expect(types(vad.push(join(noise(ms(220), 0.06, 2), room(2000, 8))))).toEqual(["start", "end"]);
    expect(types(vad.push(join(noise(ms(100), 0.06, 3), room(2000, 9))))).toEqual([]);
  });

  it("goes on while the reply starts playing mid-utterance (strict gates only the start)", () => {
    const vad = createVad();
    vad.push(noise(ms(2000), 0.005));
    const before = vad.push(join(word(0.02, 3, 0.005, 1), word(0.02, 3, 0.005, 2)));
    expect(types(before)).toEqual(["start"]);
    vad.setStrict(true);
    const after = vad.push(join(...[3, 4, 5].map((k) => word(0.02, 3, 0.005, k)), noise(ms(2000), 0.005, 9)));
    expect(types(after)).toEqual(["end"]);
    expect(audioOf(notLevel(after)[0]).length).toBeGreaterThanOrEqual(ms(3000));
  });

  it("keeps a soft voice going after a strict start, as one utterance", () => {
    const vad = createVad();
    vad.push(room(1000));
    vad.setStrict(true);
    // A sustained loud call (300 ms unbroken starts in strict mode), then softer words.
    const soft = [2, 3, 4].map((k) => word(0.02, 3, bg, k));
    const events = vad.push(join(noise(ms(400), 0.1, 5), ...soft, room(2000, 9)));
    expect(types(events)).toEqual(["start", "end"]);
    expect(audioOf(notLevel(events)[1]).length).toBeGreaterThanOrEqual(ms(400 + 1800));
  });
});

describe("barge-in while the reply plays", () => {
  const bg = 0.003;
  const room = (length: number, seed = 7) => noise(ms(length), bg, seed);
  function strictVad() {
    const vad = createVad();
    vad.push(room(1000));
    vad.setStrict(true);
    return vad;
  }

  it("hears words over the strict bar (0.02), dips and all", () => {
    const vad = strictVad();
    const events = vad.push(join(word(0.03, 3, bg, 1), room(300, 8), word(0.03, 3, bg, 2), room(2000, 9)));
    expect(types(events)).toEqual(["start", "end"]);
    // 15 speech frames within 20: the first word's two syllables and a dip, 400 ms in.
    const startFrames = levels(events.slice(0, events.findIndex((e) => e.type === "start"))).length;
    expect(startFrames * 20).toBeLessThanOrEqual(400);
    // The audio holds the whole first word (no pre-roll before 1.0 s: the room before it).
    expect(audioOf(notLevel(events)[1]).length).toBeGreaterThanOrEqual(ms(600 + 300 + 600));
  });

  it("does not take a 250 ms echo burst at 0.02", () => {
    const vad = strictVad();
    vad.push(noise(ms(3000), 0.015, 3));
    expect(types(vad.push(join(noise(ms(250), 0.02, 4), room(2000, 9))))).toEqual([]);
  });

  it("does not take speech-like sound under the strict bar", () => {
    const vad = strictVad();
    expect(types(vad.push(join(sentence(5000, 0.015, 300, bg, 3), room(2000, 9))))).toEqual([]);
  });

  it("still starts on 8 frames in a row in normal mode, not on a broken 8", () => {
    const vad = createVad();
    vad.push(room(1000));
    // 140 ms, a 40 ms dip, 140 ms: never 150 ms in a row.
    const broken = join(noise(ms(140), 0.06, 1), room(40, 2), noise(ms(140), 0.06, 3), room(2000, 4));
    expect(types(vad.push(broken))).toEqual([]);
  });
});

describe("fluent, loud speech (dips that stay over the continue bar)", () => {
  it.each([
    [0.15, 0.1],
    [0.06, 0.3],
    [0.15, 0.25],
    [0.06, 0.1],
  ])("at %f with dips at %fx is one utterance", (rms, dip) => {
    const vad = createVad();
    vad.push(noise(ms(1000), 0.003));
    // 8 s: well past the 3 s (plus the running window) after which a steady noise is cancelled.
    const talk = fluent(8000, rms, dip, 2);
    const events = vad.push(join(talk, noise(ms(2500), 0.003, 3)));
    expect(types(events)).toEqual(["start", "end"]);
    expect(audioOf(notLevel(events)[1]).length).toBeGreaterThanOrEqual(talk.length);
  });

  it("a loud fan (0.12) is still cancelled, once, and learned", () => {
    const vad = createVad();
    vad.push(noise(ms(1000), 0.003));
    expect(types(vad.push(noise(ms(20_000), 0.12, 2)))).toEqual(["start", "cancel"]);
  });
});

describe("a room whose level jumps about", () => {
  it.each([0.008, 0.012])("(0.002..%f) does not keep an utterance from ending", (hi) => {
    const vad = createVad();
    expect(types(vad.push(flutter(5000, 0.002, hi, 1)))).toEqual([]);
    const talk = join(word(0.05, 3, 0.002, 1), word(0.05, 3, 0.002, 2));
    const events = vad.push(join(talk, flutter(6000, 0.002, hi, 2)));
    expect(types(events)).toEqual(["start", "end"]);
    // Ended within 1.2 s of the speech stopping, with at most ~200 ms of the room after it.
    const endFrames = levels(events.slice(0, events.findIndex((e) => e.type === "end"))).length;
    expect(endFrames * 20).toBeLessThanOrEqual(1200 + 1200);
    const audio = audioOf(notLevel(events)[1]);
    expect(audio.length).toBeLessThanOrEqual(ms(300 + 1200 + 200) + 3 * FRAME);
  });
});

describe("a ticking clock (one 20 ms tick at 0.03 every 500 ms)", () => {
  function ticking(length: number, seed: number): Int16Array {
    const parts: Int16Array[] = [];
    for (let t = 0; t < length; t += 500) parts.push(noise(ms(20), 0.03, seed + t), noise(ms(480), 0.003, seed + t + 1));
    return join(...parts);
  }

  it("does not keep an utterance from ending, nor get into its audio", () => {
    const vad = createVad();
    expect(types(vad.push(ticking(5000, 1)))).toEqual([]);
    const talk = join(word(0.05, 3, 0.003, 1), word(0.05, 3, 0.003, 2));
    const events = vad.push(join(talk, ticking(4000, 2)));
    expect(types(events)).toEqual(["start", "end"]);
    const endFrames = levels(events.slice(0, events.findIndex((e) => e.type === "end"))).length;
    expect(endFrames * 20).toBeLessThanOrEqual(1200 + 1000);
    expect(audioOf(notLevel(events)[1]).length).toBeLessThanOrEqual(ms(300 + 1200 + 200) + FRAME);
  });
});

describe("a sustained sound while calibrating", () => {
  it("('heyyy' at 0.05) leaves no high floor once the room is quiet again", () => {
    const vad = createVad();
    const words = join(word(0.02, 3, 0.003, 1), word(0.02, 3, 0.003, 2));
    const events = vad.push(join(noise(ms(500), 0.05, 1), noise(ms(150), 0.003, 2), words, noise(ms(2000), 0.003, 3)));
    expect(types(events)).toEqual(["start", "end"]);
    // Heard on the first syllable (650 ms + 160 ms), not once the floor has crept down.
    const startFrames = levels(events.slice(0, events.findIndex((e) => e.type === "start"))).length;
    expect(startFrames * 20).toBeLessThanOrEqual(650 + 160 + 40);
  });

  it("('heyyy' at 0.05 through the first 500 ms) does not hide the words after it", () => {
    const vad = createVad();
    const words = join(word(0.035, 3, 0.003, 1), word(0.035, 3, 0.003, 2));
    const events = vad.push(join(noise(ms(500), 0.05, 1), noise(ms(150), 0.003, 2), words, noise(ms(2000), 0.003, 3)));
    expect(types(events)).toEqual(["start", "end"]);
    expect(audioOf(notLevel(events)[1]).length).toBeGreaterThanOrEqual(words.length);
  });
});

describe("a noise that starts after calibration", () => {
  it("is cancelled once, learned, and a voice over it is still heard", () => {
    const vad = createVad();
    vad.push(noise(ms(2000), 0.003));
    // A fan at 0.015 comes on for 70 s: over the first bar, never under the continue bar.
    const fan = types(vad.push(noise(ms(70_000), 0.015, 2)));
    expect(fan).not.toContain("limit");
    expect(fan.length === 0 || fan.join() === "start,cancel").toBe(true);
    // Speech at 4x the fan.
    const talk = join(word(0.06, 3, 0.015, 3), noise(ms(300), 0.015, 4), word(0.06, 3, 0.015, 5));
    expect(types(vad.push(join(talk, noise(ms(2000), 0.015, 6))))).toEqual(["start", "end"]);
  });
});

describe("calibration while someone is already talking", () => {
  const bg = 0.003;
  function check(lead: number, rms: number) {
    const talk = sentence(5000, rms, 300, bg, 2);
    const events = createVad().push(join(noise(ms(lead), bg, 1), talk, noise(ms(3000), bg, 3)));
    expect(types(events)).toEqual(["start", "end"]);
    const startFrames = levels(events.slice(0, events.findIndex((e) => e.type === "start"))).length;
    // Heard no later than 200 ms after calibration ends.
    expect(startFrames * 20).toBeLessThanOrEqual(400 + 200);
    // The audio reaches back 300 ms before the run that started it (8 frames), and no further.
    const begin = (startFrames - 8) * 20 - 300;
    const audio = audioOf(notLevel(events)[1]);
    expect(audio.length).toBeGreaterThanOrEqual(ms(lead + 5000 - begin) - FRAME);
    expect(audio.length).toBeLessThanOrEqual(ms(lead + talk.length / 16 + 200 - begin) + FRAME);
    // The pre-roll holds speech said during calibration.
    expect(rmsOf(audio.subarray(0, ms(300)))).toBeGreaterThan(rms / 4);
  }

  it("from the first sample at 0.06", () => check(0, 0.06));
  it("from 200 ms at 0.04", () => check(200, 0.04));
});

// [0.5.0 A8.2] *How long a pause ends my turn* (Settings → Voice): Short, Normal and Long are three
// end timings. Everything else about the detector is the same in each.
describe("the pause that ends a turn", () => {
  it("maps each pause choice to its end timings", () => {
    expect(talkPauseVad("short")).toEqual({ endMs: 600, endWindowMs: 700 });
    expect(talkPauseVad("normal")).toEqual({});
    expect(talkPauseVad("long")).toEqual({ endMs: 1400, endWindowMs: 1500 });
  });

  it("gives a new object each time, so nothing a caller does to it reaches the next", () => {
    const first = talkPauseVad("long");
    first.endMs = 1;
    expect(talkPauseVad("long")).toEqual({ endMs: 1400, endWindowMs: 1500 });
    expect(talkPauseVad("normal")).not.toBe(talkPauseVad("normal"));
  });

  it("keeps the normal pause the detector's own: 900 ms of 1000 ms", () => {
    expect({ ...VAD_DEFAULTS, ...talkPauseVad("normal") }).toEqual(VAD_DEFAULTS);
    expect(VAD_DEFAULTS).toMatchObject({ endMs: 900, endWindowMs: 1000 });
  });

  it("reads a word it does not know as the normal pause", () => {
    expect(talkPauseVad("sometimes" as never)).toEqual({});
  });

  // Words with a pause of the room between them, as the speech-like tests above: a pause under
  // the choice's own is one utterance, and a pause at it splits the turn in two.
  const bg = 0.003;
  const room = (length: number, seed = 7) => noise(ms(length), bg, seed);
  const CHOICES = [
    { pause: "short", kept: [200, 500, 550], split: [600, 700] },
    { pause: "normal", kept: [200, 600, 850], split: [900, 1000] },
    { pause: "long", kept: [900, 1000, 1350], split: [1400, 1500] },
  ] as const;

  describe.each(CHOICES)("$pause", ({ pause, kept, split }) => {
    it.each(kept)("keeps a %i ms pause inside one utterance", (gap) => {
      const vad = createVad(talkPauseVad(pause));
      vad.push(room(1000));
      const events = vad.push(join(word(0.05), room(gap, 8), word(0.05, 3, bg, 2), room(2000, 9)));
      expect(types(events)).toEqual(["start", "end"]);
    });

    it.each(split)("splits at a %i ms pause", (gap) => {
      const vad = createVad(talkPauseVad(pause));
      vad.push(room(1000));
      const events = vad.push(join(word(0.05), room(gap, 8), word(0.05, 3, bg, 2), room(2000, 9)));
      expect(types(events)).toEqual(["start", "end", "start", "end"]);
    });
  });

  it("starts the turn and keeps its sound the same in each choice, only ending it sooner or later", () => {
    // A 1 s burst: the 300 ms before it, the burst and 200 ms after it, whatever the pause.
    const quiet = 0.002;
    const burst = join(noise(ms(1010), quiet), tone(ms(1000), 0.1), noise(ms(2000), quiet, 2));
    for (const pause of ["short", "normal", "long"] as const) {
      const events = createVad(talkPauseVad(pause)).push(burst);
      expect(types(events), pause).toEqual(["start", "end"]);
      const audio = audioOf(notLevel(events)[1]);
      expect(audio.length, pause).toBeGreaterThanOrEqual(ms(300 + 1000 + 200) - FRAME);
      expect(audio.length, pause).toBeLessThanOrEqual(ms(300 + 1000 + 200) + FRAME);
    }
  });

  it("ends a turn sooner with Short and later with Long than with Normal", () => {
    const quiet = 0.002;
    const burst = join(noise(ms(1010), quiet), tone(ms(1000), 0.1), noise(ms(2000), quiet, 2));
    const endsAt = (pause: "short" | "normal" | "long") => {
      const events = createVad(talkPauseVad(pause)).push(burst);
      return levels(events.slice(0, events.findIndex((e) => e.type === "end"))).length * 20;
    };
    // The frames before the end event: 2010 ms of sound, then the pause (to a frame).
    expect(endsAt("short")).toBeGreaterThanOrEqual(2010 + 600);
    expect(endsAt("short")).toBeLessThanOrEqual(2010 + 600 + 40);
    expect(endsAt("normal")).toBeGreaterThanOrEqual(2010 + 900);
    expect(endsAt("normal")).toBeLessThanOrEqual(2010 + 900 + 40);
    expect(endsAt("long")).toBeGreaterThanOrEqual(2010 + 1400);
    expect(endsAt("long")).toBeLessThanOrEqual(2010 + 1400 + 40);
  });
});

describe("the utterance so far", () => {
  it("is all of what `end` gives, from the pre-roll on, and nothing between utterances", () => {
    const vad = createVad();
    const sound = join(noise(ms(500), 0.002), tone(ms(1000), 0.1), silence(ms(1200)));
    expect(vad.pending()).toHaveLength(0);
    let so = new Int16Array(0);
    let at = 0;
    // Pieces that are no whole frame: the samples carried are part of it.
    while (so.length === 0) {
      vad.push(sound.subarray(at, at + 43));
      at += 43;
      so = vad.pending() as typeof so;
    }
    const end = audioOf(vad.push(sound.subarray(at)).find((e) => e.type === "end"));
    expect(so.length).toBeGreaterThan(ms(300 + 150) - 1);
    expect(Array.from(so)).toEqual(Array.from(end.subarray(0, so.length)));
    expect(vad.pending()).toHaveLength(0);
  });
});

describe("options", () => {
  it("can be changed one at a time", () => {
    const vad = createVad({ limitMs: 2000 });
    expect(types(vad.push(join(silence(ms(400)), tone(ms(2500), 0.1), silence(ms(1500)))))).toEqual(["start", "limit", "start", "end"]);
  });
});
