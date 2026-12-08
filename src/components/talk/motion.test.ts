// The talk circle's movement (0.4.1 T5): how loud a level looks, how it is smoothed, and what it
// follows while the reply speaks (read aloud's own loudness, or a pulse).
import { describe, expect, it } from "vitest";
import { levelOf } from "../../lib/talk/vad";
import { ATTACK_MS, MAX_SCALE, RELEASE_MS, pulse, scaleOf, smooth, speakingLevel, visualLevel } from "./motion";

describe("visualLevel", () => {
  it("is nothing for a quiet room and full for loud speech", () => {
    expect(visualLevel(0)).toBe(0);
    expect(visualLevel(0.2)).toBe(0);
    expect(visualLevel(0.95)).toBe(1);
    expect(visualLevel(1.4)).toBe(1);
    expect(visualLevel(Number.NaN)).toBe(0);
  });

  it("grows with the level in between", () => {
    const a = visualLevel(0.5);
    const b = visualLevel(0.7);
    const c = visualLevel(0.85);
    expect(a).toBeGreaterThan(0);
    expect(b).toBeGreaterThan(a);
    expect(c).toBeGreaterThan(b);
    expect(c).toBeLessThan(1);
  });
});

describe("smooth", () => {
  it("rises quickly (attack) and falls slowly (release)", () => {
    expect(smooth(0, 1, ATTACK_MS)).toBeCloseTo(1 - Math.exp(-1), 5);
    expect(smooth(1, 0, RELEASE_MS)).toBeCloseTo(Math.exp(-1), 5);
    expect(ATTACK_MS).toBe(60);
    expect(RELEASE_MS).toBe(250);
  });

  it("stays put with no time, and never passes its target", () => {
    expect(smooth(0.3, 0.9, 0)).toBe(0.3);
    expect(smooth(0.3, 0.9, 10_000)).toBeCloseTo(0.9, 5);
    expect(smooth(0.3, 0.9, -5)).toBe(0.3);
  });
});

describe("scaleOf", () => {
  it("goes from 1 to 1.35", () => {
    expect(scaleOf(0)).toBe(1);
    expect(scaleOf(1)).toBeCloseTo(MAX_SCALE, 5);
    expect(MAX_SCALE).toBeCloseTo(1.35, 5);
    expect(scaleOf(2)).toBeCloseTo(MAX_SCALE, 5);
    expect(scaleOf(-1)).toBe(1);
  });
});

describe("speakingLevel", () => {
  it("follows read aloud's sound on the listener's scale", () => {
    expect(speakingLevel(0, 0)).toBe(0);
    expect(speakingLevel(0.003, 0)).toBe(0);
    expect(speakingLevel(0.2, 0)).toBeCloseTo(visualLevel(levelOf(0.2)), 5);
    expect(speakingLevel(0.2, 0)).toBeGreaterThan(0.5);
  });

  it("pulses gently when the sound's loudness cannot be known", () => {
    expect(speakingLevel(null, 0)).toBeCloseTo(pulse(0), 5);
    expect(speakingLevel(null, 800)).toBeCloseTo(pulse(800), 5);
    expect(pulse(800)).toBeGreaterThan(pulse(0));
    expect(pulse(800)).toBeLessThan(1);
  });
});
