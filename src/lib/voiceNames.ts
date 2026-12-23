// Friendly display names for Kokoro built-in voice IDs (0.7.0 C11).
// Kokoro voice IDs use a two-letter prefix `<lang><sex>_<name>`, e.g. `af_heart` -> `Heart · US English, female`.

const LANG_PREFIX: Record<string, string> = {
  a: "US English",
  b: "UK English",
  e: "Spanish",
  f: "French",
  h: "Hindi",
  i: "Italian",
  j: "Japanese",
  p: "Portuguese",
  z: "Mandarin",
};

const SEX_PREFIX: Record<string, string> = {
  f: "female",
  m: "male",
};

/** Turns a Kokoro built-in voice id (like `af_heart` or `bm_george`) into `<Name> · <language>, <sex>`.
 *  Returns `null` if `id` does not match Kokoro's `<lang><sex>_<name>` pattern. */
export function kokoroVoiceName(id: string): string | null {
  const match = /^([a-z])([fm])_([a-z0-9_]+)$/i.exec(id.trim());
  if (!match) return null;
  const langKey = match[1]?.toLowerCase() ?? "";
  const sexKey = match[2]?.toLowerCase() ?? "";
  const rawName = match[3] ?? "";
  const lang = LANG_PREFIX[langKey];
  const sex = SEX_PREFIX[sexKey];
  if (!lang || !sex || !rawName) return null;
  const pretty = rawName
    .split("_")
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1).toLowerCase())
    .join(" ");
  if (!pretty) return null;
  return `${pretty} · ${lang}, ${sex}`;
}
