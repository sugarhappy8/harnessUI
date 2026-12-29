import { describe, expect, it } from "vitest";
import { resample, wavPeaks } from "./wavPeaks";

/** A mono WAV of `samples` (-1 to 1), 16-bit or 32-bit float, with a chunk of notes before them. */
function wav(samples: number[], how: { float?: boolean; notes?: number; claims?: number } = {}): ArrayBuffer {
  const size = how.float ? 4 : 2;
  const notes = how.notes ?? 0;
  const pad = notes % 2;
  const head = 12 + 24 + (notes ? 8 + notes + pad : 0) + 8;
  const bytes = new ArrayBuffer(head + samples.length * size);
  const v = new DataView(bytes);
  const tag = (at: number, t: string) => [...t].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  tag(0, "RIFF");
  tag(8, "WAVE");
  tag(12, "fmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, how.float ? 3 : 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, 24_000, true);
  v.setUint16(34, size * 8, true);
  let at = 36;
  if (notes) {
    tag(at, "LIST");
    v.setUint32(at + 4, notes, true);
    at += 8 + notes + pad;
  }
  tag(at, "data");
  v.setUint32(at + 4, how.claims ?? samples.length * size, true);
  samples.forEach((s, i) => (how.float ? v.setFloat32(at + 8 + i * 4, s, true) : v.setInt16(at + 8 + i * 2, Math.round(s * 32767), true)));
  return bytes;
}

const loudAtTheEnd = [...Array(100).fill(0.1), ...Array(100).fill(-0.8)] as number[];

describe("wavPeaks", () => {
  it("answers how loud each stretch is against the loudest", () => {
    for (const how of [{}, { float: true }, { notes: 5 }]) {
      const peaks = wavPeaks(wav(loudAtTheEnd, how), 2)!;
      expect(peaks[1]).toBeCloseTo(1, 2);
      expect(peaks[0]).toBeGreaterThan(0.1);
      expect(peaks[0]).toBeLessThan(0.4);
    }
  });

  it("says nothing about silence, or what is not a WAV it can read", () => {
    expect(wavPeaks(wav(Array(200).fill(0) as number[]), 4)).toBeNull();
    expect(wavPeaks(new ArrayBuffer(8), 4)).toBeNull();
    expect(wavPeaks(new ArrayBuffer(200), 4)).toBeNull();
    const eightBit = wav(loudAtTheEnd);
    new DataView(eightBit).setUint16(34, 8, true);
    expect(wavPeaks(eightBit, 4)).toBeNull();
    expect(wavPeaks(wav([Infinity, 1], { float: true }), 1)).toBeNull();
  });

  it("never reads past the file, whatever length it claims", () => {
    expect(wavPeaks(wav(loudAtTheEnd, { claims: 0xffffffff }), 2)).toHaveLength(2);
  });

  it("is quick for minutes of sound", () => {
    const long = wav(new Array<number>(24_000 * 60).fill(0.5));
    const from = performance.now();
    expect(wavPeaks(long, 200)).toHaveLength(200);
    expect(performance.now() - from).toBeLessThan(250);
  });
});

describe("resample", () => {
  it("keeps the loudest of what falls together, and never makes up more", () => {
    expect(resample([0.1, 0.9, 0.2, 0.3], 2)).toEqual([0.9, 0.3]);
    expect(resample([0.1, 0.9], 5)).toEqual([0.1, 0.9]);
  });
});
