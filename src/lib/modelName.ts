import type { ModelOption } from "./types";

/** The file name at the end of a path, either separator. */
function fileOf(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

/** The catalog name of the listed option `o`, only when no other listed file has the same name
 *  (two copies of one catalog model must stay tellable apart by their file or folder). */
function uniqueFriendly(o: ModelOption, options: ModelOption[]): string | null {
  if (!o.friendlyName) return null;
  const same = options.filter((p) => p.source === o.source && p.friendlyName === o.friendlyName);
  return same.length === 1 ? o.friendlyName : null;
}

/**
 * [0.4.0] What to call the model on this computer at `path`: its catalog name when the list gives
 * one that no other listed file shares, else its file name. `title` is the file name, the
 * tooltip (callers put invisible characters as codes with `visiblePath`). Null when there is
 * nothing to name.
 */
export function localModelName(
  path: string | null,
  fallbackFile: string | null,
  options: ModelOption[],
): { text: string; title: string } | null {
  if (!path && !fallbackFile) return null;
  const listed = path ? options.find((o) => o.ref === "local:" + path) : undefined;
  const file = listed?.label ?? fallbackFile ?? fileOf(path ?? "");
  const friendly = listed ? uniqueFriendly(listed, options) : null;
  return { text: friendly ?? file, title: file };
}

/** The same for a model ref as the picker and the chat hold it ("local:<path>", an endpoint's or
 *  a provider's). Only a local ref gets a catalog name; others are as listed, else their id. */
export function modelRefName(ref: string | null, options: ModelOption[]): { text: string; title: string } | null {
  if (!ref) return null;
  if (ref.startsWith("local:")) return localModelName(ref.slice(6), null, options);
  const listed = options.find((o) => o.ref === ref);
  if (listed) return { text: listed.label, title: listed.label };
  const id = /^remote:\d+:(.+)$/.exec(ref)?.[1];
  return id ? { text: id, title: id } : { text: ref, title: ref };
}

/** The loaded model's name as the header shows it: its catalog name, else the runtime's file name. */
export function runtimeModelText(
  runtime: { modelPath: string | null; modelName: string | null } | null,
  options: ModelOption[],
): string {
  return localModelName(runtime?.modelPath ?? null, runtime?.modelName ?? null, options)?.text ?? "Local model";
}
