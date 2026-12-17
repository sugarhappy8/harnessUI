import { readdirSync, readFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * [0.8.0 B16.8] Keeps the shared controls and tooltips in place:
 * - No native `<select>`, `<input type="checkbox">`, or `<input type="radio">` in app code
 *   outside tests (use `SelectField`, `CheckboxField`, `SwitchField`, or `RadioField`).
 * - No plain DOM `title=` outside Studio and Voice except an iframe title or a line marked
 *   `// title: shows the whole cut-off name` (use `Tip` for hover and keyboard-focus hints).
 */
const SRC_ROOT = resolve(import.meta.dirname, "../..");

/** Files waiting for follow-up migration. Kept empty once every screen uses the shared controls. */
const WAITING: string[] = [];

const CUT_OFF_MARK = "// title: shows the whole cut-off name";

function walkTsx(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      walkTsx(full, out);
    } else if (entry.name.endsWith(".tsx") && !entry.name.endsWith(".test.tsx") && !entry.name.endsWith(".spec.tsx")) {
      out.push(full);
    }
  }
  return out;
}

function lineNumberAt(text: string, index: number): number {
  let line = 1;
  for (let i = 0; i < index; i++) {
    if (text.charCodeAt(i) === 10) line++;
  }
  return line;
}

function lineTextAt(text: string, index: number): string {
  const start = text.lastIndexOf("\n", index) + 1;
  const end = text.indexOf("\n", index);
  return text.slice(start, end === -1 ? text.length : end);
}

/**
 * Finds JSX opening tags on HTML elements (`<button`, `<span`, …) or dotted Radix primitives
 * (`<Dialog.Description`, `<Tooltip.Trigger`, …) that carry a `title=` attribute without the
 * cut-off name comment. Skips `<iframe` (which requires a native `title` for accessibility)
 * and plain React component props (`<ConfirmDialog title=…>`, `<Badge title=…>`, etc.).
 */
function findPlainDomTitles(source: string): { line: number; tag: string }[] {
  const hits: { line: number; tag: string }[] = [];
  const len = source.length;
  let i = 0;

  while (i < len) {
    const ch = source[i]!;
    // Skip line comments
    if (ch === "/" && source[i + 1] === "/") {
      const nl = source.indexOf("\n", i + 2);
      i = nl === -1 ? len : nl + 1;
      continue;
    }
    // Skip block comments
    if (ch === "/" && source[i + 1] === "*") {
      const close = source.indexOf("*/", i + 2);
      i = close === -1 ? len : close + 2;
      continue;
    }
    // Skip string literals outside tags
    if (ch === '"' || ch === "'" || ch === "`") {
      const q = ch;
      i++;
      while (i < len && source[i] !== q) {
        if (source[i] === "\\") i++;
        i++;
      }
      i++;
      continue;
    }

    if (ch === "<") {
      // Match `<tagName` followed by whitespace, `/` or `>`
      const m = /^<([a-z][a-z0-9-]*|[A-Z][A-Za-z0-9_]*\.[A-Za-z0-9_.]+)(?=[\s/>])/.exec(source.slice(i));
      if (m) {
        const tag = m[1]!;
        let j = i + m[0].length;
        let braceDepth = 0;
        let quote: string | null = null;
        // Walk until the closing `>` of the opening tag at braceDepth === 0
        while (j < len) {
          const c = source[j]!;
          if (quote) {
            if (c === "\\") {
              j += 2;
              continue;
            }
            if (c === quote) quote = null;
            j++;
            continue;
          }
          if (c === "/" && source[j + 1] === "/") {
            const nl = source.indexOf("\n", j + 2);
            j = nl === -1 ? len : nl + 1;
            continue;
          }
          if (c === "/" && source[j + 1] === "*") {
            const close = source.indexOf("*/", j + 2);
            j = close === -1 ? len : close + 2;
            continue;
          }
          if (c === '"' || c === "'" || c === "`") {
            quote = c;
            j++;
            continue;
          }
          if (c === "{") {
            braceDepth++;
            j++;
            continue;
          }
          if (c === "}") {
            if (braceDepth > 0) braceDepth--;
            j++;
            continue;
          }
          if (braceDepth === 0 && c === ">") {
            break;
          }
          // Inspect top-level attribute names inside the opening tag
          if (
            braceDepth === 0 &&
            tag !== "iframe" &&
            c === "t" &&
            source.slice(j, j + 5) === "title" &&
            (j === 0 || /[\s]/.test(source[j - 1]!)) &&
            /^\s*=/.test(source.slice(j + 5))
          ) {
            const lineText = lineTextAt(source, j);
            if (!lineText.includes(CUT_OFF_MARK)) {
              hits.push({ line: lineNumberAt(source, j), tag });
            }
          }
          j++;
        }
        i = j + 1;
        continue;
      }
    }
    i++;
  }
  return hits;
}

describe("shared controls guard", () => {
  const files = walkTsx(SRC_ROOT);

  it("no system drop-down, checkbox or radio outside tests", () => {
    const violations: string[] = [];
    for (const file of files) {
      const rel = relative(SRC_ROOT, file).replace(/\\/g, "/");
      if (WAITING.includes(rel)) continue;
      const text = readFileSync(file, "utf8");
      const patterns: [string, RegExp][] = [
        ["<select>", /<select(?=[\s/>])/g],
        ['type="checkbox"', /\btype\s*=\s*(?:["']checkbox["']|\{\s*["']checkbox["']\s*\})/g],
        ['type="radio"', /\btype\s*=\s*(?:["']radio["']|\{\s*["']radio["']\s*\})/g],
      ];
      for (const [kind, re] of patterns) {
        for (const match of text.matchAll(re)) {
          violations.push(`${rel}:${lineNumberAt(text, match.index ?? 0)} (${kind})`);
        }
      }
    }
    expect(violations).toEqual([]);
  });

  it("no plain title outside Studio and Voice except a marked cut-off name", () => {
    const violations: string[] = [];
    for (const file of files) {
      const rel = relative(SRC_ROOT, file).replace(/\\/g, "/");
      if (rel.startsWith("components/studio/") || rel.startsWith("components/voice/")) continue;
      if (WAITING.includes(rel)) continue;
      const text = readFileSync(file, "utf8");
      for (const hit of findPlainDomTitles(text)) {
        violations.push(`${rel}:${hit.line} (<${hit.tag} title=…>)`);
      }
    }
    expect(violations).toEqual([]);
  });

  it("keeps the waiting list short", () => {
    expect(WAITING.length).toBeLessThanOrEqual(10);
  });
});
