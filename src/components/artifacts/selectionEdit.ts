// [0.6.0 C16] Pure message builder and recent-language storage for editing a selected part
// of an artifact from its source view.
import { ARTIFACT_EDIT } from "../../lib/words";
import type { TextRange } from "./SourceEditor";

/** Selections longer than this show a notice instead of sending. */
export const MAX_SELECTION_CHARS = 20_000;
/** At most this many recent translation languages are remembered in local storage. */
export const MAX_RECENT_LANGUAGES = 5;
/** Each remembered language name is cut to this many characters. */
export const MAX_LANGUAGE_CHARS = 40;
export const RECENT_LANGUAGES_KEY = "harnessui:artifact-translate-languages";

export type SelectionAction =
  | { kind: "custom"; instruction: string }
  | { kind: "shorter" }
  | { kind: "simpler" }
  | { kind: "fixMistakes" }
  | { kind: "translate"; language: string };

/** A backtick fence strictly longer than any run of backticks inside `text` (at least 3). */
export function backtickFence(text: string): string {
  let longest = 0;
  let run = 0;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === "`") {
      run += 1;
      if (run > longest) longest = run;
    } else {
      run = 0;
    }
  }
  return "`".repeat(Math.max(3, longest + 1));
}

function actionInstruction(action: SelectionAction): string {
  switch (action.kind) {
    case "custom":
      return action.instruction.trim();
    case "shorter":
      return ARTIFACT_EDIT.message.instruction.shorter;
    case "simpler":
      return ARTIFACT_EDIT.message.instruction.simpler;
    case "fixMistakes":
      return ARTIFACT_EDIT.message.instruction.fixMistakes;
    case "translate":
      return ARTIFACT_EDIT.message.instruction.translate(action.language.trim().slice(0, MAX_LANGUAGE_CHARS));
  }
}

/** Where `offset` of the text box's text is in `source`. The box writes every line ending as one
 *  `\n`, so in a text with Windows line endings its offsets fall behind by one for each line. */
function offsetInSource(source: string, offset: number): number {
  let at = 0;
  for (let seen = 0; seen < offset && at < source.length; seen++) {
    at += source[at] === "\r" && source[at + 1] === "\n" ? 2 : 1;
  }
  return at;
}

/**
 * Builds the chat message asking the model to edit only the selected range of `artifact`
 * (`range` as the text box that shows `source` counts it).
 * Quotes the text in a fence longer than any run of backticks inside it; when the selected
 * text appears more than once in `source`, adds the 1-based starting line and asks the model
 * to include surrounding context in `old_text` (because `update_artifact` refuses ambiguous
 * matches).
 */
export function selectionEditMessage(
  artifact: { id: number; title: string },
  source: string,
  range: TextRange,
  action: SelectionAction,
): string {
  const start = offsetInSource(source, range.start);
  const selected = source.slice(start, offsetInSource(source, range.end));
  const first = source.indexOf(selected);
  const notUnique = selected.length > 0 && first !== -1 && source.indexOf(selected, first + 1) !== -1;
  const fence = backtickFence(selected);
  const lines: string[] = [ARTIFACT_EDIT.message.header(artifact.title, artifact.id)];
  if (notUnique) {
    const startLine = source.slice(0, start).split("\n").length;
    lines.push(ARTIFACT_EDIT.message.lineNotUnique(startLine));
  }
  lines.push(`${fence}\n${selected}\n${fence}`);
  lines.push(actionInstruction(action));
  lines.push(ARTIFACT_EDIT.message.useUpdateArtifact);
  return lines.join("\n\n");
}

function cleanLanguage(raw: string): string {
  return raw.trim().slice(0, MAX_LANGUAGE_CHARS);
}

/** Reads the last 5 translation languages remembered in webview local storage. */
export function loadRecentLanguages(): string[] {
  try {
    const raw = window.localStorage.getItem(RECENT_LANGUAGES_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const seen = new Set<string>();
    const out: string[] = [];
    for (const entry of parsed) {
      if (typeof entry !== "string") continue;
      const clean = cleanLanguage(entry);
      if (!clean) continue;
      const key = clean.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(clean);
      if (out.length >= MAX_RECENT_LANGUAGES) break;
    }
    return out;
  } catch {
    return [];
  }
}

/** Remembers `language` at the front of the list (capped at 5 entries of at most 40 chars). */
export function rememberLanguage(language: string): string[] {
  const clean = cleanLanguage(language);
  const existing = loadRecentLanguages();
  if (!clean) return existing;
  const next = [clean, ...existing.filter((x) => x.toLowerCase() !== clean.toLowerCase())].slice(
    0,
    MAX_RECENT_LANGUAGES,
  );
  try {
    window.localStorage.setItem(RECENT_LANGUAGES_KEY, JSON.stringify(next));
  } catch {
    // Storage unavailable; return the in-memory list anyway.
  }
  return next;
}
