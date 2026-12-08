// How loud a reply's sound is over time, read from its WAV bytes (0.4.1 T5 fix I1): the talk
// circle follows it while the reply speaks, without touching how the sound is played.
import { describe, expect, it } from "vitest";
import { wav } from "../testing/wav";
import { ENVELOPE_FRAME_S, envelopeAt, wavEnvelope } from "./envelope";

/** `seconds` of a square wave at amplitude `amp` (its RMS is `amp`), at 24 kHz. */
const tone = (seconds: number, amp: number) => Array.from({ length: Math.round(seconds * 24_000) }, (_, i) => (i % 2 ? amp : -amp));

describe("wavEnvelope", () => {
  it("gives the RMS of each 20 ms of a PCM16 WAV", () => {
    const env = wavEnvelope(wav([...tone(0.1, 0.5), ...tone(0.1, 0)]))!;
    expect(env).not.toBeNull();
    expect(ENVELOPE_FRAME_S).toBeCloseTo(0.02, 6);
    expect(env.frameSeconds).toBeCloseTo(0.02, 6);
    expect(env.rms).toHaveLength(10);
    expect(env.rms[0]).toBeCloseTo(0.5, 2);
    expect(env.rms[4]).toBeCloseTo(0.5, 2);
    expect(env.rms[5]).toBeCloseTo(0, 3);
    expect(env.rms[9]).toBeCloseTo(0, 3);
  });

  it("mixes the channels of a stereo file, and steps over other chunks", () => {
    const left = tone(0.04, 0.4);
    const both = left.flatMap((x) => [x, x]);
    const env = wavEnvelope(wav(both, { channels: 2, extra: true }))!;
    expect(env.rms).toHaveLength(2);
    expect(env.rms[0]).toBeCloseTo(0.4, 2);
  });

  it("knows no other kind of sound: not a WAV, 8-bit, or float", () => {
    expect(wavEnvelope(new ArrayBuffer(8))).toBeNull();
    expect(wavEnvelope(new TextEncoder().encode("RIFF....WAVEjunk").buffer)).toBeNull();
    expect(wavEnvelope(wav([0, 0, 0], { bits: 8 }))).toBeNull();
    expect(wavEnvelope(wav([0, 0, 0], { format: 3 }))).toBeNull();
  });
});

describe("envelopeAt", () => {
  it("reads the frame at a time, and nothing past the end", () => {
    const env = wavEnvelope(wav([...tone(0.02, 0.3), ...tone(0.02, 0.6)]))!;
    expect(envelopeAt(env, 0)).toBeCloseTo(0.3, 2);
    expect(envelopeAt(env, 0.025)).toBeCloseTo(0.6, 2);
    expect(envelopeAt(env, 1)).toBe(0);
    expect(envelopeAt(env, -1)).toBe(0);
    expect(envelopeAt(env, Number.NaN)).toBe(0);
  });
});
