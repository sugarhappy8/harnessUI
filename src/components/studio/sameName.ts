import { SAME_NAME } from "../../lib/words";
import { visiblePath } from "../FolderChip";
import { middleCut, unitCount } from "./middleCut";
import type { ModelApart } from "./types";

// What tells two models apart when a list shows them under one name (known item D15, fix round
// 1). A model from a Hugging Face search is named after its repository and the quantisation its
// file's name says (`setup_plan::plan_file`): two files of one repository can get the same name,
// "Qwen-Image-2.1-Uncensored-Omni-Quantized (BF16)". Nothing stored is renamed; the lists that
// show the names (Get models' cards, the model sheet, the downloads lists) each say beside such
// a name what tells the model from the other, from here.
//
// It is the rule a model's page tells its files apart by (the backend's `studio::apart`):
// its format first, else its folder. Two models of one name have one format, which their name
// says already ("(BF16)"), so here the rule starts at the folder: the end of the file's folder in
// its repository, as short as tells them apart ("Top folder" for a file at the top). Files of one
// folder are told apart by their file's name, models of two repositories by their repository.
// A model whose name no other model in the list has says nothing more.

/** One model as a list shows it. */
export interface ShownModel {
  /** The name the list shows. */
  name: string;
  /** Its installed id: a catalog id, `hf:<owner>/<repo>:<path>` for a file from a Hugging Face
   *  search, `local:…` for a file from this computer; for a download, the model's or the LoRA's it
   *  adds (`null` for a chat model's). */
  id: string | null | undefined;
}

export type { ModelApart };

/** Where a model's file is in its repository. */
interface Place {
  repo: string;
  path: string;
}

/** The place an installed id names: a searched file's (`hf:<owner>/<repo>:<path>`); `null` for
 *  a catalog entry, a file from this computer, or no id. */
function placeOf(id: string | null | undefined): Place | null {
  if (!id?.startsWith("hf:")) return null;
  const rest = id.slice(3);
  const at = rest.indexOf(":");
  if (at <= 0 || at === rest.length - 1) return null;
  return { repo: rest.slice(0, at), path: rest.slice(at + 1) };
}

function allDiffer(items: readonly string[]): boolean {
  return new Set(items).size === items.length;
}

/** The end of each path's folder: its last folder, or more of them until no two are the same,
 *  at most the whole folder; empty for a file at the top. As `studio::apart` reads a page's. */
function folderEnds(paths: readonly string[]): string[] {
  const folders = paths.map((path) => path.split("/").slice(0, -1));
  const deepest = Math.max(0, ...folders.map((f) => f.length));
  const ends = (n: number) => folders.map((f) => f.slice(Math.max(0, f.length - n)).join("/"));
  for (let n = 1; n <= deepest; n++) {
    const found = ends(n);
    if (allDiffer(found)) return found;
  }
  return ends(deepest);
}

const fileName = (path: string) => path.split("/").pop() ?? path;

/** What each of `places` (all different, of one name) says. */
function apartOf(places: readonly Place[]): ModelApart[] {
  if (places.length === 1) return places.map((p) => ({ from: p.repo }));
  const repos = places.map((p) => p.repo);
  const oneRepo = new Set(repos).size === 1;
  if (!oneRepo && allDiffer(repos)) return repos.map((from) => ({ from }));
  const folders = folderEnds(places.map((p) => p.path));
  if (oneRepo && allDiffer(folders)) return folders.map((folder) => ({ folder }));
  const files = places.map((p) => fileName(p.path));
  if (oneRepo && allDiffer(files)) return files.map((file) => ({ file }));
  // No one thing tells them apart: where each is, in full.
  return places.map((p) => ({ from: `${p.repo}/${p.path}` }));
}

/**
 * For each of `models`, in order: what tells it from another model of the list shown under its
 * name, or `null` when no other has that name. One model listed twice (a download made again) is
 * one model. A model with no place in a Hugging Face repository (a file from this computer) says
 * nothing; another of its name that has one says its repository.
 */
export function modelsApart(models: readonly ShownModel[]): (ModelApart | null)[] {
  const out: (ModelApart | null)[] = models.map(() => null);
  const byName = new Map<string, number[]>();
  models.forEach((m, i) => byName.set(m.name, [...(byName.get(m.name) ?? []), i]));
  for (const group of byName.values()) {
    // The models of the name, each once, by id.
    const byId = new Map<string, number[]>();
    group.forEach((i) => {
      const key = models[i]?.id ?? `#${i}`;
      byId.set(key, [...(byId.get(key) ?? []), i]);
    });
    if (byId.size < 2) continue;
    const placed = [...byId].flatMap(([id, at]) => {
      const place = placeOf(id);
      return place ? [{ place, at }] : [];
    });
    const apart = apartOf(placed.map((p) => p.place));
    placed.forEach((p, k) => p.at.forEach((i) => (out[i] = apart[k] ?? null)));
  }
  return out;
}

/** What tells each installed model whose name another has from it, by its id: one answer for
 *  every list of installed models, whichever of them it shows. Task M1: the backend finds it
 *  over every installed model (`InstalledLocal.apart`, by the rule above), files from this
 *  computer too, by their folders on it. */
export function installedApart(installed: readonly { id: string; apart: ModelApart | null }[]): Map<string, ModelApart> {
  const out = new Map<string, ModelApart>();
  for (const m of installed) if (m.apart) out.set(m.id, m.apart);
  return out;
}

/** Task M1: what each listed download says: what tells it from another download of the list
 *  shown under its name (`modelsApart`), else what tells the installed model it adds to from
 *  another installed model of its name (`installed`, from `installedApart`): a file from this
 *  computer, whose download fetches its extra files, has no place the list could read. */
export function downloadsApart(models: readonly ShownModel[], installed: ReadonlyMap<string, ModelApart>): (ModelApart | null)[] {
  return modelsApart(models).map((said, i) => said ?? installed.get(models[i]?.id ?? "") ?? null);
}

/** The words before what a kind of `ModelApart` names ("Folder: "), and what it names. */
function parts(apart: ModelApart): [kind: "folder" | "file" | "from", text: string] {
  if ("folder" in apart) return ["folder", apart.folder];
  if ("file" in apart) return ["file", apart.file];
  return ["from", apart.from];
}

/** `apart` in words, with `text` (what it names, as shown) in place of its own. */
function wordsWith(apart: ModelApart, text: string): string {
  const [kind] = parts(apart);
  if (kind === "folder") return text === "" ? SAME_NAME.topFolder : SAME_NAME.folder(text);
  return SAME_NAME[kind](text);
}

/** What tells a model apart, in words, whole: "Folder: fp8", "Top folder", "File: x.gguf",
 *  "From someone/repo". */
export function apartWords(apart: ModelApart): string {
  return wordsWith(apart, visiblePath(parts(apart)[1]));
}

/** `aparts` in words on lines with `room` characters for them: what each names cut in its middle
 *  where it is too long, the names of one kind cut together so that they still differ
 *  (`middleCut`); "Folder: " and the like are never cut. */
export function cutApart(aparts: readonly (ModelApart | null)[], room: number): (string | null)[] {
  const out: (string | null)[] = aparts.map(() => null);
  for (const kind of ["folder", "file", "from"] as const) {
    const of = aparts.flatMap((a, i) => (a && parts(a)[0] === kind ? [{ a, i }] : []));
    if (of.length === 0) continue;
    const cut = middleCut(
      of.map(({ a }) => visiblePath(parts(a)[1])),
      Math.max(1, room - unitCount(SAME_NAME[kind](""))),
    );
    of.forEach(({ a, i }, k) => (out[i] = wordsWith(a, cut[k] ?? "")));
  }
  return out;
}
