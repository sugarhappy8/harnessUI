// [0.6.5 C5.2/C5.3b] Blank parsing and filling for saved prompts; mirrors
// `src-tauri/src/saved_prompts.rs` and shares `blanks-cases.json`.

export const MAX_BLANKS = 5;
export const MAX_BLANK_NAME_LEN = 30;

export type BlankError = "badBrace" | "tooManyBlanks";

export type ParseBlanksResult =
  | { ok: true; blanks: string[] }
  | { ok: false; error: BlankError };

function isBlankNameChar(ch: string): boolean {
  // The same characters as Rust's `char::is_alphanumeric`: vowel signs count as letters.
  return ch === " " || /[\p{Alphabetic}\p{N}]/u.test(ch);
}

/** Extracts distinct `{name}` blanks in order of first appearance, rejecting bad `{` and > 5 blanks. */
export function parseBlanks(text: string): ParseBlanksResult {
  const chars = [...text];
  const blanks: string[] = [];
  const seen = new Set<string>();
  let i = 0;
  while (i < chars.length) {
    const ch = chars[i];
    if (ch === "{") {
      if (chars[i + 1] === "{") {
        i += 2;
        continue;
      }
      let end = i + 1;
      while (end < chars.length && chars[end] !== "}") {
        end += 1;
      }
      if (end >= chars.length) {
        return { ok: false, error: "badBrace" };
      }
      const slice = chars.slice(i + 1, end);
      const name = slice.join("");
      if (
        slice.length === 0 ||
        slice.length > MAX_BLANK_NAME_LEN ||
        name.trim().length === 0 ||
        !slice.every(isBlankNameChar)
      ) {
        return { ok: false, error: "badBrace" };
      }
      if (!seen.has(name)) {
        seen.add(name);
        blanks.push(name);
        if (blanks.length > MAX_BLANKS) {
          return { ok: false, error: "tooManyBlanks" };
        }
      }
      i = end + 1;
      continue;
    }
    if (ch === "}" && chars[i + 1] === "}") {
      i += 2;
      continue;
    }
    i += 1;
  }
  return { ok: true, blanks };
}

/** Replaces `{name}` with `values[name]` and turns `{{` / `}}` into literal `{` / `}`. */
export function fillBlanks(text: string, values: Record<string, string>): string {
  const chars = [...text];
  let out = "";
  let i = 0;
  while (i < chars.length) {
    const ch = chars[i];
    if (ch === "{") {
      if (chars[i + 1] === "{") {
        out += "{";
        i += 2;
        continue;
      }
      let end = i + 1;
      while (end < chars.length && chars[end] !== "}") {
        end += 1;
      }
      if (end < chars.length) {
        const slice = chars.slice(i + 1, end);
        const name = slice.join("");
        if (
          slice.length > 0 &&
          slice.length <= MAX_BLANK_NAME_LEN &&
          name.trim().length > 0 &&
          slice.every(isBlankNameChar)
        ) {
          out += values[name] ?? "";
          i = end + 1;
          continue;
        }
      }
      out += ch;
      i += 1;
      continue;
    }
    if (ch === "}" && chars[i + 1] === "}") {
      out += "}";
      i += 2;
      continue;
    }
    out += ch;
    i += 1;
  }
  return out;
}
