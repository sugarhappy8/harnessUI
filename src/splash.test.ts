import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

// The startup animation is static HTML and CSS in index.html: it shows before any script has
// run, so nothing here may need script, a second file or the network. These tests read the
// file as text (the page itself is never loaded by vitest).
const page = readFileSync(resolve(__dirname, "../index.html"), "utf8");
const brand = readFileSync(resolve(__dirname, "components/Brand.tsx"), "utf8");
const style = /<style>([\s\S]*?)<\/style>/.exec(page)?.[1] ?? "";

describe("the startup animation in index.html", () => {
  it("is a sibling after #root, hidden from assistive technology, before the one script", () => {
    const root = page.indexOf('<div id="root"></div>');
    const splash = page.indexOf('<div id="splash" aria-hidden="true">');
    const script = page.indexOf("<script");
    expect(root).toBeGreaterThan(-1);
    expect(splash).toBeGreaterThan(root);
    expect(script).toBeGreaterThan(splash);
    expect(page.match(/<script/g)).toHaveLength(1);
  });

  it("goes away without script once the app has drawn into #root", () => {
    const rule = /#root:not\(:empty\) ~ #splash\s*\{([^}]*)\}/.exec(style)?.[1] ?? "";
    expect(rule).toContain("opacity: 0");
    expect(rule).toContain("visibility: hidden");
    // It never takes a click, shown or not: the app under it must be usable at once.
    expect(/#splash\s*\{[^}]*pointer-events: none/.test(style)).toBe(true);
  });

  // R3-14: the halo breathed forever behind the app, hidden, and kept waking the page to draw it.
  it("stops moving once the app has drawn, and is hidden once its fade has ended", () => {
    const still = /#root:not\(:empty\) ~ #splash \*\s*\{([^}]*)\}/.exec(style)?.[1] ?? "";
    expect(still).toContain("animation: none");
    // Hidden when the fade has ended: visibility waits for the opacity's 0.2 s.
    const splash = /#splash\s*\{([^}]*)\}/.exec(style)?.[1] ?? "";
    expect(splash).toContain("transition: opacity 0.2s ease-out, visibility 0s linear 0.2s");
  });

  it("has its own colours for dark, so it does not wait for the stylesheet", () => {
    expect(style).toContain("@media (prefers-color-scheme: dark)");
    // The app's tokens win once the stylesheet is there; until then these are used.
    expect(style).toContain("var(--bg, #fbfbfd)");
    expect(style).toContain("var(--bg, #0e0f13)");
  });

  it("stands still for people who asked for less motion", () => {
    const reduced = /@media \(prefers-reduced-motion: reduce\)\s*\{([\s\S]*?\})\s*\}/.exec(style)?.[1] ?? "";
    expect(reduced).toContain("animation: none");
    expect(reduced).toContain("transition: none");
  });

  it("moves only opacity and transform", () => {
    const frames = [...style.matchAll(/@keyframes [\w-]+\s*\{([\s\S]*?\})\s*\}/g)].map((m) => m[1] ?? "");
    expect(frames.length).toBeGreaterThan(0);
    for (const body of frames) {
      const properties = [...body.matchAll(/([a-z-]+)\s*:/g)].map((m) => m[1]);
      expect(properties.filter((p) => p !== "opacity" && p !== "transform")).toEqual([]);
    }
  });

  it("loads nothing: no address, no file, no font", () => {
    expect(page).not.toContain("://");
    expect(style).not.toContain("url(");
    expect(style).not.toContain("@import");
    expect(style).not.toContain("@font-face");
  });

  it("draws the same mark as the app (the two windows of src/components/Brand.tsx)", () => {
    const rects = [...brand.matchAll(/<rect ([^/]*)\/>/g)].map((m) => m[1] ?? "");
    expect(rects).toHaveLength(2);
    for (const rect of rects) {
      for (const name of ["x", "y", "width", "height", "rx"]) {
        const value = new RegExp(`\\b${name}="([^"]+)"`).exec(rect)?.[1];
        expect(value, name).toBeDefined();
        expect(page).toContain(`${name}="${value}"`);
      }
    }
  });
});
