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

  it("wraps a long label inside its pill instead of letting it run out", () => {
    const label = "Click the Settings icon in the top right corner, then choose Display from the list";
    const at = { x: 0.5, y: 0.5, label };
    render(
      <OverlayStage
        state={{
          mode: "handsfree-guide",
          annotations: [
            { id: "b", kind: "box", width: 0.2, height: 0.1, ...at },
            { id: "r", kind: "ripple", ...at },
          ],
        }}
      />,
    );
    const labels = screen.getAllByText(label);
    expect(labels).toHaveLength(2);
    for (const el of labels) {
      expect(el.className).toContain("max-w-xs");
      expect(el.className).toContain("break-words");
      expect(el.className).not.toContain("whitespace-nowrap");
    }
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

  it("marks where to press as a guide's, and what the app presses itself as its own", () => {
    const mark = { id: "a", kind: "ring" as const, x: 0.5, y: 0.5, label: "Save" };
    const { container, rerender } = render(<OverlayStage state={{ mode: "handsfree-guide", annotations: [mark] }} />);
    expect(container.querySelector(".hf-guide .ring-once")).not.toBeNull();
    rerender(<OverlayStage state={{ mode: "handsfree-act", annotations: [{ ...mark, kind: "ripple" }] }} />);
    expect(container.querySelector(".hf-guide")).toBeNull();
    expect(container.querySelector(".hf-ripple")).not.toBeNull();
  });
});
