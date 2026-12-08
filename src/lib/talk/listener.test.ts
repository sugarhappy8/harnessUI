// Talk mode (0.4.1): the listener opens the microphone once, turns its sound into what the
// voice-end detector says, and lets everything go when it is closed (jsdom has no microphone:
// a fake one stands in, src/lib/testing/microphone.ts).
import { afterEach, describe, expect, it, vi } from "vitest";
import { downsample, downsampler, PCM_RATE, RecorderError, toInt16, WORKLET_URL } from "../dictate/recorder";
import { fakeMicrophone, type FakeMicrophone } from "../testing/microphone";
import { createListener, makeListener, setListenerFactory, type ListenerFactory } from "./listener";
import { createVad, type VadEvent } from "./vad";

const RATE = 48_000;
/** The worklet's block. */
const BLOCK = 128;

function quiet(seconds: number, rate = RATE): Float32Array {
  return new Float32Array(Math.round(rate * seconds));
}

function tone(seconds: number, rate = RATE, loudness = 0.3): Float32Array {
  const out = new Float32Array(Math.round(rate * seconds));
  for (let i = 0; i < out.length; i++) out[i] = loudness * Math.sin((2 * Math.PI * 220 * i) / rate);
  return out;
}

function join(...parts: Float32Array[]): Float32Array {
  const out = new Float32Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

/** `sound` through the worklet, a block at a time. */
function play(audio: FakeMicrophone, sound: Float32Array) {
  for (let at = 0; at < sound.length; at += BLOCK) audio.feed(sound.subarray(at, at + BLOCK));
}

const kinds = (events: VadEvent[]) => events.map((e) => e.type).filter((t) => t !== "level");

/** Calibration, a second of speech, then enough quiet to end it. */
const SPOKEN = () => join(quiet(0.5), tone(1), quiet(1.2));

afterEach(() => {
  vi.unstubAllGlobals();
  setListenerFactory(null);
});

describe("createListener", () => {
  it("opens the microphone as the recorder does and forwards what the detector says", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e));
    expect(audio.getUserMedia).toHaveBeenCalledWith({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
    expect(audio.addModule).toHaveBeenCalledWith(WORKLET_URL);
    const sound = SPOKEN();
    play(audio, sound);
    // The same events, in the same order, as the detector gives for the same sound at 16 kHz.
    const expected = createVad().push(toInt16(downsample(sound, downsampler(RATE))));
    expect(events.map((e) => e.type)).toEqual(expected.map((e) => e.type));
    expect(kinds(events)).toEqual(["start", "end"]);
    const end = events.find((e) => e.type === "end");
    expect(end?.type === "end" && end.audio).toBeInstanceOf(Int16Array);
    const audioLength = end?.type === "end" ? end.audio.length : 0;
    // Pre-roll + a second of speech + the trail: a second and a half at most.
    expect(audioLength).toBeGreaterThan(PCM_RATE);
    expect(audioLength).toBeLessThanOrEqual(1.5 * PCM_RATE);
    expect(events.filter((e) => e.type === "level").length).toBeGreaterThan(100);
    listener.close();
  });

  it("passes the detector's options on", async () => {
    const audio = fakeMicrophone({ rate: PCM_RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e), { vad: { calibrateMs: 0, startMs: 600 } });
    play(audio, join(tone(0.4, PCM_RATE), quiet(1.2, PCM_RATE)));
    expect(kinds(events)).toEqual([]);
    play(audio, join(tone(0.8, PCM_RATE), quiet(1.2, PCM_RATE)));
    expect(kinds(events)).toEqual(["start", "end"]);
    listener.close();
  });

  it("raises the bar to start while strict", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e), { vad: { startMs: 150, strictStartMs: 300 } });
    // 200 ms: over the 150 ms to start, under the 300 ms of strict mode.
    const burst = join(tone(0.2), quiet(1.2));
    play(audio, quiet(0.5));
    listener.setStrict(true);
    play(audio, burst);
    expect(kinds(events)).toEqual([]);
    listener.setStrict(false);
    play(audio, burst);
    expect(kinds(events)[0]).toBe("start");
    listener.close();
  });

  it("only passes levels on while hearing is paused, and forgets that sound after", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e));
    play(audio, quiet(0.5));
    listener.pauseHearing(true);
    const before = events.length;
    play(audio, tone(1));
    const paused = events.slice(before);
    expect(paused.length).toBeGreaterThan(0);
    expect(paused.every((e) => e.type === "level")).toBe(true);
    listener.pauseHearing(false);
    // What was heard while paused never ends as an utterance.
    play(audio, quiet(1.2));
    expect(kinds(events)).toEqual([]);
    // A new one is heard from its own start, without the paused sound.
    play(audio, SPOKEN().subarray(Math.round(0.5 * RATE)));
    expect(kinds(events)).toEqual(["start", "end"]);
    const end = events.find((e) => e.type === "end");
    expect(end?.type === "end" ? end.audio.length : 0).toBeLessThanOrEqual(1.5 * PCM_RATE);
    // Pausing twice or resuming while not paused changes nothing.
    listener.pauseHearing(false);
    listener.close();
  });

  it("lets everything go on close, delivers nothing after, and can be closed twice", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e));
    play(audio, quiet(0.1));
    listener.close();
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    expect(audio.nodes[0]!.disconnect).toHaveBeenCalled();
    expect(audio.sources[0]!.disconnect).toHaveBeenCalled();
    const count = events.length;
    play(audio, SPOKEN());
    audio.ports[0]?.onmessage?.({ data: tone(0.1) });
    expect(events.length).toBe(count);
    listener.close();
    listener.setStrict(true);
    listener.pauseHearing(true);
    listener.pauseHearing(false);
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
  });

  it("delivers nothing more once closed from inside an event", async () => {
    const audio = fakeMicrophone({ rate: PCM_RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => {
      events.push(e);
      if (e.type === "start") listener.close();
    });
    // One block holding the start and the end: nothing after the start is delivered.
    audio.feed(join(quiet(0.5, PCM_RATE), tone(1, PCM_RATE), quiet(1.2, PCM_RATE)));
    expect(events.at(-1)?.type).toBe("start");
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
  });

  it("says why the microphone could not be used, and keeps nothing open", async () => {
    let audio = fakeMicrophone({ refuse: "NotAllowedError" });
    const onEvent = vi.fn();
    const denied = createListener(onEvent);
    await expect(denied).rejects.toBeInstanceOf(RecorderError);
    await expect(denied).rejects.toMatchObject({ kind: "denied" });
    expect(audio.contexts).toHaveLength(0);

    vi.unstubAllGlobals();
    fakeMicrophone({ refuse: "NotReadableError" });
    await expect(createListener(onEvent)).rejects.toMatchObject({ kind: "busy" });

    vi.unstubAllGlobals();
    audio = fakeMicrophone({ failModule: "TypeError" });
    await expect(createListener(onEvent)).rejects.toMatchObject({ kind: "failed" });
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.close).toHaveBeenCalled();

    vi.unstubAllGlobals();
    audio = fakeMicrophone({ failNode: true });
    await expect(createListener(onEvent)).rejects.toMatchObject({ kind: "failed" });
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.close).toHaveBeenCalled();

    vi.unstubAllGlobals();
    vi.stubGlobal("navigator", { platform: "Win32" });
    await expect(createListener(onEvent)).rejects.toMatchObject({ kind: "failed" });
    expect(onEvent).not.toHaveBeenCalled();
  });
});

describe("closing while it opens (the signal)", () => {
  it("before the worklet is loaded: rejects as aborted and leaves nothing open", async () => {
    const audio = fakeMicrophone({ rate: RATE, holdModule: true });
    const onEvent = vi.fn();
    const stop = new AbortController();
    const opening = createListener(onEvent, { signal: stop.signal });
    await vi.waitFor(() => expect(audio.addModule).toHaveBeenCalled());
    stop.abort();
    audio.loadModule();
    await expect(opening).rejects.toMatchObject({ name: "AbortError" });
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.close).toHaveBeenCalled();
    expect(audio.nodes).toHaveLength(0);
    play(audio, SPOKEN());
    expect(onEvent).not.toHaveBeenCalled();
  });

  it("while the microphone is being asked for: no audio context is made", async () => {
    const audio = fakeMicrophone({ holdMic: true });
    const stop = new AbortController();
    const opening = createListener(() => undefined, { signal: stop.signal });
    stop.abort();
    audio.grantMic();
    await expect(opening).rejects.toMatchObject({ name: "AbortError" });
    expect(audio.track.stop).toHaveBeenCalled();
    expect(audio.contexts).toHaveLength(0);
  });

  it("already aborted: the microphone is not asked for", async () => {
    const audio = fakeMicrophone();
    const stop = new AbortController();
    stop.abort();
    await expect(createListener(() => undefined, { signal: stop.signal })).rejects.toMatchObject({ name: "AbortError" });
    expect(audio.getUserMedia).not.toHaveBeenCalled();
  });

  it("after it opened: aborting closes it", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const stop = new AbortController();
    await createListener((e) => events.push(e), { signal: stop.signal });
    stop.abort();
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    play(audio, SPOKEN());
    expect(events).toHaveLength(0);
  });
});

describe("makeListener", () => {
  it("uses the factory set for tests, and the real one again after null", async () => {
    const fake = { setStrict: vi.fn(), pauseHearing: vi.fn(), close: vi.fn() };
    const factory = vi.fn<ListenerFactory>(() => Promise.resolve(fake));
    setListenerFactory(factory);
    const onEvent = vi.fn();
    await expect(makeListener(onEvent, { vad: { startMs: 100 } })).resolves.toBe(fake);
    expect(factory).toHaveBeenCalledWith(onEvent, { vad: { startMs: 100 } });
    setListenerFactory(null);
    fakeMicrophone({ refuse: "NotFoundError" });
    await expect(makeListener(onEvent)).rejects.toMatchObject({ kind: "none" });
    expect(factory).toHaveBeenCalledTimes(1);
  });
});
