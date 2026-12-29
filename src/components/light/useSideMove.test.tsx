import { render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { fakeMotion } from "./testing";
import { sideWidth, useSideMove } from "./useSideMove";

let asked: { current: number | null };
let row: { current: HTMLDivElement | null };

function Page(props: { open: boolean }) {
  const rowRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const askedRef = useRef<number | null>(null);
  useSideMove(rowRef, stageRef, props.open, askedRef);
  return (
    <div
      ref={(el) => {
        rowRef.current = el;
        row = rowRef;
        asked = askedRef;
      }}
    >
      {props.open && <aside />}
      <div ref={stageRef} />
    </div>
  );
}

afterEach(() => vi.restoreAllMocks());

it("folds from where the list stood, also the first time, and only when the person asked", () => {
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(256);
  const motion = fakeMotion();
  const { rerender } = render(<Page open />);
  rerender(<Page open={false} />);
  expect(motion.moves.filter((m) => m.animation.id === "side")).toHaveLength(0);
  rerender(<Page open />);
  asked.current = sideWidth(row.current);
  rerender(<Page open={false} />);
  expect(asked.current).toBeNull();
  const [stage] = motion.moves.filter((m) => m.animation.id === "side");
  expect(JSON.stringify(stage!.frames)).toContain("translateX(256px)");
  motion.restore();
});
