// The Models dialog fits a small window (0.5.0 A4): it is never taller than the window less room
// above and below, so its title and Close models stay on screen and its list scrolls.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("./models/Installed", () => ({ Installed: () => <p>installed</p> }));
vi.mock("./models/Browse", () => ({
  Browse: (props: { initialQuery?: string }) => <p>browse: {props.initialQuery ?? "nothing asked"}</p>,
}));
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
    expect(classes(dialog)).toContain("max-h-[86vh]");
    expect(classes(dialog)).toContain("h-[44rem]");
  });

  // [0.5.0 E1.1] Zoomed to 150%, the smallest window (480 px high) is 320 px high in the page's own
  // pixels, and the 4.5rem above and below left the dialog 176 px, its tabs and 50 px of content.
  // Under 28rem (448 px, which no window at 100% is) it leaves 1.5rem instead.
  it("leaves 1.5rem above and below in a window under 28rem high (a zoomed one)", () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(classes(screen.getByRole("dialog"))).toContain("[@media(max-height:28rem)]:max-h-[calc(100vh-3rem)]");
  });
});

describe("Models: a search handed over by the model menu", () => {
  afterEach(() => cleanup());

  // [1.1.0 V5] The Enter in the menu's filter can still be held as the dialog opens on its Close.
  it("is not closed by the held key that opened it, only by a press of its own", () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    const close = screen.getByRole("button", { name: "Close models" });
    expect(document.activeElement).toBe(close);
    for (const key of ["Enter", " "]) expect(fireEvent.keyDown(close, { key, repeat: true }), key).toBe(false);
    expect(fireEvent.keyDown(close, { key: "Enter" })).toBe(true);
  });

  const ask = (query: string) =>
    act(async () => {
      window.dispatchEvent(new CustomEvent("app:open-models", { detail: { tab: "browse", query } }));
    });
  const tab = (name: string) =>
    act(async () => {
      fireEvent.mouseDown(screen.getByRole("tab", { name }), { button: 0 });
    });

  it("fills Browse once, not again after another tab", async () => {
    render(<ModelsDialog open onOpenChange={() => undefined} />);
    await ask("deepseek-r1");
    expect(screen.getByText("browse: deepseek-r1")).toBeTruthy();
    await tab("Downloads");
    await tab("Browse");
    expect(screen.getByText("browse: nothing asked")).toBeTruthy();
    // A new one is still handed over.
    await ask("qwen");
    expect(screen.getByText("browse: qwen")).toBeTruthy();
  });

  it("fills Browse when it opens the dialog, and not again after the dialog was closed", async () => {
    const view = render(<ModelsDialog open={false} onOpenChange={() => undefined} />);
    await ask("deepseek-r1");
    view.rerender(<ModelsDialog open onOpenChange={() => undefined} />);
    expect(screen.getByText("browse: deepseek-r1")).toBeTruthy();
    view.rerender(<ModelsDialog open={false} onOpenChange={() => undefined} />);
    view.rerender(<ModelsDialog open onOpenChange={() => undefined} />);
    await tab("Browse");
    expect(screen.getByText("browse: nothing asked")).toBeTruthy();
  });
});
