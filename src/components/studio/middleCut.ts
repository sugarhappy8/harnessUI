// Names on one line with too little room for them, cut in the MIDDLE (known item D15, fix round
// 1). A model's page showed three main files as `qwen-ima…`: their names differ only at the
// end, and a line cut at its end keeps the part they share. Cut in the middle, a name keeps its
// start and its end, its extension whole.
//
// The names of one list are cut together, so that each still shows what tells it from the
// others. The room goes to the word where a name differs from the one most like it: in its
// start (`model-fp16….safetensors`), at its end (`q…FP8-comfy.safetensors`) or, where neither
// has room, between its start and its extension (`q…INT8-Con….safetensors`). Two names that
// differ never come out the same.
//
// A cut works on the string as it is displayed, and never lands inside a character a person
// sees as one: a letter with its combining marks, a character of two UTF-16 units, a flag, or
// a code `visiblePath` wrote for an invisible character (`\u{202E}`).

/** How wide a text is, in the unit its room is given in. */
export type Width = (text: string) => number;

const ELLIPSIS = "…";

/** A code `visiblePath` wrote for an invisible character. */
const CODE = /\\u\{[0-9A-Fa-f]{1,6}\}/g;

/** Splits text into the characters a person sees; `null` in a webview that cannot (an old
 *  one, without `Intl.Segmenter`). */
const SEGMENTER = typeof Intl.Segmenter === "function" ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : null;

/** A letter with its combining marks: what such a webview's text is split into. */
const LETTER = /\P{M}\p{M}*|\p{M}+/gu;

/** An extension: a dot and a few letters or digits, at the end. */
const EXTENSION = /\.[A-Za-z0-9]{1,12}$/;

/** Part of a word: a letter, a digit or an underscore (`Q4_K_M` is one word). */
const WORD = /^[\p{L}\p{N}_]/u;

/** How far a word is looked for around a place, in characters. */
const WORD_REACH = 12;

function graphemes(text: string): string[] {
  if (text === "") return [];
  if (!SEGMENTER) return text.match(LETTER) ?? [];
  return Array.from(SEGMENTER.segment(text), (s) => s.segment);
}

/** The characters of `text` as a person sees them, in order: what a cut never divides. */
export function units(text: string): string[] {
  const out: string[] = [];
  let at = 0;
  for (const code of text.matchAll(CODE)) {
    out.push(...graphemes(text.slice(at, code.index)), code[0]);
    at = code.index + code[0].length;
  }
  out.push(...graphemes(text.slice(at)));
  return out;
}

/** One for each character a person sees: the width of a text where nothing can be measured. */
export const unitCount: Width = (text) => units(text).length;

/** A name as it is cut. */
interface Name {
  text: string;
  units: string[];
  /** How many of its last characters are its extension; 0 for none. */
  extension: number;
}

function nameOf(text: string): Name {
  const all = units(text);
  // An extension is plain letters and digits, one character each; a name that is nothing else
  // (`.gitignore`) has none to keep.
  const found = EXTENSION.exec(text)?.[0].length ?? 0;
  return { text, units: all, extension: found < all.length ? found : 0 };
}

/** How many characters two names start with alike. */
function sharedStart(a: readonly string[], b: readonly string[]): number {
  let n = 0;
  while (n < a.length && n < b.length && a[n] === b[n]) n++;
  return n;
}

/** Where `name` first differs from the name of `others` most like it from the start: the
 *  character that tells it from that one. `null` with no other name to tell it from (a name
 *  that is the same, or an empty one, is none). */
function differsAt(name: Name, others: readonly Name[]): number | null {
  let at: number | null = null;
  for (const other of others) {
    if (other.text === name.text || other.units.length === 0) continue;
    at = Math.max(at ?? 0, sharedStart(name.units, other.units));
  }
  // A name another one starts with differs from it by ending: at its last character.
  return at === null ? null : Math.max(0, Math.min(at, name.units.length - 1));
}

/** The word around place `at` of `all`, as `[from, to)`: the letters, digits and underscores
 *  that run together there. Only the character itself when the word runs further than
 *  [`WORD_REACH`] either way, or `at` is no part of a word. */
function wordAround(all: readonly string[], at: number): [number, number] {
  const inWord = (i: number) => WORD.test(all[i] ?? "");
  if (!inWord(at)) return [at, at + 1];
  let from = at;
  while (from > 0 && inWord(from - 1)) from--;
  let to = at + 1;
  while (to < all.length && inWord(to)) to++;
  return at - from > WORD_REACH || to - at > WORD_REACH ? [at, at + 1] : [from, to];
}

/** The largest whole number from `low` to `high` that `fits`, which every smaller one then does
 *  too; `low - 1` when none does. */
function largest(low: number, high: number, fits: (n: number) => boolean): number {
  let best = low - 1;
  let [from, to] = [low, high];
  while (from <= to) {
    const mid = (from + to) >> 1;
    if (fits(mid)) {
      best = mid;
      from = mid + 1;
    } else {
      to = mid - 1;
    }
  }
  return best;
}

/** `name` cut to fit `room`, showing the words at the places `differs` (none: a name with no
 *  other to be told from). */
function cut(name: Name, differs: readonly number[], room: number, width: Width): string {
  const { units: all, extension } = name;
  const n = all.length;
  const part = (from: number, to: number) => all.slice(from, to).join("");
  const fits = (text: string) => width(text) <= room;
  if (n < 3 || fits(name.text)) return name.text;

  // The start and the end, the end the longer (a file's name says what it is at its end) and
  // never shorter than the extension.
  const endOf = (shown: number) => Math.min(shown - 1, Math.max(Math.round(shown * 0.6), extension));
  const ends = (shown: number) => {
    const end = endOf(shown);
    return part(0, shown - end) + ELLIPSIS + part(n - end, n);
  };
  const least = Math.min(n - 1, Math.max(extension, 1) + 1);
  const shown = Math.max(least, largest(least, n - 1, (k) => fits(ends(k))));
  const words = differs.map((at) => wordAround(all, at));
  const end = endOf(shown);
  // Enough when each word that tells it apart is whole in the start or in the end.
  if (words.every(([from, to]) => to <= shown - end || from >= n - end)) return ends(shown);

  // Else a start as long as shows those words whole, then the end; or the start, then all of
  // it from the first of those words on. The one that takes less of the room first.
  const first = Math.min(...words.map(([from]) => from));
  const last = Math.max(...words.map(([, to]) => to));
  const rest = part(first, n);
  const leastEnd = Math.max(extension, 1);
  const wordsInStart = () => {
    const most = n - last - 1;
    const kept = most < leastEnd ? 0 : largest(leastEnd, most, (k) => fits(part(0, last) + ELLIPSIS + part(n - k, n)));
    return kept < leastEnd ? null : part(0, last) + ELLIPSIS + part(n - kept, n);
  };
  const wordsInEnd = () => {
    const start = largest(1, first - 1, (k) => fits(part(0, k) + ELLIPSIS + rest));
    return start < 1 ? null : part(0, start) + ELLIPSIS + rest;
  };
  const either = last + leastEnd <= n - first + 1 ? (wordsInStart() ?? wordsInEnd()) : (wordsInEnd() ?? wordsInStart());
  if (either !== null) return either;
  // Without the start where only that has room.
  if (first > 0 && fits(ELLIPSIS + rest)) return ELLIPSIS + rest;

  // Else the start, as much from that word on as there is room for, and the extension.
  const start = first > 1 ? part(0, 1) + ELLIPSIS : part(0, first);
  const tail = ELLIPSIS + part(n - extension, n);
  const most = n - extension - first - 1;
  if (most < 1) return ends(shown);
  const middle = Math.max(1, largest(1, most, (k) => fits(start + part(first, first + k) + tail)));
  return start + part(first, first + middle) + tail;
}

/**
 * `names` as one list shows them, each on a line with `room` for it, in order. A name with
 * room for it is as it is. A longer one is cut in its middle: it keeps its start, its end and
 * its extension, and the room goes to the part that tells it from the other names. Names that
 * differ never come out the same; names that are the same always do. `width` says how wide a
 * text is in the unit `room` is in (by default one for each character).
 *
 * A name is shown wider than `room` only where nothing else can be done: with no room even for
 * its start and its extension, or for what tells it from two other names at once (it is then
 * shown whole).
 */
export function middleCut(names: readonly string[], room: number, width: Width = unitCount): string[] {
  const all = names.map(nameOf);
  const seen = new Map<string, number>();
  const measure: Width = (text) => {
    let wide = seen.get(text);
    if (wide === undefined) seen.set(text, (wide = width(text)));
    return wide;
  };
  // Where each name has to show that it differs: first from the name most like it.
  const shows = all.map((name) => new Set([differsAt(name, all)].flatMap((at) => at ?? [])));
  const out = all.map((name, i) => cut(name, [...(shows[i] ?? [])], room, measure));
  /** The names that differ and came out the same, by what they came out as. */
  const clashes = () => {
    const by = new Map<string, number[]>();
    out.forEach((shown, i) => by.set(shown, [...(by.get(shown) ?? []), i]));
    return [...by.values()].filter((same) => new Set(same.map((i) => all[i]?.text)).size > 1);
  };
  // Two names that came out the same differ where neither showed it: each is cut again to
  // show that too, until none comes out as another does or there is nothing more to show.
  for (let more = true; more; ) {
    more = false;
    for (const same of clashes()) {
      const among = same.flatMap((i) => all[i] ?? []);
      for (const i of same) {
        const name = all[i];
        const places = shows[i];
        if (!name || !places) continue;
        const at = differsAt(name, among);
        if (at === null || places.has(at)) continue;
        places.add(at);
        out[i] = cut(name, [...places], room, measure);
        more = true;
      }
    }
  }
  for (const same of clashes()) for (const i of same) out[i] = all[i]?.text ?? "";
  return out;
}
