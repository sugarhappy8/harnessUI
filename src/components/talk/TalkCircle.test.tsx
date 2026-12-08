// The talk circle (0.4.1 T5): a button named for what a tap does, coloured by the phase, growing
// with the level unless the person asked for less motion.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TALK } from "../../lib/words";
import { useTalk, type TalkPhase } from "../../store/talk";
import { circleLabel, circleTone, TalkCircle } from "./TalkCircle";

const INITIAL = useTalk.getState();

/** `matchMedia` answering `reduce` for the reduced-motion query. */
function motion(reduce: boolean) {
  vi.stubGlobal(
    "matchMedia",
    vi.fn((query: string) => ({
      matches: reduce && query.includes("prefers-reduced-motion"),
      media: query,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    })),
  );
}

let frames: FrameRequestCallback[] = [];
let now = 0;

beforeEach(() => {
  frames = [];
  now = 0;
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
    frames.push(cb);
    return frames.length;
  });
  vi.stubGlobal("cancelAnimationFrame", () => undefined);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  useTalk.setState(INITIAL, true);
});

/** Runs the frames waiting, `ms` apart, `count` times. */
function step(ms: number, count = 1) {
  for (let i = 0; i < count; i++) {
    now += ms;
    const run = frames;
    frames = [];
    for (const cb of run) cb(now);
  }
}

function setPhase(phase: TalkPhase, extra: Partial<ReturnType<typeof useTalk.getState>> = {}) {
  act(() => useTalk.setState({ phase, line: extra.line ?? `line for ${phase}`, ...extra }));
}

describe("circleLabel and circleTone", () => {
  it("names the circle for what a tap does", () => {
    expect(circleLabel("speaking", "Speaking")).toBe(TALK.interrupt);
    expect(circleLabel("thinking", "Thinking...")).toBe(TALK.interrupt);
    expect(circleLabel("paused", TALK.paused)).toBe(TALK.again);
    expect(circleLabel("listening", TALK.listening)).toBe(TALK.listening);
    expect(circleLabel("waiting", TALK.waiting)).toBe(TALK.waiting);
  });

  it("colours each phase", () => {
    expect(circleTone("listening", "")).toBe("listen");
    expect(circleTone("hearing", "")).toBe("hear");
    expect(circleTone("turning", "")).toBe("work");
    expect(circleTone("thinking", "")).toBe("work");
    expect(circleTone("checking", "")).toBe("work");
    expect(circleTone("speaking", "")).toBe("speak");
    expect(circleTone("waiting", "")).toBe("wait");
    expect(circleTone("paused", TALK.paused)).toBe("rest");
    expect(circleTone("paused", TALK.pausedIdle)).toBe("rest");
    expect(circleTone("paused", TALK.sendFailed("No model."))).toBe("failed");
  });
});

describe("TalkCircle", () => {
  it("is a button that taps the store, named per phase", () => {
    motion(false);
    const tap = vi.fn();
    useTalk.setState({ tap });
    setPhase("speaking", { line: TALK.speaking });
    render(<TalkCircle />);
    const circle = screen.getByRole("button", { name: TALK.interrupt });
    expect(circle.getAttribute("data-tone")).toBe("speak");
    fireEvent.click(circle);
    expect(tap).toHaveBeenCalledTimes(1);
    setPhase("paused", { line: TALK.paused });
    expect(screen.getByRole("button", { name: TALK.again }).getAttribute("data-tone")).toBe("rest");
    setPhase("listening", { line: TALK.listening });
    expect(screen.getByRole("button", { name: TALK.listening }).getAttribute("data-tone")).toBe("listen");
  });

  it("grows with the microphone's level while listening, smoothed, and shrinks back slower", () => {
    motion(false);
    setPhase("hearing", { line: TALK.hearing, level: 0.9 });
    render(<TalkCircle />);
    const disc = document.querySelector<HTMLElement>("[data-talk-disc]")!;
    step(16);
    step(16);
    const early = Number(disc.dataset.scale);
    expect(early).toBeGreaterThan(1);
    expect(early).toBeLessThan(1.35);
    step(16, 30);
    expect(Number(disc.dataset.scale)).toBeCloseTo(1.35, 2);
    expect(disc.style.transform).toMatch(/^scale\(1\.3/);
    act(() => useTalk.setState({ level: 0 }));
    step(60);
    const falling = Number(disc.dataset.scale);
    // Release (250 ms) is slower than attack (60 ms): after 60 ms most of the size is still there.
    expect(falling).toBeGreaterThan(1.2);
    step(16, 120);
    expect(Number(disc.dataset.scale)).toBeCloseTo(1, 2);
  });

  it("does not grow for the microphone while thinking", () => {
    motion(false);
    setPhase("thinking", { line: TALK.thinking, level: 0.9 });
    render(<TalkCircle />);
    step(16, 20);
    expect(Number(document.querySelector<HTMLElement>("[data-talk-disc]")!.dataset.scale)).toBeCloseTo(1, 3);
  });

  it("pulses gently while speaking when the reply's sound cannot be read", () => {
    motion(false);
    vi.stubGlobal("AudioContext", undefined);
    setPhase("speaking", { line: TALK.speaking });
    render(<TalkCircle />);
    step(16, 60);
    const scale = Number(document.querySelector<HTMLElement>("[data-talk-disc]")!.dataset.scale);
    expect(scale).toBeGreaterThan(1);
    expect(scale).toBeLessThan(1.35);
  });

  it("stays still with reduced motion: no scaling, no frames, the colour alone", () => {
    motion(true);
    setPhase("hearing", { line: TALK.hearing, level: 0.9 });
    render(<TalkCircle />);
    expect(frames).toHaveLength(0);
    const disc = document.querySelector<HTMLElement>("[data-talk-disc]")!;
    expect(disc.style.transform).toBe("");
    expect(screen.getByRole("button").getAttribute("data-tone")).toBe("hear");
    expect(screen.getByRole("button").getAttribute("data-still")).toBe("true");
  });

  it("stops its frames once gone", () => {
    motion(false);
    setPhase("listening", { line: TALK.listening });
    const { unmount } = render(<TalkCircle />);
    step(16);
    unmount();
    step(16);
    expect(frames).toHaveLength(0);
  });
});
