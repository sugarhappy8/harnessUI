import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { FitDot, FitGauge } from "./FitBadge";

afterEach(cleanup);

describe("FitGauge", () => {
  it("says by its shape, not by colour alone, how well a model fits", () => {
    const lit = (["green", "yellow", "red"] as const).map((verdict) => {
      const { container } = render(<FitGauge verdict={verdict} />);
      return container.querySelectorAll("[data-fit-gauge] > :not(.bg-border-strong)").length;
    });
    expect(lit).toEqual([3, 2, 1]);
  });

  it("is a picture beside the word", () => {
    const { container } = render(<FitDot verdict="yellow" word="Tight fit" />);
    expect(container.textContent).toBe("Tight fit");
    expect(container.querySelector("[data-fit-gauge]")!.getAttribute("aria-hidden")).toBe("true");
  });
});
