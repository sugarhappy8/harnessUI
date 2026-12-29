// A clip's sound as its seek bar: read once, only for a clip that stays on screen, and never in
// the way of the slider, which is what is moved and read out.
import { useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render } from "@testing-library/react";
import { useVoice } from "../../store/voice";
import { ClipWave } from "./ClipWave";
import { forgetPeaks, LONGEST_SECONDS, useClipPeaks } from "./useClipPeaks";

/** A second of 16-bit sound, loud in its second half. */
function wav(): ArrayBuffer {
  const n = 1000;
  const v = new DataView(new ArrayBuffer(44 + n * 2));
  const tag = (at: number, t: string) => [...t].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  tag(0, "RIFF");
  tag(8, "WAVEfmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, 1000, true);
  v.setUint16(34, 16, true);
  tag(36, "data");
  v.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, i < n / 2 ? 2000 : 30000, true);
  return v.buffer as ArrayBuffer;
}

let seen: ((on: boolean) => void)[] = [];
let asked: string[] = [];
beforeEach(() => {
  vi.useFakeTimers();
  forgetPeaks();
  seen = [];
  asked = [];
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      constructor(tell: (e: { isIntersecting: boolean }[]) => void) {
        seen.push((on) => tell([{ isIntersecting: on }]));
      }
      observe() {}
      disconnect() {}
    },
  );
  useVoice.setState({ clipBytes: async (id: string) => (asked.push(id), wav()) });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function Clip(props: { id: string; seconds?: number }) {
  const place = useRef<HTMLDivElement>(null);
  const peaks = useClipPeaks(place, props.id, props.seconds ?? 1);
  return (
    <div ref={place} data-clip={props.id}>
      {peaks && <ClipWave peaks={peaks} at={0.25} playing within={place} />}
    </div>
  );
}
const settle = () => act(async () => void (await vi.advanceTimersByTimeAsync(300)));
const waves = () => document.querySelectorAll("[data-clip-wave]").length;

describe("a clip's sound", () => {
  it("is read once it has stayed on screen, and not again for the same clip", async () => {
    const { unmount } = render(<Clip id="a" />);
    await settle();
    expect(asked).toEqual([]);
    act(() => seen[0]!(true));
    await settle();
    expect(asked).toEqual(["a"]);
    expect(waves()).toBe(1);
    unmount();
    render(<Clip id="a" />);
    expect(waves()).toBe(1);
    expect(asked).toEqual(["a"]);
  });

  it("is not read for a clip that is only scrolled past, or a long one", async () => {
    render(<Clip id="a" />);
    act(() => seen[0]!(true));
    act(() => seen[0]!(false));
    await settle();
    render(<Clip id="long" seconds={LONGEST_SECONDS + 1} />);
    await settle();
    expect(seen).toHaveLength(1);
    expect(asked).toEqual([]);
    expect(waves()).toBe(0);
  });

  it("leaves the plain bar where it cannot be read, and does not ask again", async () => {
    useVoice.setState({ clipBytes: async (id: string) => (asked.push(id), Promise.reject(new Error("gone"))) });
    const { unmount } = render(<Clip id="a" />);
    act(() => seen[0]!(true));
    await settle();
    unmount();
    render(<Clip id="a" />);
    await settle();
    expect(asked).toEqual(["a"]);
    expect(waves()).toBe(0);
  });

  it("is a picture, lit up to where it plays", async () => {
    render(<Clip id="a" />);
    act(() => seen[0]!(true));
    await settle();
    const wave = document.querySelector<HTMLElement>("[data-clip-wave]")!;
    expect(wave.getAttribute("aria-hidden")).toBe("true");
    expect(wave.style.getPropertyValue("--at")).toBe("0.25");
    expect(wave.querySelectorAll("path")).toHaveLength(2);
  });
});
