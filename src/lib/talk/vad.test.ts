// Talk mode (0.4.1): voice-end detection on synthetic sound (nobody can speak into a microphone
// on the build machine). All sound here is 16 kHz mono Int16, as the 0.4.0 recorder hands it.
import { describe, expect, it } from "vitest";
import { createVad, levelOf, VAD_DEFAULTS, type Vad, type VadEvent } from "./vad";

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
      minSpeechMs: 300,
      preRollMs: 300,
      trailMs: 200,
      limitMs: 60_000,
      initialFloor: 0.003,
      maxFloor: 0.05,
      calibrateMs: 400,
    });
  });
});

describe("the level", () => {
  it("maps -60 dB..0 dB to 0..1", () => {
    expect(levelOf(0)).toBe(0);
    expect(levelOf(0.0005)).toBe(0);
    expect(levelOf(0.001)).toBeCloseTo(0, 6);
    expect(levelOf(0.01)).toBeCloseTo(1 / 3, 6);
    expect(levelOf(0.1)).toBeCloseTo(2 / 3, 6);
    expect(levelOf(1)).toBeCloseTo(1, 6);
    expect(levelOf(2)).toBe(1);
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
    expect(events.map((e) => e.level)).toEqual([0, expect.closeTo(2 / 3, 2)]);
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

describe("a start without 300 ms of speech", () => {
  it("is cancelled, not ended", () => {
    const vad = createVad();
    const events = vad.push(join(silence(ms(500)), tone(ms(200), 0.1), silence(ms(1500))));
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
    expect(types(createVad().push(sound2))).toEqual(["start", "cancel"]);
    const vad = createVad();
    vad.setStrict(true);
    expect(types(vad.push(sound2))).toEqual([]);
  });
});

describe("the 60 s limit", () => {
  it("hands over 60 s and keeps working", () => {
    const vad = createVad();
    // 400 ms of quiet to calibrate on, then 62 s of speech: the first utterance is 0.1 s..60.1 s.
    const events = vad.push(join(silence(ms(400)), tone(ms(62_000), 0.1), silence(ms(1500))));
    expect(types(events)).toEqual(["start", "limit", "start", "end"]);
    const [, limit, , end] = notLevel(events);
    expect(audioOf(limit).length).toBe(ms(60_000));
    // Nothing handed over twice: the next utterance begins where the limit cut, with 200 ms after.
    expect(audioOf(end).length).toBe(ms(2300) + ms(200));
  });
});

describe("the noise floor", () => {
  it("does not climb while speech goes on", () => {
    const vad = createVad();
    // 10 s of speech at 0.02; were it learned, the bar would still be over 0.011 after the 600 ms
    // of quiet left once it ends.
    const first = vad.push(join(silence(ms(500)), tone(ms(10_000), 0.02), silence(ms(1500))));
    expect(types(first)).toEqual(["start", "end"]);
    const second = vad.push(join(tone(ms(1000), 0.011), silence(ms(1500))));
    expect(types(second)).toEqual(["start", "end"]);
  });

  it("follows a room that gets louder, but no higher than 0.05", () => {
    const vad = createVad();
    // 30 s of noise rising from 0.003 to 0.1, then 2 s at 0.1: no speech heard in it.
    const parts: Int16Array[] = [];
    for (let i = 0; i < 300; i++) parts.push(noise(ms(100), 0.003 * (0.1 / 0.003) ** (i / 299), i + 10));
    parts.push(noise(ms(2000), 0.1, 999));
    expect(types(vad.push(join(...parts)))).toEqual([]);
    // With the floor held at 0.05, the bar is 0.15: a voice at 0.2 is heard (at 0.1 x 3 it would not be).
    expect(types(vad.push(join(tone(ms(1000), 0.2), noise(ms(1500), 0.1, 1000))))).toEqual(["start", "end"]);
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

describe("options", () => {
  it("can be changed one at a time", () => {
    const vad = createVad({ limitMs: 2000 });
    expect(types(vad.push(join(silence(ms(400)), tone(ms(2500), 0.1), silence(ms(1500)))))).toEqual(["start", "limit", "start", "end"]);
  });
});
