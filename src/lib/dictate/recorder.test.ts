// Speaking instead of typing (0.4.0): the recorder's sums, its errors, and that it lets the
// microphone go (jsdom has no microphone: a fake one stands in, src/lib/testing/microphone.ts).
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { afterEach, describe, expect, it, vi } from "vitest";
import { fakeMicrophone } from "../testing/microphone";
import {
  concat,
  createRecorder,
  downsample,
  downsampler,
  MAX_RECORD_SECONDS,
  mapError,
  openMicrophone,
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

describe("createRecorder", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("records at 16 kHz and lets the microphone go on stop", async () => {
    const audio = fakeMicrophone({ rate: 48_000 });
    const rec = await createRecorder(() => undefined);
    // The mic button's microphone as in 0.4.0: no automatic gain (final review M-3).
    expect(audio.getUserMedia).toHaveBeenCalledWith({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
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
    const audio = fakeMicrophone();
    const rec = await createRecorder(() => undefined);
    audio.feed(sine(48_000, 0.1));
    rec.cancel();
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.close).toHaveBeenCalled();
    expect((await rec.stop()).length).toBe(0);
  });

  it("stops taking sound at five minutes and says so once", async () => {
    const audio = fakeMicrophone({ rate: PCM_RATE });
    const onLimit = vi.fn();
    const rec = await createRecorder(onLimit);
    const minute = new Float32Array(PCM_RATE * 60).fill(0.1);
    for (let i = 0; i < 6; i++) audio.feed(minute);
    expect(onLimit).toHaveBeenCalledTimes(1);
    expect(rec.seconds()).toBe(MAX_RECORD_SECONDS);
    expect((await rec.stop()).length).toBe(MAX_RECORD_SECONDS * PCM_RATE);
  });

  it("says why the microphone could not be used", async () => {
    fakeMicrophone({ refuse: "NotAllowedError" });
    await expect(createRecorder(() => undefined)).rejects.toMatchObject({ kind: "denied" });
    vi.unstubAllGlobals();
    vi.stubGlobal("navigator", { platform: "Win32" });
    await expect(createRecorder(() => undefined)).rejects.toMatchObject({ kind: "failed" });
  });
});

describe("openMicrophone", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("asks for one channel with the browser's echo and noise handling, as the 0.4.0 mic button did (no automatic gain)", async () => {
    const audio = fakeMicrophone();
    const mic = await openMicrophone(() => undefined);
    expect(audio.getUserMedia).toHaveBeenCalledWith({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
    });
    expect(audio.addModule).toHaveBeenCalledWith(WORKLET_URL);
    mic.close();
  });

  it("asks for the browser's automatic gain too only when told to (Talk)", async () => {
    const audio = fakeMicrophone();
    const mic = await openMicrophone(() => undefined, { autoGainControl: true });
    expect(audio.getUserMedia).toHaveBeenCalledWith({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
    mic.close();
  });

  it("hands each block over at 16 kHz as 16-bit samples, until it is closed", async () => {
    const audio = fakeMicrophone({ rate: 48_000 });
    const chunks: Int16Array[] = [];
    const mic = await openMicrophone((pcm) => chunks.push(pcm));
    audio.feed(new Float32Array(480).fill(0.5));
    expect(chunks).toHaveLength(1);
    expect(chunks[0]).toBeInstanceOf(Int16Array);
    expect(Array.from(chunks[0]!)).toEqual(new Array(160).fill(16384));
    mic.close();
    mic.close();
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    expect(audio.sources[0]!.disconnect).toHaveBeenCalled();
    expect(audio.nodes[0]!.disconnect).toHaveBeenCalled();
    audio.feed(new Float32Array(480).fill(0.5));
    expect(chunks).toHaveLength(1);
  });

  it("is closed by its signal once open", async () => {
    const audio = fakeMicrophone();
    const stop = new AbortController();
    const chunks: Int16Array[] = [];
    await openMicrophone((pcm) => chunks.push(pcm), { signal: stop.signal });
    stop.abort();
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    audio.feed(new Float32Array(480).fill(0.5));
    expect(chunks).toHaveLength(0);
  });

  it("resumes a suspended audio context without waiting for it", async () => {
    // Talk can start with no recent click (once its downloads finish): the context starts suspended.
    const audio = fakeMicrophone({ state: "suspended" });
    const mic = await openMicrophone(() => undefined);
    expect(audio.resume).toHaveBeenCalledTimes(1);
    mic.close();
    vi.unstubAllGlobals();
    const running = fakeMicrophone();
    (await openMicrophone(() => undefined)).close();
    expect(running.resume).not.toHaveBeenCalled();
  });

  it("says once when the microphone is lost, and lets everything go", async () => {
    const audio = fakeMicrophone();
    const onLost = vi.fn();
    const chunks: Int16Array[] = [];
    const mic = await openMicrophone((pcm) => chunks.push(pcm), { onLost });
    audio.loseTrack();
    audio.loseTrack();
    expect(onLost).toHaveBeenCalledTimes(1);
    expect(onLost.mock.calls[0]![0]).toBeInstanceOf(RecorderError);
    expect(onLost.mock.calls[0]![0]).toMatchObject({ kind: "none" });
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    audio.feed(new Float32Array(480).fill(0.5));
    expect(chunks).toHaveLength(0);
    mic.close();
    expect(audio.close).toHaveBeenCalledTimes(1);
  });

  it("does not call a microphone closed on purpose lost", async () => {
    const audio = fakeMicrophone();
    const onLost = vi.fn();
    const mic = await openMicrophone(() => undefined, { onLost });
    mic.close();
    expect(audio.endedListeners()).toBe(0);
    audio.loseTrack();
    expect(onLost).not.toHaveBeenCalled();
  });

  it("rejects as lost when the microphone goes while it opens", async () => {
    const audio = fakeMicrophone({ holdModule: true });
    const onLost = vi.fn();
    const opening = openMicrophone(() => undefined, { onLost });
    await vi.waitFor(() => expect(audio.addModule).toHaveBeenCalled());
    audio.loseTrack();
    expect(audio.close).toHaveBeenCalledTimes(1);
    audio.loadModule();
    await expect(opening).rejects.toMatchObject({ kind: "none" });
    expect(onLost).not.toHaveBeenCalled();
    expect(audio.nodes).toHaveLength(0);
  });

  it("a recording whose microphone is lost keeps what it heard (0.4.0 behaviour)", async () => {
    const audio = fakeMicrophone({ rate: PCM_RATE });
    const rec = await createRecorder(() => undefined);
    audio.feed(new Float32Array(1600).fill(0.1));
    audio.loseTrack();
    expect(audio.track.stop).toHaveBeenCalled();
    expect((await rec.stop()).length).toBe(1600);
  });

  it("lets everything go when a later step fails", async () => {
    const audio = fakeMicrophone({ failNode: true });
    await expect(openMicrophone(() => undefined)).rejects.toMatchObject({ kind: "failed" });
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.close).toHaveBeenCalled();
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

describe("createRecorder microphone isolation", () => {
  it("skips loopback defaults and honors saved voice mic preference", async () => {
    const { saveVoiceMicId } = await import("./devices");
    const { createRecorder } = await import("./recorder");
    const getUserMedia = vi.fn(async () => ({
      getTracks: () => [{ stop: vi.fn(), label: "USB Mic", addEventListener: vi.fn(), removeEventListener: vi.fn(), getSettings: () => ({ deviceId: "usb-1" }) }],
      getAudioTracks: () => [{ stop: vi.fn(), label: "USB Mic", addEventListener: vi.fn(), removeEventListener: vi.fn(), getSettings: () => ({ deviceId: "usb-1" }) }],
    }));
    const enumerateDevices = vi.fn(async () => [
      { kind: "audioinput", deviceId: "default", groupId: "g-loop", label: "Default - Stereo Mix" },
      { kind: "audioinput", deviceId: "loop-1", groupId: "g-loop", label: "Stereo Mix" },
      { kind: "audioinput", deviceId: "usb-1", groupId: "g-usb", label: "USB Mic" },
    ]);
    class FakeContext {
      sampleRate = 16_000;
      state = "running";
      audioWorklet = { addModule: vi.fn().mockResolvedValue(undefined) };
      close = vi.fn().mockResolvedValue(undefined);
      resume = vi.fn().mockResolvedValue(undefined);
      createMediaStreamSource() {
        return { connect: vi.fn(), disconnect: vi.fn() };
      }
    }
    class FakeNode {
      port = { onmessage: null };
      disconnect = vi.fn();
    }
    vi.stubGlobal("navigator", { mediaDevices: { getUserMedia, enumerateDevices } });
    vi.stubGlobal("AudioContext", FakeContext);
    vi.stubGlobal("AudioWorkletNode", FakeNode);

    saveVoiceMicId(null);
    const recAuto = await createRecorder(() => undefined);
    recAuto.cancel();
    expect(getUserMedia).toHaveBeenLastCalledWith({
      audio: {
        channelCount: 1,
        echoCancellation: true,
        noiseSuppression: true,
        deviceId: { exact: "usb-1" },
      },
    });

    saveVoiceMicId("usb-explicit");
    const recExplicit = await createRecorder(() => undefined);
    recExplicit.cancel();
    expect(getUserMedia).toHaveBeenLastCalledWith({
      audio: {
        channelCount: 1,
        echoCancellation: true,
        noiseSuppression: true,
        deviceId: { exact: "usb-explicit" },
      },
    });
    saveVoiceMicId(null);
    vi.unstubAllGlobals();
  });

  it("keeps off the computer's own sound when the chosen microphone is gone and the default is a loopback", async () => {
    const { openMicrophone } = await import("./recorder");
    const audio = fakeMicrophone();
    const mic = (deviceId: string, label: string) => {
      const track = { stop: vi.fn(), label, addEventListener: vi.fn(), removeEventListener: vi.fn(), getSettings: () => ({ deviceId }) };
      return { track, getTracks: () => [track], getAudioTracks: () => [track] };
    };
    const loop = mic("loop-1", "Stereo Mix");
    const builtIn = mic("built-in", "Microphone Array");
    const getUserMedia = vi.fn(async (c: MediaStreamConstraints) => {
      const id = ((c.audio as MediaTrackConstraints).deviceId as { exact: string } | undefined)?.exact;
      if (id === undefined) return loop;
      if (id === "built-in") return builtIn;
      throw Object.assign(new Error("gone"), { name: "OverconstrainedError" });
    });
    vi.stubGlobal("navigator", {
      mediaDevices: {
        getUserMedia,
        enumerateDevices: async () => [
          { kind: "audioinput", deviceId: "default", groupId: "g-loop", label: "Default - Stereo Mix" },
          { kind: "audioinput", deviceId: "loop-1", groupId: "g-loop", label: "Stereo Mix" },
          { kind: "audioinput", deviceId: "built-in", groupId: "g-in", label: "Microphone Array" },
        ],
      },
    });
    const onDeviceResolved = vi.fn();
    const opened = await openMicrophone(() => undefined, { deviceId: "headset", avoidLoopback: true, onDeviceResolved });
    expect(onDeviceResolved).toHaveBeenCalledWith({ deviceId: "built-in", label: "Microphone Array", skippedLoopbackLabel: "Stereo Mix" });
    expect(loop.track.stop).toHaveBeenCalled();
    expect(audio.contexts).toHaveLength(1);
    opened.close();
    vi.unstubAllGlobals();
  });
});

