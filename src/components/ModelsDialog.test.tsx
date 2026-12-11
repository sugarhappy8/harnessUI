// The Models dialog fits a small window (0.5.0 A4): it is never taller than the window less room
// above and below, so its title and Close models stay on screen and its list scrolls.
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";

vi.mock("./models/Installed", () => ({ Installed: () => <p>installed</p> }));
vi.mock("./models/Browse", () => ({ Browse: () => <p>browse</p> }));
vi.mock("./models/Downloads", () => ({ Downloads: () => <p>downloads</p> }));
vi.mock("./models/Compare", () => ({ Compare: () => <p>compare</p>, CompareTabLabel: () => <>Compare</> }));

const { ModelsDialog } = await import("./ModelsDialog");

const classes = (el: HTMLElement) => el.className.split(/\s+/);

describe("Models: the dialog fits the window", () => {
  afterEach(() => cleanup());

  it("bounds the dialog to the window's height", () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    const dialog = screen.getByRole("dialog");
    // Full height (38rem) at the default window size; in a shorter window it shrinks, leaving
    // 4.5rem above and below, as Settings does (SettingsDialog.test.tsx).
    expect(classes(dialog)).toContain("max-h-[calc(100vh-9rem)]");
    expect(classes(dialog)).toContain("h-[38rem]");
  });

  // [0.5.0 E1.1] Zoomed to 150%, the smallest window (480 px high) is 320 px high in the page's own
  // pixels, and the 4.5rem above and below left the dialog 176 px, its tabs and 50 px of content.
  // Under 28rem (448 px, which no window at 100% is) it leaves 1.5rem instead.
  it("leaves 1.5rem above and below in a window under 28rem high (a zoomed one)", () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(classes(screen.getByRole("dialog"))).toContain("[@media(max-height:28rem)]:max-h-[calc(100vh-3rem)]");
  });
});
