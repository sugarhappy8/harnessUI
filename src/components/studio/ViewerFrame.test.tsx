// How the viewer's picture arrives: out of its tile, then a step to the side of the arrow pressed.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { fakeMotion } from "../light/testing";
import { StarMark } from "./results";
import { growFrom, StandIn, ViewerFrame } from "./ViewerFrame";

const box = (left: number, top: number, width: number, height: number) => ({ left, top, width, height });

let motion: ReturnType<typeof fakeMotion>;
beforeEach(() => {
  motion = fakeMotion();
});
afterEach(() => {
  cleanup();
  motion.restore();
});

describe("growFrom", () => {
  it("lays the whole picture over its tile", () => {
    // 1000 x 1000 shown at 400 x 400 in the middle of the frame; the tile is 100 x 100.
    expect(growFrom(box(0, 0, 100, 100), box(100, 100, 600, 400), [1000, 1000])).toBe("translate(-350px, -250px) scale(0.25)");
  });

  it("starts nowhere when the tile is out of sight or nothing is laid out", () => {
    expect(growFrom(box(0, -500, 100, 100), box(0, 0, 600, 400), [10, 10])).toBeNull();
    expect(growFrom(box(0, 0, 0, 0), box(0, 0, 600, 400), [10, 10])).toBeNull();
    expect(growFrom(box(0, 0, 100, 100), box(0, 0, 0, 0), [10, 10])).toBeNull();
  });
});

describe("ViewerFrame", () => {
  const frame = (outputId: string, index: number) => (
    <ViewerFrame outputId={outputId} index={index} sides={[100, 100]}>
      <i />
    </ViewerFrame>
  );
  const shifts = () => motion.moves.map((m) => String(m.frames[0]?.transform));

  it("goes to the side of the arrow pressed, and stays put for the same result", () => {
    const { rerender } = render(frame("o1", 0));
    expect(shifts()).toEqual([]);
    rerender(frame("o2", 1));
    rerender(frame("o2", 1));
    rerender(frame("o1", 0));
    expect(shifts()).toEqual(["translateX(16px)", "translateX(-16px)"]);
  });

  it("grows out of its tile as the viewer opens", () => {
    const real = Element.prototype.getBoundingClientRect;
    Element.prototype.getBoundingClientRect = function (this: Element) {
      return (this.hasAttribute("data-viewer-frame") ? box(0, 0, 200, 200) : box(10, 10, 50, 50)) as DOMRect;
    };
    try {
      render(
        <>
          <div data-output-tile="o1" />
          {frame("o1", 0)}
        </>,
      );
    } finally {
      Element.prototype.getBoundingClientRect = real;
    }
    expect(shifts()).toEqual(["translate(-65px, -65px) scale(0.5)"]);
  });

  it("does not move under reduced motion", () => {
    motion.restore();
    motion = fakeMotion(true);
    const { rerender } = render(frame("o1", 0));
    rerender(frame("o2", 1));
    expect(motion.moves).toEqual([]);
  });

  it("shows the tile's own picture meanwhile, unnamed", () => {
    render(
      <div data-output-tile="o1">
        <img src="blob:small" alt="" />
      </div>,
    );
    const { container } = render(<StandIn outputId="o1" sides={[100, 50]} />);
    const img = container.querySelector("img[data-stand-in]");
    expect(img?.getAttribute("src")).toBe("blob:small");
    expect(img?.getAttribute("aria-hidden")).toBe("true");
    expect(render(<StandIn outputId="gone" sides={[1, 1]} />).container.childElementCount).toBe(0);
  });
});

it("a star pops as it is put on, not when it was there already", () => {
  const { container, rerender } = render(<StarMark starred />);
  const popped = () => container.querySelector("svg")!.classList.contains("pop-on");
  expect(popped()).toBe(false);
  rerender(<StarMark starred={false} />);
  expect(popped()).toBe(false);
  rerender(<StarMark starred />);
  expect(popped()).toBe(true);
});
