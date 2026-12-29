import { afterEach, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { StepMark } from "./TaskParts";

afterEach(cleanup);
const mark = () => document.querySelector("[data-mark]")!;

it("draws the tick of a step that is ticked off, and not of one that was done before", () => {
  const { rerender, unmount } = render(<StepMark status="doing" />);
  expect(mark().getAttribute("data-mark")).toBe("doing");
  rerender(<StepMark status="done" />);
  expect(mark().classList.contains("mark-draw")).toBe(true);
  unmount();
  render(<StepMark status="done" />);
  expect(mark().classList.contains("mark-draw")).toBe(false);
});
