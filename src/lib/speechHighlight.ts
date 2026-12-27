// Locates the sentence currently being read aloud inside a message's rendered DOM so it can be
// painted with the CSS Custom Highlight API (`::highlight(read-aloud)`) without mutating React's DOM (0.7.0 C11).

const HIGHLIGHT_NAME = "read-aloud";

interface TextRun {
  node: Text;
  start: number;
  end: number;
}

/** Normalizes whitespace to single spaces while building a mapping back to original DOM offsets. */
function collectNormalized(root: HTMLElement): { norm: string; runs: TextRun[]; map: { node: Text; offset: number }[] } {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const runs: TextRun[] = [];
  const map: { node: Text; offset: number }[] = [];
  let norm = "";
  let lastWasSpace = true;

  let current = walker.nextNode();
  while (current !== null) {
    const textNode = current as Text;
    const raw = textNode.data;
    const runStart = norm.length;
    for (let i = 0; i < raw.length; i += 1) {
      const ch = raw[i] ?? "";
      if (/\s/.test(ch)) {
        if (!lastWasSpace) {
          norm += " ";
          map.push({ node: textNode, offset: i });
          lastWasSpace = true;
        }
      } else {
        norm += ch;
        map.push({ node: textNode, offset: i });
        lastWasSpace = false;
      }
    }
    runs.push({ node: textNode, start: runStart, end: norm.length });
    current = walker.nextNode();
  }
  return { norm: norm.trimEnd(), runs, map };
}

/** `s` in lower case, a character for each of its own, so a place found in it is that place in `s`
 *  (the Turkish capital "İ" is the one letter whose lower case is longer: "i" and a dot above). */
function foldCase(s: string): string {
  return s.replace(/\u0130/g, "i").toLowerCase();
}

/** Finds the DOM `Range` matching `sentence` inside `root` (case-insensitive, whitespace-normalized). */
export function findSentenceRange(root: HTMLElement, sentence: string): Range | null {
  const needle = sentence.trim().replace(/\s+/g, " ");
  if (!needle) return null;
  const { norm, map } = collectNormalized(root);
  const idx = foldCase(norm).indexOf(foldCase(needle));
  if (idx < 0) return null;
  const endIdx = idx + needle.length - 1;
  const startPos = map[idx];
  const endPos = map[endIdx];
  if (!startPos || !endPos) return null;
  const range = document.createRange();
  range.setStart(startPos.node, startPos.offset);
  range.setEnd(endPos.node, Math.min(endPos.node.data.length, endPos.offset + 1));
  return range;
}

/** Paints or clears the `read-aloud` CSS Custom Highlight when supported by the browser/webview. */
export function applyReadAloudHighlight(range: Range | null): void {
  const cssAny = typeof CSS !== "undefined" ? (CSS as unknown as { highlights?: Map<string, unknown> }) : undefined;
  const HighlightCtor = typeof globalThis !== "undefined" ? (globalThis as unknown as { Highlight?: new (...ranges: Range[]) => unknown }).Highlight : undefined;
  if (!cssAny?.highlights) return;
  if (range === null || !HighlightCtor) {
    cssAny.highlights.delete(HIGHLIGHT_NAME);
    return;
  }
  cssAny.highlights.set(HIGHLIGHT_NAME, new HighlightCtor(range));
}
