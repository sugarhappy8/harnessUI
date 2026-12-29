import { readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { createElement } from "react";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { SwitchField } from "./components/ui/SwitchField";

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

  it("sets every coloured word at 4.5:1 or more on the shaded walls too: the sidebar, a cut, a chosen row", () => {
    for (const [theme, decls] of [["light", LIGHT], ["dark", DARK]] as const) {
      for (const ground of ["side", "side-near", "wall", "bg-muted", "row-lit", "niche", "pop"]) {
        for (const name of ["fg-muted", "accent", "warning", "danger", "success"]) {
          const words = rgb(token(decls, name));
          const on = rgb(token(decls, ground));
          expect(ratio(words, on), `${theme} --${name} on --${ground}`).toBeGreaterThanOrEqual(4.5);
          expect(ratio(words, over(words, 0.1, on)), `${theme} --${name} on its 10 % ground on --${ground}`).toBeGreaterThanOrEqual(4.5);
        }
      }
    }
  });

  it("draws a pill on a slab so that it is seen, and its words at 4.5:1 or more, also under the pointer", () => {
    for (const [theme, decls] of [["light", LIGHT], ["dark", DARK]] as const) {
      const slab = rgb(token(decls, "surface"));
      const chip = rgb(token(decls, "chip"));
      expect(ratio(chip, slab), `${theme} --chip on --surface`).toBeGreaterThanOrEqual(1.2);
      for (const ground of ["chip", "chip-hover"]) {
        for (const name of ["fg", "fg-muted"]) {
          expect(ratio(rgb(token(decls, name)), rgb(token(decls, ground))), `${theme} --${name} on --${ground}`).toBeGreaterThanOrEqual(4.5);
        }
      }
    }
  });

  it("sets the primary button's words at 4.5:1 or more from its bright end to its dark one", () => {
    for (const [theme, decls] of [["light", LIGHT], ["dark", DARK]] as const) {
      for (const end of ["action-hi", "action-lo"]) {
        expect(ratio(rgb(token(decls, "action-fg")), rgb(token(decls, end))), `${theme} --${end}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("draws a clip's sound and an unlit part at 3:1 or more on the wall", () => {
    for (const [theme, decls] of [["light", LIGHT], ["dark", DARK]] as const) {
      for (const ground of ["bg", "wall", "surface", "pop"]) {
        for (const name of ["wave", "lit-ink"]) {
          expect(ratio(rgb(token(decls, name)), rgb(token(decls, ground))), `${theme} --${name} on --${ground}`).toBeGreaterThanOrEqual(3);
        }
      }
    }
  });

  it("keeps the dark theme the same whether the system or the person picked it", () => {
    // Every colour of it, not only those named below: a token changed in one of the two shows here.
    const all = (decls: string) => Object.fromEntries([...decls.matchAll(/--([\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2]!.replace(/\s+/g, " ")]));
    expect(all(DARK_BY_SYSTEM)).toEqual(all(DARK));
    for (const name of ["warning", "danger", "focus", "bg", "bg-subtle", "surface", "border", "border-strong"]) {
      expect(token(DARK_BY_SYSTEM, name), name).toBe(token(DARK, name));
    }
  });

  it("names the ring's colour once, for every focus ring", () => {
    expect(css).toMatch(/--color-focus-ring:\s*var\(--focus-ring\);/);
  });
});

// [0.5.0 E1.3] The dark theme's rules were #272932 (1.32:1 on the page, 1.19:1 on a card), so a
// card's edge hardly showed. --border and --border-strong are lifted so each shows against every
// ground the app draws on. The grey text (--fg-muted) is pinned at 4.5:1, light and dark, so a
// later colour change keeps it readable.
describe("the dark theme's borders and the grey text (0.5.0 E1.3)", () => {
  const GROUNDS = ["bg", "bg-subtle", "surface"] as const;

  it("dark borders are at least 1.5:1 and strong borders 2:1 on every ground", () => {
    for (const [picked, decls] of [
      ["picked", DARK],
      ["by system", DARK_BY_SYSTEM],
    ] as const) {
      for (const ground of GROUNDS) {
        const on = rgb(token(decls, ground));
        expect(ratio(rgb(token(decls, "border")), on), `${picked}: --border on --${ground}`).toBeGreaterThanOrEqual(1.5);
        expect(ratio(rgb(token(decls, "border-strong")), on), `${picked}: --border-strong on --${ground}`).toBeGreaterThanOrEqual(2);
      }
    }
  });

  it("the grey text is at least 4.5:1 on every ground, light and dark", () => {
    for (const [theme, decls] of [
      ["light", LIGHT],
      ["dark", DARK],
      ["dark by system", DARK_BY_SYSTEM],
    ] as const) {
      const grey = rgb(token(decls, "fg-muted"));
      for (const ground of GROUNDS) {
        expect(ratio(grey, rgb(token(decls, ground))), `${theme}: --fg-muted on --${ground}`).toBeGreaterThanOrEqual(4.5);
      }
    }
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

  // The same holds for every surface of the kit: a button, a field or a card with a shadow of its
  // own would show no focus at all.
  it("is an outline on every surface a control can be, whose own shadow hides the ring", () => {
    const kit = readFileSync(resolve(__dirname, "styles/light.css"), "utf8") + css;
    const rule = /:is\(([^)]*)\):focus-visible,[^{]*\{([^}]*)\}/.exec(kit)!;
    expect(rule[2]).toMatch(/outline:\s*2px solid var\(--focus-ring\);/);
    const marked = rule[1]!.split(",").map((name) => name.trim());
    // Drawn round what holds controls, never a control itself.
    const boxes = ["sill", "side-wall", "dialog-bar", "groove", "said", "composer", "brand-tile", "hf-capsule", "hf-edge", "hf-spot", "hf-label"];
    const withShadow = [...kit.matchAll(/^\.([a-z-]+)(?:,[^{]*)? \{([^}]*)\}/gm)]
      .filter(([, name, body]) => /box-shadow:/.test(body!) && !boxes.includes(name!))
      .map(([, name]) => `.${name}`);
    for (const surface of [".raised", ".slab", ".niche", ".choice-lit", ".row-lit"]) expect(withShadow).toContain(surface);
    const others = withShadow.filter((name) => !marked.includes(name) && name !== ".btn-primary");
    expect(others).toEqual([]);
  });
});

// [0.3.0 VP2 item 15] A switch that is off was a track of --bg-muted on the dialog's white or
// near-black: 1.2:1 in light and 1.1:1 in dark, so in dark the switch all but vanished, and its
// thumb (the dialog's own colour) with it. The off track is filled with --switch-off, 3:1 or more
// against the page, the grey and a dialog (WCAG 1.4.11), and the thumb stands out from it the same.
describe("an off switch (0.3.0 VP2)", () => {
  afterEach(cleanup);
  const grounds = (theme: string) => ["bg", "bg-subtle", "surface"].map((name) => [name, rgb(token(theme, name))] as const);

  it("has a track at 3:1 or more against the page, the grey and a dialog, in both themes", () => {
    for (const [theme, decls] of [["light", LIGHT], ["dark", DARK]] as const) {
      const off = rgb(token(decls, "switch-off"));
      for (const [name, ground] of grounds(decls)) {
        expect(ratio(off, ground), `${theme} off track on --${name}`).toBeGreaterThanOrEqual(3);
      }
    }
  });

  it("keeps the dark one the same whether the system or the person picked it", () => {
    expect(token(DARK_BY_SYSTEM, "switch-off")).toBe(token(DARK, "switch-off"));
    expect(css).toMatch(/--color-switch-off:\s*var\(--switch-off\);/);
  });

  it("is what SwitchField's track is filled with while off, its thumb in the dialog's colour on it", () => {
    render(createElement(SwitchField, { label: "Read replies aloud", checked: false, onChange: () => undefined }));
    const track = screen.getByRole("switch", { name: "Read replies aloud" });
    expect(track.className).toMatch(/(^|\s)bg-switch-off(\s|$)/);
    expect(track.className).not.toMatch(/(^|\s)bg-bg-muted(\s|$)/);
    expect(track.className).toMatch(/data-\[state=checked\]:bg-accent/);
    expect(track.firstElementChild!.className).toMatch(/(^|\s)bg-surface(\s|$)/);
  });
});

// WW2 R2-24: a solid danger button (Stop, Delete, Remove, Make a new key) set white words on
// --danger: 7.2:1 on light's dark red, but 2.8:1 on dark's light red. --danger-fg is the theme's
// own colour for them, as --accent-fg is for the accent; a hover that dimmed or brightened the
// button lowered it further, so the hover only moves the red away from the words.
describe("a solid danger button (WW2 R2-24)", () => {
  const THEMES = [
    ["light", LIGHT],
    ["dark", DARK],
  ] as const;
  /** `--danger-hover`: `color-mix(in srgb, var(--danger) N%, black|white)`. */
  function hover(decls: string): Rgb {
    const mix = /^color-mix\(in srgb, var\(--danger\) (\d+)%, (black|white)\)$/.exec(token(decls, "danger-hover"));
    expect(mix, "--danger-hover mixes --danger with black or white").toBeTruthy();
    const other: Rgb = mix![2] === "black" ? [0, 0, 0] : [1, 1, 1];
    return over(rgb(token(decls, "danger")), Number(mix![1]) / 100, other);
  }

  it("sets its words at 4.5:1 or more, and its icons at 3:1, on the red, also under the pointer", () => {
    for (const [theme, decls] of THEMES) {
      const words = rgb(token(decls, "danger-fg"));
      const red = rgb(token(decls, "danger"));
      expect(ratio(words, red), `${theme} words on --danger`).toBeGreaterThanOrEqual(4.5);
      // Under the pointer it reads no worse than at rest.
      expect(ratio(words, hover(decls)), `${theme} words on --danger-hover`).toBeGreaterThanOrEqual(ratio(words, red));
    }
  });

  it("keeps the dark ones the same whether the system or the person picked it, each named once", () => {
    for (const name of ["danger-fg", "danger-hover"]) {
      expect(token(DARK_BY_SYSTEM, name), name).toBe(token(DARK, name));
      expect(css).toMatch(new RegExp(`--color-${name}:\\s*var\\(--${name}\\);`));
    }
  });

  it("is drawn with them everywhere, never white words or a hover that dims or brightens it", () => {
    const sources: string[] = [];
    const walk = (dir: string) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const path = resolve(dir, entry.name);
        if (entry.isDirectory()) walk(path);
        else if (/\.tsx?$/.test(entry.name) && !/\.test\.tsx?$/.test(entry.name)) sources.push(path);
      }
    };
    walk(__dirname);
    const solid: string[] = [];
    for (const path of sources) {
      readFileSync(path, "utf8")
        .split("\n")
        .forEach((line, i) => {
          // A solid red with words or an icon on it: `bg-danger` itself, not `bg-danger/10`.
          if (!/(^|[\s"'`])bg-danger([\s"'`]|$)/.test(line) || !/(^|\s)text-/.test(line)) return;
          const at = `${path.slice(__dirname.length + 1)}:${i + 1}`;
          solid.push(at);
          expect(line, at).toMatch(/(^|\s)text-danger-fg([\s"'`]|$)/);
          expect(line, at).not.toMatch(/text-white|hover:(brightness|opacity)/);
        });
    }
    // Stop, Delete this chat, Remove, Make a new key, Delete artifact, a model's danger answer,
    // Studio's destructive confirm and the computer-use indicator's Stop.
    expect(solid.length).toBeGreaterThanOrEqual(8);
  });
});

// [0.5.0 E1.1] A dialog the app centres on the page is never taller than the window. At 150% in the
// smallest window the page is 480 x 320: a box that is not as tall as that and has no way to scroll
// ran off the top and the bottom, and its title, its Close and its last button were out of reach.
// One rule for every Radix dialog (they are `fixed`), in the base layer, so a dialog that sets its
// own height (Models, Settings, Shortcuts, a form with its own scroller) wins with its own utility.
describe("a dialog is never taller than the window (0.5.0 E1.1)", () => {
  /** The text inside each `@layer base { ... }` of the file, its braces matched. */
  function baseLayers(): string[] {
    const found: string[] = [];
    for (let at = css.indexOf("@layer base {"); at >= 0; at = css.indexOf("@layer base {", at + 1)) {
      let depth = 0;
      const from = css.indexOf("{", at);
      for (let i = from; i < css.length; i++) {
        if (css[i] === "{") depth += 1;
        if (css[i] === "}" && --depth === 0) {
          found.push(css.slice(from + 1, i));
          break;
        }
      }
    }
    return found;
  }

  it("is a window-sized height for every fixed dialog and alert dialog, in the base layer", () => {
    const rule = /\[role="dialog"\]\.fixed,\s*\[role="alertdialog"\]\.fixed\s*\{([^}]*)\}/.exec(baseLayers().join("\n"));
    expect(rule, 'a rule for [role="dialog"].fixed and [role="alertdialog"].fixed in an @layer base block').toBeTruthy();
    expect(rule![1]).toMatch(/max-height:\s*calc\(100vh - 2rem\);/);
    // The height is all it sets for a dialog that is a column: the scroll is not (below).
    expect(rule![1]).not.toMatch(/overflow/);
  });

  it("scrolls as a whole only a dialog that is not a column: a column has a scroller of its own", () => {
    // A column (`flex`) keeps its header and footer and scrolls its body. Were it a scroll container
    // too, the `sr-only` labels in that body, placed against the dialog and not the scroller, reached
    // past its bottom and made the whole dialog scroll by their distance (the Studio settings panel
    // did, by 178 px: the header slid away, beside the body's own scrollbar).
    const rule = /\[role="dialog"\]\.fixed:not\(\.flex\),\s*\[role="alertdialog"\]\.fixed:not\(\.flex\)\s*\{([^}]*)\}/.exec(
      baseLayers().join("\n"),
    );
    expect(rule, 'a rule for [role="dialog"].fixed:not(.flex) and [role="alertdialog"].fixed:not(.flex) in an @layer base block').toBeTruthy();
    expect(rule![1]).toMatch(/overflow-y:\s*auto;/);
  });

  it("leaves the popovers and the inline approval card alone: only a fixed box is held to the window", () => {
    // Radix's popovers are `role="dialog"` too, and the approval card is an `alertdialog` inside the
    // chat's flow: neither is positioned on the page, so neither carries `fixed`.
    const layers = baseLayers().join("\n");
    expect(layers).not.toMatch(/\[role="dialog"\]\s*\{/);
    expect(layers).not.toMatch(/\[role="alertdialog"\]\s*\{/);
  });
});

// [0.5.0 E1.2] Root text size scales rem values; fixed px font sizes would ignore the setting.
// Nothing in the UI draws text smaller than 0.75rem (12 px at 100%).
describe("no fixed px font sizes (0.5.0 E1.2)", () => {
  it("uses rem instead of px for every font size in src/ and stays at 0.75rem or larger", () => {
    const files: string[] = [];
    const walk = (dir: string) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const p = resolve(dir, entry.name);
        if (entry.isDirectory()) walk(p);
        else if (/\.(tsx?|css)$/.test(entry.name) && !/\.(test|spec)\.tsx?$/.test(entry.name)) files.push(p);
      }
    };
    walk(__dirname);
    const badPx: string[] = [];
    const tooSmall: string[] = [];
    for (const p of files) {
      const rel = p.slice(__dirname.length + 1);
      readFileSync(p, "utf8")
        .split("\n")
        .forEach((line, i) => {
          if (/text-\[\d+(?:\.\d+)?px\]|font-size:\s*\d+(?:\.\d+)?px/.test(line)) {
            badPx.push(`${rel}:${i + 1}: ${line.trim()}`);
          }
          for (const m of line.matchAll(/text-\[(\d+(?:\.\d+)?)rem\]/g)) {
            if (Number(m[1]) < 0.75) tooSmall.push(`${rel}:${i + 1}: ${m[0]}`);
          }
        });
    }
    expect(badPx, "fixed px font sizes").toEqual([]);
    expect(tooSmall, "font sizes smaller than 0.75rem").toEqual([]);
  });

  it("B7: sets success, warning and danger status words on the card's surface at 4.5:1 or more", () => {
    for (const [theme, decls] of [
      ["light", LIGHT],
      ["dark", DARK],
      ["dark by system", DARK_BY_SYSTEM],
    ] as const) {
      const surface = rgb(token(decls, "surface"));
      for (const name of ["success", "warning", "danger"]) {
        expect(ratio(rgb(token(decls, name)), surface), `${theme} --${name} on --surface`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });
});

describe("Hands Free's capsule and ripple", () => {
  it("shows its state in both themes: its colours are tokens, with no rule of its own for the dark ones", () => {
    expect(css).not.toMatch(/(\.dark|data-theme="dark"\])[^{]*\.hf-/);
    const from = css.indexOf("\n.voice-orb {");
    const own = css.slice(from, css.indexOf(".hf-ripple {", from));
    expect(own).toContain('.hf-capsule[class*="hf-capsule--"] {');
    expect(own.replace(/\/\*[\s\S]*?\*\//g, "")).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(/i);
  });

  it("blurs nothing: the window behind is another program's", () => {
    expect(css).not.toMatch(/\.hf-[^{}]*\{[^}]*(backdrop-filter|filter: blur)/);
  });

  it("keeps the ripple on its point under Reduce motion, where the animation that centres it is off", () => {
    const still = css.slice(css.lastIndexOf("  .hf-ripple {"));
    expect(still.slice(0, still.indexOf("}"))).toContain("transform: translate(-50%, -50%);");
  });
});

describe("what a small change costs", () => {
  it("keeps the wall's light out of a layer of its own: all over it would be put together again at every change", () => {
    const light = readFileSync(resolve(__dirname, "styles/light.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    expect(light).not.toMatch(/will-change|translate3d|translateZ|rotate3d|matrix3d|perspective|backface-visibility/);
  });

  it("keeps a new figure in the chat's top bar from laying out the window", () => {
    const chat = readFileSync(resolve(__dirname, "components/ChatView.tsx"), "utf8");
    expect(chat).toMatch(/group\/header h-\[3\.25rem\][^`]*contain-strict/);
  });
});
