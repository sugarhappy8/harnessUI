import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

// [0.3.0 P1 items 8 and 10] The theme's colours and the primary button's focus mark, read from
// styles.css as text: jsdom draws nothing and knows no cascade layers. The ratios are WCAG's.
const css = readFileSync(resolve(__dirname, "styles.css"), "utf8");

/** The declarations of the first top-level block whose selector is `selector`. */
function block(selector: string): string {
  const at = css.indexOf(`${selector} {`);
  expect(at, selector).toBeGreaterThanOrEqual(0);
  return css.slice(css.indexOf("{", at) + 1, css.indexOf("}", at));
}

/** The value of `--name` in a block's declarations. */
function token(decls: string, name: string): string {
  const value = new RegExp(`--${name}:\\s*([^;]+);`).exec(decls)?.[1]?.trim();
  expect(value, `--${name}`).toBeTruthy();
  return value!;
}

type Rgb = [number, number, number];
const rgb = (hex: string): Rgb => {
  expect(hex, "a #rrggbb colour").toMatch(/^#[0-9a-f]{6}$/i);
  return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as Rgb;
};
const luminance = (c: Rgb) => {
  const [r, g, b] = c.map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)) as Rgb;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a: Rgb, b: Rgb) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
};
/** `colour` at `alpha` over `ground`, as the browser blends a see-through colour. */
const over = (colour: Rgb, alpha: number, ground: Rgb): Rgb => colour.map((v, i) => alpha * v + (1 - alpha) * ground[i]!) as Rgb;

const LIGHT = block(":root");
const DARK = block(':root[data-theme="dark"]');
const DARK_BY_SYSTEM = block('  :root:not([data-theme="light"])');

/** The see-through part of the focus ring's colour: `color-mix(in srgb, var(--focus) N%, transparent)`. */
function ringAlpha(): number {
  const mix = /^color-mix\(in srgb, var\(--focus\) (\d+)%, transparent\)$/.exec(token(css, "focus-ring"));
  expect(mix, "--focus-ring mixes --focus with transparent").toBeTruthy();
  return Number(mix![1]) / 100;
}

describe("the theme's colours (0.3.0 P1)", () => {
  // The page (`--bg`), Studio's grey (`--bg-subtle`, the chat's page since 0.3.0) and a card.
  const grounds = (theme: string) => ["bg", "bg-subtle", "surface"].map((name) => rgb(token(theme, name)));

  it("sets warning and danger words on their own 10 % and 20 % grounds at 4.5:1 or more", () => {
    // *Allow all* and *Full access* in the header (`bg-warning/10 text-warning`, under the
    // pointer `bg-warning/20`), and the same pattern elsewhere.
    for (const [theme, decls] of [["light", LIGHT], ["dark", DARK]] as const) {
      for (const name of ["warning", "danger"]) {
        const words = rgb(token(decls, name));
        for (const ground of grounds(decls)) {
          for (const alpha of [0.1, 0.2]) {
            const shown = ratio(words, over(words, alpha, ground));
            expect(shown, `${theme} ${name} on its ${alpha * 100} % ground over ${ground}`).toBeGreaterThanOrEqual(4.5);
          }
        }
      }
    }
  });

  it("draws the focus ring at 3:1 or more against white, the page and the grey, in both themes", () => {
    const alpha = ringAlpha();
    for (const [theme, decls] of [["light", LIGHT], ["dark", DARK]] as const) {
      const focus = rgb(token(decls, "focus"));
      const behind = [...grounds(decls), ...(theme === "light" ? [rgb("#ffffff")] : [])];
      for (const ground of behind) {
        expect(ratio(over(focus, alpha, ground), ground), `${theme} ring over ${ground}`).toBeGreaterThanOrEqual(3);
      }
    }
  });

  it("keeps the dark theme the same whether the system or the person picked it", () => {
    for (const name of ["warning", "danger", "focus", "bg", "bg-subtle", "surface"]) {
      expect(token(DARK_BY_SYSTEM, name), name).toBe(token(DARK, name));
    }
  });

  it("names the ring's colour once, for every focus ring", () => {
    expect(css).toMatch(/--color-focus-ring:\s*var\(--focus-ring\);/);
  });
});

describe("the primary button's focus mark (0.3.0 P1)", () => {
  // `.btn-primary`'s own shadow is unlayered CSS, so it covers FOCUS_RING's ring (a box-shadow
  // in the utilities layer), and FOCUS_RING's `outline-hidden` takes away the page's outline:
  // a primary button showed no focus at all. An unlayered outline beats both.
  it("is an outline in the theme's focus colour, outside the cascade layers", () => {
    const at = css.indexOf(".btn-primary:focus-visible {");
    expect(at).toBeGreaterThanOrEqual(0);
    // Not inside any `@layer` block: every brace opened before it is closed.
    const before = css.slice(0, at);
    expect(before.split("{").length).toBe(before.split("}").length);
    const rule = css.slice(at, css.indexOf("}", at));
    expect(rule).toMatch(/outline:\s*2px solid var\(--focus\);/);
    expect(rule).toMatch(/outline-offset:\s*2px;/);
  });
});
