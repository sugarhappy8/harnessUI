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
  it("opens the microphone as the recorder does, with the browser's automatic gain added, and forwards what the detector says", async () => {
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

describe("closing while it opens: the details", () => {
  it("lets the microphone go at once when aborted while the worklet loads", async () => {
    const audio = fakeMicrophone({ holdModule: true });
    const stop = new AbortController();
    const opening = createListener(() => undefined, { signal: stop.signal });
    await vi.waitFor(() => expect(audio.addModule).toHaveBeenCalled());
    stop.abort();
    // Not waiting for a module that may never load.
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    audio.loadModule();
    await expect(opening).rejects.toMatchObject({ name: "AbortError" });
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
  });

  it("rejects with the signal's own reason", async () => {
    fakeMicrophone({ holdModule: true });
    const stop = new AbortController();
    const reason = new Error("talk ended");
    const opening = createListener(() => undefined, { signal: stop.signal });
    stop.abort(reason);
    await expect(opening).rejects.toBe(reason);
  });

  it("rejects with the abort's reason when the module then fails", async () => {
    const audio = fakeMicrophone({ holdModule: true });
    const stop = new AbortController();
    const reason = new Error("talk ended");
    const opening = createListener(() => undefined, { signal: stop.signal });
    await vi.waitFor(() => expect(audio.addModule).toHaveBeenCalled());
    stop.abort(reason);
    audio.failModule("NotSupportedError");
    await expect(opening).rejects.toBe(reason);
  });

  it("rejects with the abort's reason when the microphone is then refused", async () => {
    const audio = fakeMicrophone({ holdMic: true, refuse: "NotAllowedError" });
    const stop = new AbortController();
    const reason = new Error("talk ended");
    const opening = createListener(() => undefined, { signal: stop.signal });
    stop.abort(reason);
    audio.grantMic();
    await expect(opening).rejects.toBe(reason);
    expect(audio.contexts).toHaveLength(0);
  });

  it("does not hand back a listener aborted as the microphone finished opening", async () => {
    const stop = new AbortController();
    const reason = new Error("talk ended");
    const audio = fakeMicrophone({ onConnect: () => stop.abort(reason) });
    const onEvent = vi.fn();
    await expect(createListener(onEvent, { signal: stop.signal })).rejects.toBe(reason);
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    play(audio, SPOKEN());
    expect(onEvent).not.toHaveBeenCalled();
  });
});

describe("pausing mid-utterance", () => {
  it("cancels an utterance under way exactly once", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e));
    play(audio, join(quiet(0.5), tone(0.5)));
    expect(kinds(events)).toEqual(["start"]);
    listener.pauseHearing(true);
    expect(kinds(events)).toEqual(["start", "cancel"]);
    expect(events.at(-1)).toEqual({ type: "cancel" });
    play(audio, join(tone(0.5), quiet(1.2)));
    listener.pauseHearing(false);
    listener.pauseHearing(true);
    expect(kinds(events)).toEqual(["start", "cancel"]);
    listener.close();
  });

  it("cancels nothing when no utterance is under way", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e));
    listener.pauseHearing(true);
    listener.pauseHearing(false);
    play(audio, SPOKEN());
    expect(kinds(events)).toEqual(["start", "end"]);
    listener.pauseHearing(true);
    expect(kinds(events)).toEqual(["start", "end"]);
    listener.close();
  });
});

describe("the microphone lost mid-conversation", () => {
  it("says so once, lets everything go and delivers nothing after", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const onLost = vi.fn();
    const listener = await createListener((e) => events.push(e), { onLost });
    play(audio, quiet(0.2));
    audio.loseTrack();
    audio.loseTrack();
    expect(onLost).toHaveBeenCalledTimes(1);
    expect(onLost.mock.calls[0]![0]).toBeInstanceOf(RecorderError);
    expect(onLost.mock.calls[0]![0]).toMatchObject({ kind: "none" });
    expect(audio.track.stop).toHaveBeenCalledTimes(1);
    expect(audio.close).toHaveBeenCalledTimes(1);
    const count = events.length;
    audio.ports[0]?.onmessage?.({ data: tone(0.5) });
    expect(events.length).toBe(count);
    listener.close();
    expect(audio.close).toHaveBeenCalledTimes(1);
  });

  it("is not reported after it was closed", async () => {
    const audio = fakeMicrophone();
    const onLost = vi.fn();
    const listener = await createListener(() => undefined, { onLost });
    listener.close();
    audio.loseTrack();
    expect(onLost).not.toHaveBeenCalled();
  });
});

describe("at 44.1 kHz", () => {
  it("hears an utterance from end to end", async () => {
    const rate = 44_100;
    const audio = fakeMicrophone({ rate });
    const events: VadEvent[] = [];
    const listener = await createListener((e) => events.push(e));
    const sound = join(quiet(0.5, rate), tone(1, rate), quiet(1.2, rate));
    play(audio, sound);
    const expected = createVad().push(toInt16(downsample(sound, downsampler(rate))));
    expect(events.map((e) => e.type)).toEqual(expected.map((e) => e.type));
    expect(kinds(events)).toEqual(["start", "end"]);
    const end = events.find((e) => e.type === "end");
    const length = end?.type === "end" ? end.audio.length : 0;
    expect(length).toBeGreaterThan(PCM_RATE);
    expect(length).toBeLessThanOrEqual(1.5 * PCM_RATE);
    listener.close();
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

  it("D7.3: streams PCM chunks via onSpeechChunk only while VAD detects speech", async () => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const chunks: Int16Array[] = [];
    const listener = await createListener((e) => events.push(e), {
      onSpeechChunk: (pcm) => chunks.push(pcm),
    });
    // Quiet before speech -> no chunks streamed.
    play(audio, quiet(0.5));
    expect(chunks).toHaveLength(0);
    // Speech + trailing silence -> chunks streamed while speaking and utterance finishes.
    play(audio, join(tone(0.8), quiet(1.2)));
    expect(kinds(events)).toEqual(["start", "end"]);
    expect(chunks.length).toBeGreaterThan(0);
    const afterEnd = chunks.length;
    play(audio, quiet(0.5));
    expect(chunks.length).toBe(afterEnd);
    listener.close();
  });

  /** `chunks` one after the other. */
  const whole = (chunks: Int16Array[]) => chunks.flatMap((c) => Array.from(c));

  it.each([
    ["Talk's", {}],
    ["Hands Free's", { startMs: 200, minSpeechMs: 220 }],
  ])("streams the utterance from its very beginning, with %s start", async (_name, vad) => {
    const audio = fakeMicrophone({ rate: RATE });
    const events: VadEvent[] = [];
    const chunks: Int16Array[] = [];
    const listener = await createListener((e) => events.push(e), { vad, onSpeechChunk: (pcm) => chunks.push(pcm) });
    play(audio, SPOKEN());
    const end = events.find((e) => e.type === "end");
    const heard = end?.type === "end" ? Array.from(end.audio) : [];
    expect(heard.length).toBeGreaterThan(PCM_RATE);
    // The pre-roll and the speech before the `start` too; then the pause that ended it.
    const streamed = whole(chunks);
    expect(streamed.length).toBeGreaterThanOrEqual(heard.length);
    expect(streamed.slice(0, heard.length)).toEqual(heard);
    listener.close();
  });

  it("streams an utterance the limit cuts to its last sample and no further, and one held in a single block whole", async () => {
    const audio = fakeMicrophone({ rate: PCM_RATE });
    const events: VadEvent[] = [];
    const chunks: Int16Array[] = [];
    const listener = await createListener((e) => events.push(e), { vad: { limitMs: 1000 }, onSpeechChunk: (pcm) => chunks.push(pcm) });
    play(audio, join(quiet(0.5, PCM_RATE), tone(0.8, PCM_RATE)));
    const limit = events.find((e) => e.type === "limit");
    const cut = limit?.type === "limit" ? Array.from(limit.audio) : [];
    expect(cut).toHaveLength(PCM_RATE);
    expect(whole(chunks).slice(0, cut.length)).toEqual(cut);
    listener.close();

    const at = chunks.length;
    const again: VadEvent[] = [];
    const second = fakeMicrophone({ rate: PCM_RATE });
    const other = await createListener((e) => again.push(e), { onSpeechChunk: (pcm) => chunks.push(pcm) });
    second.feed(join(quiet(0.5, PCM_RATE), tone(1, PCM_RATE), quiet(1.2, PCM_RATE)));
    const end = again.find((e) => e.type === "end");
    expect(whole(chunks.slice(at))).toEqual(end?.type === "end" ? Array.from(end.audio) : null);
    other.close();
  });
});
