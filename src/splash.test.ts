import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

// The startup animation is static HTML and CSS in index.html: it shows before any script has
// run, so nothing in it may need script, a second file or the network. These tests read the
// file as text (the page itself is never loaded by vitest). One small script runs before it
// (public/theme-boot.js, R3-27): it only says which colours a theme chosen in the app wants,
// and the splash shows in the system's colours without it.
const page = readFileSync(resolve(__dirname, "../index.html"), "utf8");
const head = /<head>([\s\S]*?)<\/head>/.exec(page)?.[1] ?? "";
const brand = readFileSync(resolve(__dirname, "components/Brand.tsx"), "utf8");
const style = /<style>([\s\S]*?)<\/style>/.exec(page)?.[1] ?? "";

describe("the startup animation in index.html", () => {
  it("is a sibling after #root, hidden from assistive technology, before the app's script", () => {
    const root = page.indexOf('<div id="root"></div>');
    const splash = page.indexOf('<div id="splash" aria-hidden="true">');
    const script = page.indexOf('<script type="module"');
    expect(root).toBeGreaterThan(-1);
    expect(splash).toBeGreaterThan(root);
    expect(script).toBeGreaterThan(splash);
    // The app's script, and the theme's in <head>: no other.
    expect(page.match(/<script/g)).toHaveLength(2);
  });

  // R3-27: Dark chosen in the app on a light system showed a light splash, then the app turned
  // dark (and the reverse): the theme was set only once the app's script had run.
  it("takes the theme chosen in the app before the first paint", () => {
    // A classic script of the app's own (the CSP allows 'self', no inline script), in <head>,
    // neither deferred nor async, so it has run before <body> is drawn.
    expect(head).toContain('<script src="/theme-boot.js"></script>');
    expect(head.indexOf('<script src="/theme-boot.js">')).toBeLessThan(head.indexOf("<style>"));
    // A chosen theme wins over the system's: dark when chosen, and the system's dark only when
    // Light was not chosen.
    expect(style).toMatch(/:root\[data-theme="dark"\] #splash\s*\{\s*background: var\(--bg, #0e0f13\);/);
    expect(style).toMatch(/:root\[data-theme="dark"\] \.splash-mark,\s*:root\[data-theme="dark"\] \.splash-halo\s*\{/);
    const dark = /@media \(prefers-color-scheme: dark\)\s*\{([\s\S]*?\})\s*\}/.exec(style)?.[1] ?? "";
    expect(dark).toMatch(/:root:not\(\[data-theme="light"\]\) #splash\s*\{/);
    expect(dark).not.toMatch(/^\s*#splash/m);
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

  it("loads nothing from elsewhere: no address, no font", () => {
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
