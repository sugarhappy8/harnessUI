// Speaking instead of typing (0.4.0): the recorder's sums, its errors, and that it lets the
// microphone go (jsdom has no microphone: a fake one stands in).
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  concat,
  createRecorder,
  downsample,
  downsampler,
  MAX_RECORD_SECONDS,
  mapError,
  PCM_RATE,
  RecorderError,
  toInt16,
  WORKLET_URL,
} from "./recorder";

function sine(rate: number, seconds: number, hz = 440, loudness = 0.5): Float32Array {
  const out = new Float32Array(Math.round(rate * seconds));
  for (let i = 0; i < out.length; i++) out[i] = loudness * Math.sin((2 * Math.PI * hz * i) / rate);
  return out;
}

function rms(x: Float32Array): number {
  return Math.sqrt(x.reduce((s, v) => s + v * v, 0) / Math.max(1, x.length));
}

describe("downsample", () => {
  it("brings 48 kHz and 44.1 kHz to 16 kHz with the length and the energy kept", () => {
    for (const rate of [48_000, 44_100]) {
      const input = sine(rate, 1);
      const out = downsample(input, downsampler(rate));
      expect(Math.abs(out.length - PCM_RATE)).toBeLessThanOrEqual(1);
      expect(rms(out)).toBeGreaterThan(rms(input) * 0.9);
      expect(rms(out)).toBeLessThan(rms(input) * 1.05);
    }
  });

  it("carries what is left of one block into the next", () => {
    const input = sine(44_100, 1);
    const state = downsampler(44_100);
    const parts: Float32Array[] = [];
    for (let at = 0; at < input.length; at += 128) parts.push(downsample(input.subarray(at, at + 128), state));
    const whole = downsample(input, downsampler(44_100));
    expect(parts.reduce((n, p) => n + p.length, 0)).toBe(whole.length);
  });

  it("leaves 16 kHz as it is", () => {
    const input = Float32Array.from([0.1, -0.2, 0.3]);
    expect(Array.from(downsample(input, downsampler(PCM_RATE)))).toEqual(Array.from(input));
  });
});

describe("toInt16 and concat", () => {
  it("clips to 16 bits", () => {
    expect(Array.from(toInt16(Float32Array.from([0, 1, -1, 2, -2, 0.5])))).toEqual([0, 32767, -32768, 32767, -32768, 16384]);
  });

  it("puts the parts one after the other", () => {
    expect(Array.from(concat([Int16Array.from([1, 2]), Int16Array.from([]), Int16Array.from([3])]))).toEqual([1, 2, 3]);
  });
});

describe("mapError", () => {
  it("names each of the browser's errors as one of four kinds", () => {
    const kind = (name: string) => mapError(Object.assign(new Error("x"), { name })).kind;
    expect(kind("NotAllowedError")).toBe("denied");
    expect(kind("SecurityError")).toBe("denied");
    expect(kind("NotFoundError")).toBe("none");
    expect(kind("OverconstrainedError")).toBe("none");
    expect(kind("NotReadableError")).toBe("busy");
    expect(kind("AbortError")).toBe("busy");
    expect(kind("TypeError")).toBe("failed");
    expect(mapError("odd").kind).toBe("failed");
    const own = new RecorderError("busy");
    expect(mapError(own)).toBe(own);
  });
});

/** A fake microphone and audio context: what was asked, and what was let go. */
function fakeAudio(opts: { refuse?: string; rate?: number } = {}) {
  const track = { stop: vi.fn() };
  const stream = { getTracks: () => [track] };
  const getUserMedia = vi.fn(() =>
    opts.refuse ? Promise.reject(Object.assign(new Error("no"), { name: opts.refuse })) : Promise.resolve(stream),
  );
  const ports: { onmessage: ((e: { data: Float32Array }) => void) | null }[] = [];
  const close = vi.fn(() => Promise.resolve());
  const addModule = vi.fn(() => Promise.resolve());
  class FakeContext {
    sampleRate = opts.rate ?? 48_000;
    audioWorklet = { addModule };
    close = close;
    createMediaStreamSource() {
      return { connect: vi.fn(), disconnect: vi.fn() };
    }
  }
  class FakeNode {
    port = { onmessage: null as ((e: { data: Float32Array }) => void) | null };
    constructor() {
      ports.push(this.port);
    }
    disconnect() {}
  }
  vi.stubGlobal("navigator", { mediaDevices: { getUserMedia }, platform: "Win32" });
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal("AudioWorkletNode", FakeNode);
  const feed = (samples: Float32Array) => ports[0]?.onmessage?.({ data: samples });
  return { track, getUserMedia, close, addModule, feed };
}

describe("createRecorder", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("records at 16 kHz and lets the microphone go on stop", async () => {
    const audio = fakeAudio({ rate: 48_000 });
    const rec = await createRecorder(() => undefined);
    expect(audio.addModule).toHaveBeenCalledWith(WORKLET_URL);
    audio.feed(sine(48_000, 0.5));
    expect(rec.seconds()).toBeCloseTo(0.5, 2);
    const pcm = await rec.stop();
    expect(pcm.length).toBe(8000);
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.close).toHaveBeenCalled();
    // Nothing more is taken after it stopped.
    audio.feed(sine(48_000, 0.5));
    expect(rec.seconds()).toBeCloseTo(0.5, 2);
  });

  it("lets it go on cancel too, and keeps nothing", async () => {
    const audio = fakeAudio();
    const rec = await createRecorder(() => undefined);
    audio.feed(sine(48_000, 0.1));
    rec.cancel();
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.close).toHaveBeenCalled();
    expect((await rec.stop()).length).toBe(0);
  });

  it("stops taking sound at five minutes and says so once", async () => {
    const audio = fakeAudio({ rate: PCM_RATE });
    const onLimit = vi.fn();
    const rec = await createRecorder(onLimit);
    const minute = new Float32Array(PCM_RATE * 60).fill(0.1);
    for (let i = 0; i < 6; i++) audio.feed(minute);
    expect(onLimit).toHaveBeenCalledTimes(1);
    expect(rec.seconds()).toBe(MAX_RECORD_SECONDS);
    expect((await rec.stop()).length).toBe(MAX_RECORD_SECONDS * PCM_RATE);
  });

  it("says why the microphone could not be used", async () => {
    fakeAudio({ refuse: "NotAllowedError" });
    await expect(createRecorder(() => undefined)).rejects.toMatchObject({ kind: "denied" });
    vi.unstubAllGlobals();
    vi.stubGlobal("navigator", { platform: "Win32" });
    await expect(createRecorder(() => undefined)).rejects.toMatchObject({ kind: "failed" });
  });
});

describe("the worklet", () => {
  it("posts a copy of the first channel and keeps running", () => {
    const source = readFileSync("public/dictate-worklet.js", "utf8");
    let made: { process(inputs: Float32Array[][]): boolean; port: { postMessage: ReturnType<typeof vi.fn> } } | null = null;
    class AudioWorkletProcessor {
      port = { postMessage: vi.fn() };
    }
    const registerProcessor = (name: string, cls: new () => typeof made) => {
      expect(name).toBe("dictate-capture");
      made = new cls();
    };
    runInNewContext(source, { AudioWorkletProcessor, registerProcessor, Float32Array });
    expect(made).not.toBeNull();
    const channel = Float32Array.from([0.1, 0.2]);
    expect(made!.process([[channel]])).toBe(true);
    const [chunk, transfer] = made!.port.postMessage.mock.calls[0] as [Float32Array, ArrayBuffer[]];
    expect(Array.from(chunk)).toEqual(Array.from(channel));
    expect(chunk).not.toBe(channel);
    expect(transfer).toEqual([chunk.buffer]);
    expect(made!.process([[]])).toBe(true);
    expect(made!.port.postMessage).toHaveBeenCalledTimes(1);
  });
});
