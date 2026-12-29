// The talk circle (0.4.1 T5): a button named for what a tap does (and marked as doing nothing when
// a tap does nothing), coloured by the phase, growing with the level unless the person asked for
// less motion, and drawing frames only while it moves.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
const level = vi.hoisted(() => ({ now: 0 as number | null }));
vi.mock("../../store/readAloud", () => ({ readAloudLevel: () => level.now }));

const { TALK } = await import("../../lib/words");
const { levelOf } = await import("../../lib/talk/vad");
const { useTalk } = await import("../../store/talk");
type TalkPhase = import("../../store/talk").TalkPhase;
const { circleActs, circleLabel, circleTone, TalkCircle } = await import("./TalkCircle");
const { scaleOf, visualLevel } = await import("./motion");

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
  level.now = 0;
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

const disc = () => document.querySelector<HTMLElement>("[data-talk-disc]")!;
const scale = () => Number(disc().dataset.scale);

describe("circleLabel, circleActs and circleTone", () => {
  it("names the circle for what a tap does", () => {
    expect(circleLabel("speaking", "Speaking")).toBe(TALK.interrupt);
    expect(circleLabel("thinking", "Thinking...")).toBe(TALK.interrupt);
    expect(circleLabel("paused", TALK.paused)).toBe(TALK.again);
    expect(circleLabel("listening", TALK.listening)).toBe(TALK.listening);
    expect(circleLabel("turning", TALK.turning)).toBe(TALK.turning);
    expect(circleLabel("waiting", TALK.waiting)).toBe(TALK.waiting);
  });

  it("acts only where a tap does something", () => {
    for (const p of ["speaking", "thinking", "paused", "needs"] as const) expect(circleActs(p)).toBe(true);
    for (const p of ["checking", "listening", "hearing", "turning", "waiting"] as const) expect(circleActs(p)).toBe(false);
  });

  it("colours each phase; a pause is red only for a failure", () => {
    expect(circleTone("listening", null)).toBe("listen");
    expect(circleTone("hearing", null)).toBe("hear");
    expect(circleTone("turning", null)).toBe("work");
    expect(circleTone("thinking", null)).toBe("work");
    expect(circleTone("checking", null)).toBe("work");
    expect(circleTone("speaking", null)).toBe("speak");
    expect(circleTone("waiting", null)).toBe("wait");
    expect(circleTone("paused", "idle")).toBe("rest");
    expect(circleTone("paused", "busy")).toBe("rest");
    expect(circleTone("paused", "timeout")).toBe("failed");
    expect(circleTone("paused", "failure")).toBe("failed");
  });
});

describe("TalkCircle", () => {
  it("is a button that taps the store where a tap acts, named per phase", () => {
    motion(false);
    const tap = vi.fn();
    useTalk.setState({ tap });
    setPhase("speaking", { line: TALK.speaking });
    render(<TalkCircle />);
    const circle = screen.getByRole("button", { name: TALK.interrupt });
    expect(circle.getAttribute("data-tone")).toBe("speak");
    expect(circle.getAttribute("aria-disabled")).toBeNull();
    fireEvent.click(circle);
    expect(tap).toHaveBeenCalledTimes(1);
    setPhase("paused", { line: TALK.paused, pausedBy: "idle" });
    expect(screen.getByRole("button", { name: TALK.again }).getAttribute("data-tone")).toBe("rest");
  });

  it("says a tap does nothing while listening, hearing, turning and waiting, and does nothing", () => {
    motion(false);
    const tap = vi.fn();
    useTalk.setState({ tap });
    render(<TalkCircle />);
    for (const [p, line] of [
      ["listening", TALK.listening],
      ["hearing", TALK.hearing],
      ["turning", TALK.turning],
      ["waiting", TALK.waiting],
    ] as const) {
      setPhase(p, { line });
      const circle = screen.getByRole("button", { name: line });
      expect(circle.getAttribute("aria-disabled")).toBe("true");
      fireEvent.click(circle);
    }
    expect(tap).not.toHaveBeenCalled();
  });

  it("is red for a failure and quiet for a busy pause", () => {
    motion(false);
    setPhase("paused", { line: TALK.busy, pausedBy: "busy" });
    render(<TalkCircle />);
    expect(screen.getByRole("button").getAttribute("data-tone")).toBe("rest");
    setPhase("paused", { line: TALK.sendFailed("No model."), pausedBy: "failure" });
    expect(screen.getByRole("button").getAttribute("data-tone")).toBe("failed");
  });

  it("grows with the microphone's level while listening, smoothed, and shrinks back slower", () => {
    motion(false);
    setPhase("hearing", { line: TALK.hearing, level: 0.9 });
    render(<TalkCircle />);
    step(16);
    step(16);
    const early = scale();
    expect(early).toBeGreaterThan(1);
    expect(early).toBeLessThan(1.35);
    step(16, 30);
    expect(scale()).toBeCloseTo(1.35, 2);
    expect(disc().style.transform).toMatch(/^scale\(1\.3/);
    act(() => useTalk.setState({ level: 0 }));
    step(60);
    // Release (250 ms) is slower than attack (60 ms): after 60 ms most of the size is still there.
    expect(scale()).toBeGreaterThan(1.2);
    step(16, 120);
    expect(scale()).toBeCloseTo(1, 2);
  });

  it("draws no frames where it does not move (thinking, waiting, paused)", () => {
    motion(false);
    for (const p of ["thinking", "waiting", "paused", "turning", "checking"] as const) {
      setPhase(p, { level: 0.9 });
      const { unmount } = render(<TalkCircle />);
      expect(frames).toHaveLength(0);
      unmount();
    }
  });

  it("leaving a phase that moves, settles back to rest, then stops drawing", () => {
    motion(false);
    setPhase("hearing", { line: TALK.hearing, level: 0.9 });
    render(<TalkCircle />);
    step(16, 30);
    expect(scale()).toBeGreaterThan(1.3);
    setPhase("turning", { line: TALK.turning });
    step(16, 200);
    expect(scale()).toBe(1);
    expect(frames).toHaveLength(0);
  });

  it("follows read aloud's own loudness while speaking", () => {
    motion(false);
    level.now = 0.2;
    setPhase("speaking", { line: TALK.speaking });
    render(<TalkCircle />);
    step(16, 60);
    expect(scale()).toBeCloseTo(scaleOf(visualLevel(levelOf(0.2))), 2);
    level.now = 0;
    step(16, 150);
    expect(scale()).toBeCloseTo(1, 2);
  });

  it("pulses gently while speaking when the reply's loudness cannot be known", () => {
    motion(false);
    level.now = null;
    setPhase("speaking", { line: TALK.speaking });
    render(<TalkCircle />);
    step(16, 60);
    expect(scale()).toBeGreaterThan(1);
    expect(scale()).toBeLessThan(1.35);
  });

  it("makes no audio context while the reply speaks (the reply's sound path is not touched)", () => {
    motion(false);
    const made = vi.fn();
    vi.stubGlobal(
      "AudioContext",
      class {
        constructor() {
          made();
        }
      },
    );
    level.now = 0.1;
    setPhase("speaking", { line: TALK.speaking });
    render(<TalkCircle />);
    step(16, 30);
    expect(made).not.toHaveBeenCalled();
  });

  it("stays still with reduced motion: no scaling, no frames, the colour alone", () => {
    motion(true);
    setPhase("hearing", { line: TALK.hearing, level: 0.9 });
    render(<TalkCircle />);
    expect(frames).toHaveLength(0);
    expect(disc().style.transform).toBe("");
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

  it("B5.3: shrinks to 64 px under 600 px window height", () => {
    motion(false);
    setPhase("speaking", { line: TALK.speaking });
    render(<TalkCircle />);
    const circle = screen.getByRole("button");
    expect(circle.className).toContain("size-24");
    expect(circle.className).toContain("[@media(max-height:599px)]:size-16");
  });

  it("shows bars as high as the sound while a voice is heard, and an icon while it only listens", () => {
    motion(false);
    setPhase("listening", { line: TALK.listening, level: 0 });
    const { container } = render(<TalkCircle />);
    expect(container.querySelector(".voice-bars")).toBeNull();
    act(() => useTalk.setState({ phase: "hearing", level: 0.9 }));
    step(16, 40);
    const bars = container.querySelector<HTMLElement>(".voice-bars-level")!;
    expect(Number(bars.style.getPropertyValue("--level"))).toBeGreaterThan(0.9);
  });
});
