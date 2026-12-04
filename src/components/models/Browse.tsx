import { useCallback, useEffect, useRef, useState } from "react";
import { Lock, Search } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo, HubSort, RepoSummary, RepoView } from "../../lib/types";
import { licenseWords } from "../../lib/abilities";
import { formatCount } from "../../lib/format";
import { toErrorInfo } from "../../store/app";
import { COMPARE_FULL, COMPARE_LIMIT, useCompare, useRepoInComparison } from "../../store/compare";
import { ErrorBanner } from "../ErrorBanner";
import { Badge } from "./Badge";
import { CantOpenHint } from "./CantOpen";
import { AddToComparison, Outside } from "./Compare";
import { RepoDetail } from "./RepoDetail";
import { tokenAction } from "./gated";

/** One search result: opens the repository; Add to comparison puts it in without a file. */
function ResultRow(props: { repo: RepoSummary; onOpen: () => void }) {
  const r = props.repo;
  const compare = useRepoInComparison(r.id);
  return (
    <li className="flex items-center gap-2">
      <button
        type="button"
        onClick={props.onOpen}
        className="flex min-w-0 flex-1 items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm hover:bg-bg-muted"
      >
        {/* The hint sits under the name, not beside it: a long name keeps its room at any width. */}
        <span className="min-w-0 flex-1">
          <span className="block truncate" title={r.id}>
            {r.id}
          </span>
          {r.unknownArchitecture && (
            <span className="mt-0.5 block">
              <CantOpenHint kind={r.unknownArchitecture} />
            </span>
          )}
        </span>
        {r.gated !== "no" && <Lock size={12} className="text-fg-muted" aria-label="gated" />}
        {r.license && (
          <Badge>
            <Outside text={licenseWords(r.license)} cap={60} />
          </Badge>
        )}
        <span className="w-16 text-right text-xs text-fg-muted" title="Downloads">
          {formatCount(r.downloads)}
        </span>
      </button>
      <AddToComparison
        added={compare.added}
        full={compare.full}
        onAdd={() => void compare.add()}
        onRemove={compare.remove}
        name={r.id}
      />
    </li>
  );
}

/** A repository's page, shown in place of the search; `view` when it is already read. */
type OpenPage = { id: string; view?: RepoView };

/** `text` as a repository's name on Hugging Face ("owner/name"); `null` for any other text. */
function repoId(text: string): string | null {
  const id = text.trim();
  return /^[\w.-]+\/[\w.-]+$/.test(id) ? id : null;
}

/** The page of repository `id` when it is on Hugging Face: read, or gated (its page says what
 *  it needs). `null` when it is not there, or when that could not be found out: the text is
 *  then searched for, and a search that fails says why. */
async function findRepo(id: string): Promise<OpenPage | null> {
  try {
    return { id, view: await ipc.hubRepo(id, null) };
  } catch (err) {
    const code = toErrorInfo(err).code;
    return code === "hf_needs_token" || code === "hf_needs_terms" ? { id } : null;
  }
}

/** What a list answers (the text, the order and the checkbox), as one value to compare. */
function queryKey(text: string, sort: HubSort, allGguf: boolean): string {
  return JSON.stringify([text, sort, allGguf]);
}

/** Models → Browse: Hugging Face search, and a repository's page. */
export function Browse(props: { onStarted: () => void }) {
  const [text, setText] = useState("");
  const [sort, setSort] = useState<HubSort>("downloads");
  const [allGguf, setAllGguf] = useState(false);
  const [items, setItems] = useState<RepoSummary[]>([]);
  const [next, setNext] = useState<string | null>(null);
  // What the list answers (`queryKey`); `null` until the first search has answered.
  const [answered, setAnswered] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [page, setPage] = useState<OpenPage | null>(null);
  const timer = useRef<number | undefined>(undefined);
  // Of two answers that cross, only the newest search's is kept (as the model list's reads).
  const asked = useRef(0);
  // The repository name the box last asked about. Each is looked up once, so Back to results,
  // a new order or the checkbox searches for it instead of opening its page again.
  const lookedUp = useRef<string | null>(null);
  // Counts what the person typed in the box. A repository found opens its page unless they typed
  // something else since: a new order or the checkbox meanwhile does not stop it.
  const typed = useRef(0);
  const compareFull = useCompare((s) => s.entries.length >= COMPARE_LIMIT);

  const run = useCallback(async (q: string, s: HubSort, all: boolean) => {
    const mine = ++asked.current;
    const newest = () => mine === asked.current;
    const typedAt = typed.current;
    const id = repoId(q);
    const lookUp = id !== lookedUp.current ? id : null;
    lookedUp.current = id;
    setBusy(true);
    setError(null);
    try {
      if (lookUp !== null) {
        // "owner/name" opens that repository only when it is there. An author with part of a
        // name is no repository: it is searched for, like any other text.
        const found = await findRepo(lookUp);
        if (found) {
          // A page opened from the list meanwhile stays. A newer search for the same text (a new
          // order or the checkbox) goes on: Back to results shows its list. Text typed since has
          // a search of its own on the way.
          if (typedAt === typed.current) setPage((open) => open ?? found);
          return;
        }
        if (!newest()) return;
      }
      const results = await ipc.hubSearch(q, s, all);
      if (!newest()) return;
      setItems(results.items);
      setNext(results.next);
      setAnswered(queryKey(q, s, all));
    } catch (err) {
      if (newest()) setError(toErrorInfo(err));
    } finally {
      if (newest()) setBusy(false);
    }
  }, []);

  useEffect(() => {
    // Debounced so typing does not spend the anonymous rate limit.
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void run(text, sort, allGguf), text ? 400 : 0);
    return () => window.clearTimeout(timer.current);
  }, [text, sort, allGguf, run]);

  async function more() {
    if (!next) return;
    // A search started meanwhile replaces the list these belong to: they are not added to it.
    const mine = asked.current;
    const current = () => mine === asked.current;
    setBusy(true);
    try {
      const results = await ipc.hubSearchNext(next);
      if (!current()) return;
      setItems((old) => [...old, ...results.items]);
      setNext(results.next);
    } catch (err) {
      if (current()) setError(toErrorInfo(err));
    } finally {
      if (current()) setBusy(false);
    }
  }

  function back() {
    setPage(null);
    // A page opened from the box took the place of its search: the list is still the answer
    // to older text, so what the box says is searched for now.
    if (answered !== queryKey(text, sort, allGguf)) {
      window.clearTimeout(timer.current);
      void run(text, sort, allGguf);
    }
  }

  if (page) {
    return <RepoDetail repoId={page.id} loaded={page.view} onBack={back} onStarted={props.onStarted} />;
  }
  // Said only of the text in the box: never before its search has answered.
  const none = !busy && !error && items.length === 0 && answered === queryKey(text, sort, allGguf);
  return (
    <div className="space-y-3">
      <div className="flex gap-2">
        <label className="relative flex-1">
          <span className="sr-only">Search Hugging Face</span>
          <Search size={14} className="absolute top-2 left-2 text-fg-muted" aria-hidden />
          <input
            value={text}
            onChange={(e) => {
              typed.current += 1;
              setText(e.target.value);
            }}
            placeholder="Search models, or paste owner/repo"
            className="w-full rounded-md border border-border bg-bg py-1.5 pr-2 pl-7 text-sm"
          />
        </label>
        <select
          aria-label="Sort by"
          value={sort}
          onChange={(e) => setSort(e.target.value as HubSort)}
          className="rounded-md border border-border bg-bg px-2 text-sm"
        >
          <option value="downloads">Most downloaded</option>
          <option value="trendingScore">Trending</option>
          <option value="likes">Most liked</option>
          <option value="lastModified">Recently updated</option>
        </select>
      </div>
      <label className="flex items-center gap-2 text-xs text-fg-muted">
        <input type="checkbox" checked={allGguf} onChange={(e) => setAllGguf(e.target.checked)} />
        Show all GGUF repositories (including speech, image and video models that cannot chat)
      </label>
      {error && <ErrorBanner error={error} action={tokenAction(error)} onDismiss={() => setError(null)} />}
      {compareFull && items.length > 0 && <p className="text-xs text-fg-muted">{COMPARE_FULL}</p>}
      <ul className="space-y-1">
        {items.map((r) => (
          <ResultRow key={r.id} repo={r} onOpen={() => setPage({ id: r.id })} />
        ))}
      </ul>
      {none && <p className="text-sm text-fg-muted">No matching models.</p>}
      {next && (
        <button type="button" disabled={busy} onClick={() => void more()} className="text-sm text-accent disabled:opacity-40">
          {busy ? "Loading…" : "Show more"}
        </button>
      )}
      <p className="text-xs text-fg-muted">
        Results come from huggingface.co. Model cards are shown as plain text, without images.
      </p>
    </div>
  );
}
