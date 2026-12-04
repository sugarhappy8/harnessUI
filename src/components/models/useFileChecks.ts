import { useEffect, useMemo, useState } from "react";
import * as ipc from "../../lib/ipc";
import type { FileChecks, RepoView, VariantView } from "../../lib/types";

/** The checks asked for and not answered yet, by repository and commit: one page shown in two
 *  places (its own page and a Compare column) asks once. */
const asking = new Map<string, Promise<FileChecks>>();

function ask(repo: string, commit: string): Promise<FileChecks> {
  const key = `${repo}\n${commit}`;
  let answer = asking.get(key);
  if (!answer) {
    answer = ipc.hubFileChecks(repo, commit).finally(() => asking.delete(key));
    asking.set(key, answer);
  }
  return answer;
}

/** A row the checks may fill: not on this computer, and nothing known of its file yet. */
function waits(v: VariantView): boolean {
  return !v.installed && (v.check ?? null) === null;
}

/**
 * [0.3.0 F7, fix round 1] A repository's page with what the click on Download would find filled
 * in after it shows. The page comes without waiting for its files' first bytes (only what was
 * known without a request), and this asks for the rest once (`hub_file_checks`). While the answer
 * has not come, `checking` is true and the rows it may fill say "Checking…"; a row the answer has
 * no verdict for then says "Not checked yet". A late answer, for a page the person has left or for
 * another commit, is dropped. A page whose rows are all known, or that says the model cannot open,
 * asks nothing.
 */
export function useFileChecks(view: RepoView | null): { view: RepoView | null; checking: boolean } {
  const repo = view?.id ?? null;
  const commit = view?.commit ?? null;
  const needed = view !== null && view.architectureSupported !== false && view.variants.some(waits);
  const [answer, setAnswer] = useState<{ repo: string; commit: string; checks: FileChecks } | null>(null);

  useEffect(() => {
    if (!needed || repo === null || commit === null) return;
    let alive = true;
    ask(repo, commit)
      .then((checks) => alive && setAnswer({ repo, commit, checks }))
      // No answer: no verdict for the rows it would have filled.
      .catch(() => alive && setAnswer({ repo, commit, checks: {} }));
    return () => {
      alive = false;
    };
  }, [needed, repo, commit]);

  const checks = answer && answer.repo === repo && answer.commit === commit ? answer.checks : null;
  const filled = useMemo(() => {
    if (!view || !checks) return view;
    // A row the answer has no verdict for stays as it came: "Not checked yet".
    const found = (v: VariantView) => (waits(v) ? (checks[v.files[0]?.path ?? ""] ?? null) : null);
    return { ...view, variants: view.variants.map((v) => (found(v) ? { ...v, check: found(v) } : v)) };
  }, [view, checks]);
  return needed ? { view: filled, checking: checks === null } : { view, checking: false };
}
