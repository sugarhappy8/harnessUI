// The talk circle's movement (0.4.1 T5): how loud a level looks, how it is smoothed, and the
// reply's own sound read through one analyser per <audio> element.
import { afterEach, describe, expect, it, vi } from "vitest";
import { levelOf } from "../../lib/talk/vad";
import {
  ATTACK_MS,
  MAX_SCALE,
  RELEASE_MS,
  analyserLevel,
  primeTalkAudio,
  replyAnalyser,
  resetTalkAudioForTests,
  scaleOf,
  smooth,
  visualLevel,
} from "./motion";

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

/** A stand-in for the browser's AudioContext that records the graph it was asked for. */
function fakeAudio(opts: { state?: AudioContextState; throwOnSource?: boolean } = {}) {
  const made = { contexts: 0, sources: 0, resumes: 0, connections: [] as [string, string][] };
  class FakeAnalyser {
    fftSize = 2048;
    name = "analyser";
    connect(to: { name: string }) {
      made.connections.push([this.name, to.name]);
    }
    getFloatTimeDomainData(out: Float32Array) {
      out.fill(0.1);
    }
  }
  class FakeContext {
    state: AudioContextState = opts.state ?? "running";
    destination = { name: "destination" };
    constructor() {
      made.contexts += 1;
    }
    resume() {
      made.resumes += 1;
      return Promise.resolve();
    }
    createAnalyser() {
      return new FakeAnalyser();
    }
    createMediaElementSource() {
      made.sources += 1;
      if (opts.throwOnSource) throw new Error("already connected");
      return {
        name: "source",
        connect(to: { name: string }) {
          made.connections.push(["source", to.name]);
        },
      };
    }
  }
  vi.stubGlobal("AudioContext", FakeContext);
  return made;
}

afterEach(() => {
  vi.unstubAllGlobals();
  resetTalkAudioForTests();
});

describe("replyAnalyser", () => {
  it("has none where the browser has no AudioContext", () => {
    vi.stubGlobal("AudioContext", undefined);
    expect(replyAnalyser(document.createElement("audio"))).toBeNull();
  });

  it("makes one source per element, through the analyser to the speakers, so the sound still plays", () => {
    const made = fakeAudio();
    const el = document.createElement("audio");
    const first = replyAnalyser(el);
    expect(first).not.toBeNull();
    expect(replyAnalyser(el)).toBe(first);
    expect(made.sources).toBe(1);
    expect(made.contexts).toBe(1);
    expect(made.connections).toEqual([
      ["source", "analyser"],
      ["analyser", "destination"],
    ]);
    // Another element gets its own, in the same context.
    expect(replyAnalyser(document.createElement("audio"))).not.toBe(first);
    expect(made.sources).toBe(2);
    expect(made.contexts).toBe(1);
  });

  it("takes no source while the context is not running (the sound would go silent), and asks it to resume", () => {
    const made = fakeAudio({ state: "suspended" });
    expect(replyAnalyser(document.createElement("audio"))).toBeNull();
    expect(made.sources).toBe(0);
    expect(made.resumes).toBe(1);
  });

  it("gives up on an element whose source cannot be made, and never asks again", () => {
    const made = fakeAudio({ throwOnSource: true });
    const el = document.createElement("audio");
    expect(replyAnalyser(el)).toBeNull();
    expect(replyAnalyser(el)).toBeNull();
    expect(made.sources).toBe(1);
  });

  it("primes the context from a press, once", () => {
    const made = fakeAudio({ state: "suspended" });
    primeTalkAudio();
    primeTalkAudio();
    expect(made.contexts).toBe(1);
    expect(made.resumes).toBe(2);
  });

  it("does not throw when the context cannot be made", () => {
    vi.stubGlobal(
      "AudioContext",
      class {
        constructor() {
          throw new Error("no audio");
        }
      },
    );
    expect(() => primeTalkAudio()).not.toThrow();
    expect(replyAnalyser(document.createElement("audio"))).toBeNull();
  });
});

describe("analyserLevel", () => {
  it("reads the sound's level on the listener's scale", () => {
    fakeAudio();
    const analyser = replyAnalyser(document.createElement("audio"));
    expect(analyser).not.toBeNull();
    expect(analyserLevel(analyser!)).toBeCloseTo(levelOf(0.1), 5);
  });
});
