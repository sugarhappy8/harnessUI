import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OverlayStage } from "./OverlayStage";

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

describe("OverlayStage", () => {
  it("defaults to idle before the first overlay-annotations event", () => {
    const { container } = render(<OverlayStage />);
    expect(container.firstChild).toBeNull();
  });

  it("renders nothing when idle", () => {
    const { container } = render(<OverlayStage state={{ mode: "idle", annotations: [] }} />);
    expect(container.firstChild).toBeNull();
  });

  it("preserves the classic red perimeter border in computer mode", () => {
    const { container } = render(<OverlayStage state={{ mode: "computer", annotations: [] }} />);
    const el = container.querySelector('[data-overlay-mode="computer"]');
    expect(el).toBeTruthy();
    expect(el?.className).toContain("border-danger");
  });

  it("renders click ripple and action caption in handsfree-act mode", () => {
    const { container } = render(
      <OverlayStage
        state={{
          mode: "handsfree-act",
          annotations: [
            { id: "a1", kind: "ripple", x: 0.5, y: 0.5, label: "Clicking Save" },
          ],
        }}
      />,
    );
    expect(container.querySelector('[data-annotation-kind="ripple"]')).toBeTruthy();
    expect(screen.getByText("Clicking Save")).toBeTruthy();
  });

  it("renders spotlight box and step callout in handsfree-guide mode", () => {
    const { container } = render(
      <OverlayStage
        state={{
          mode: "handsfree-guide",
          annotations: [
            {
              id: "g1",
              kind: "box",
              x: 0.2,
              y: 0.3,
              width: 0.2,
              height: 0.1,
              label: "Click Export",
              step: 2,
            },
          ],
        }}
      />,
    );
    expect(container.querySelector('[data-annotation-kind="box"]')).toBeTruthy();
    expect(screen.getByText("Click Export")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
  });
});
