import { useCallback, useEffect, useRef, useState } from "react";
import { ChevronRight, Lock, Search } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { CatalogListEntry, ErrorInfo, HubSort, RepoView, SearchResult } from "../../lib/types";
import { licenseWords } from "../../lib/abilities";
import { formatBytes } from "../../lib/format";
import { BROWSE, BROWSE_SHOW_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { COMPARE_FULL, COMPARE_LIMIT, useCompare, useRepoInComparison } from "../../store/compare";
import { ErrorBanner } from "../ErrorBanner";
import { FitDot } from "../FitBadge";
import { CARD_OPEN_BUTTON, MODEL_GRID, NOTICE_CARD, PRIMARY_BUTTON, RESULT_CARD } from "../studio/styles";
import { ChipGroup } from "../ui/ChipGroup";
import { SelectField } from "../ui/SelectField";
import { FOCUS_RING } from "../ui/styles";
import { Badge } from "./Badge";
import { CantOpenHint } from "./CantOpen";
import { AddToComparison, Outside } from "./Compare";
import { HardwareStrip } from "./HardwareStrip";
import { RecommendedCard } from "./RecommendedCard";
import { RepoDetail } from "./RepoDetail";
import { tokenAction } from "./gated";
import { Tip } from "../ui/Tip";

type BrowseShow = "chat" | "voice" | "pictures";

const SHOW_OPTIONS: { value: BrowseShow; label: string }[] = [
  { value: "chat", label: BROWSE_SHOW_WORDS.chat },
  { value: "voice", label: BROWSE_SHOW_WORDS.voice },
  { value: "pictures", label: BROWSE_SHOW_WORDS.pictures },
];

/** One search result: Studio's result card look; opens the repository; Add to comparison puts it in without a file. */
function ResultRow(props: { repo: SearchResult; onOpen: () => void }) {
  const r = props.repo;
  const compare = useRepoInComparison(r.id);
  return (
    <li className={`${RESULT_CARD} justify-between gap-2 text-sm`}>
      <div className="min-w-0 space-y-1">
        <button
          type="button"
          onClick={props.onOpen}
          className={`group flex w-full min-w-0 cursor-pointer items-start justify-between gap-2 text-left text-sm font-medium ${CARD_OPEN_BUTTON}`}
        >
          {/* The hint sits under the name, not beside it: a long name keeps its room at any width. */}
          <span className="min-w-0 flex-1">
            <span
              className="block truncate group-hover:underline"
              title={r.id} // title: shows the whole cut-off name
            >
              {r.id}
            </span>
            {r.unknownArchitecture && (
              <span className="mt-0.5 block font-normal">
                <CantOpenHint kind={r.unknownArchitecture} />
              </span>
            )}
          </span>
          <ChevronRight size={14} className="mt-0.5 shrink-0 text-fg-muted" aria-hidden />
        </button>
        <div className="flex flex-wrap items-center gap-1.5 text-xs text-fg-muted">
          {r.gated !== "no" && <Lock size={12} className="text-fg-muted" aria-label="gated" />}
          {r.license && (
            <Badge>
              <Outside text={licenseWords(r.license)} cap={60} />
            </Badge>
          )}
          <span>{BROWSE.downloads(r.downloads)}</span>
        </div>
        {r.estimate && (
          // An estimate from the model's size, never read from a file; the page has the real ones.
          <Tip content={BROWSE.estimateNote}>
            <div className="flex flex-wrap items-center gap-2 text-xs text-fg-muted">
              <span>{BROWSE.estimateAbout(formatBytes(r.estimate.sizeBytes))}</span>
              <FitDot verdict={r.estimate.verdict} word={BROWSE.estimateWords[r.estimate.verdict]} />
            </div>
          </Tip>
        )}
      </div>
      <div className="relative z-10 flex items-center justify-end pt-0.5">
        <AddToComparison
          added={compare.added}
          full={compare.full}
          onAdd={() => void compare.add()}
          onRemove={compare.remove}
          name={r.id}
        />
      </div>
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

/** What a list answers (the text, the order and the GGUF toggle), as one value to compare. */
function queryKey(text: string, sort: HubSort, allGguf: boolean): string {
  return JSON.stringify([text, sort, allGguf]);
}

/** Models → Browse: Hugging Face search, and a repository's page. */
export function Browse(props: { onStarted: () => void }) {
  const [show, setShow] = useState<BrowseShow>("chat");
  const [text, setText] = useState("");
  const [sort, setSort] = useState<HubSort>("downloads");
  const [allGguf, setAllGguf] = useState(false);
  const [items, setItems] = useState<SearchResult[]>([]);
  // [0.4.0] The app's own list for this computer, read once; null until read, and left null when
  // it cannot be read (the section is then not shown, Browse works as before).
  const [recommended, setRecommended] = useState<CatalogListEntry[] | null>(null);
  const [showAllRecommended, setShowAllRecommended] = useState(false);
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
  // a new order or the GGUF link searches for it instead of opening its page again.
  const lookedUp = useRef<string | null>(null);
  // Counts what the person typed in the box. A repository found opens its page unless they typed
  // something else since: a new order or the GGUF link meanwhile does not stop it.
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
          // order or the GGUF link) goes on: Back to results shows its list. Text typed since has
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
    let alive = true;
    void (async () => {
      try {
        const list = await ipc.catalogList(null);
        if (alive) setRecommended(list.filter((e) => e.fits));
      } catch {
        // Nothing to lead with; the search below is unaffected.
      }
    })();
    return () => {
      alive = false;
    };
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
      <HardwareStrip />
      <div className="flex flex-wrap items-center gap-2">
        <ChipGroup
          label={BROWSE_SHOW_WORDS.label}
          value={show}
          options={SHOW_OPTIONS}
          onChange={setShow}
          size="md"
        />
        {show === "chat" && (
          <>
            <label className="relative min-w-[12rem] flex-1">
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
            <SelectField
              label="Sort by"
              hideLabel
              value={sort}
              options={[
                { value: "downloads", label: "Most downloaded" },
                { value: "trendingScore", label: "Trending" },
                { value: "likes", label: "Most liked" },
                { value: "lastModified", label: "Recently updated" },
              ]}
              onChange={(v) => setSort(v as HubSort)}
            />
          </>
        )}
      </div>
      {show === "voice" && (
        <div className={`${NOTICE_CARD} flex flex-col items-start gap-3`}>
          <p className="text-sm">{BROWSE_SHOW_WORDS.voiceCard}</p>
          <button
            type="button"
            className={PRIMARY_BUTTON}
            onClick={() => window.dispatchEvent(new CustomEvent("app:open-voice", { detail: "models" }))}
          >
            {BROWSE_SHOW_WORDS.voiceOpen}
          </button>
        </div>
      )}
      {show === "pictures" && (
        <div className={`${NOTICE_CARD} flex flex-col items-start gap-3`}>
          <p className="text-sm">{BROWSE_SHOW_WORDS.picturesCard}</p>
          <button
            type="button"
            className={PRIMARY_BUTTON}
            onClick={() => window.dispatchEvent(new CustomEvent("app:open-studio", { detail: "local" }))}
          >
            {BROWSE_SHOW_WORDS.picturesOpen}
          </button>
        </div>
      )}
      {show === "chat" && (
        <>
          {error && <ErrorBanner error={error} action={tokenAction(error)} onDismiss={() => setError(null)} />}
          {text.trim() === "" && !error && recommended && (
            <section aria-labelledby="browse-recommended" className="space-y-2">
              <div>
                <h3 id="browse-recommended" className="text-sm font-semibold">
                  {BROWSE.recommended}
                </h3>
                <p className="text-xs text-fg-muted">{BROWSE.recommendedNote}</p>
              </div>
              {recommended.length === 0 ? (
                <p className="text-sm text-fg-muted">{BROWSE.noneFit}</p>
              ) : (
                <ul className={MODEL_GRID}>
                  {(showAllRecommended ? recommended : recommended.slice(0, BROWSE.recommendedShown)).map((e) => (
                    <RecommendedCard
                      key={e.catalog.id}
                      entry={e}
                      onOpen={(id) => setPage({ id })}
                      onStarted={props.onStarted}
                    />
                  ))}
                </ul>
              )}
              {recommended.length > BROWSE.recommendedShown && (
                <button
                  type="button"
                  className="text-xs text-accent underline"
                  onClick={() => setShowAllRecommended((v) => !v)}
                >
                  {showAllRecommended ? BROWSE.showFewer : BROWSE.showMore(recommended.length - BROWSE.recommendedShown)}
                </button>
              )}
            </section>
          )}
          {(items.length > 0 || none) && (
            <h3 className="text-sm font-semibold">{text.trim() === "" ? BROWSE.popular : BROWSE.results}</h3>
          )}
          {compareFull && items.length > 0 && <p className="text-xs text-fg-muted">{COMPARE_FULL}</p>}
          <ul className={MODEL_GRID}>
            {items.map((r) => (
              <ResultRow key={r.id} repo={r} onOpen={() => setPage({ id: r.id })} />
            ))}
          </ul>
          {none && <p className="text-sm text-fg-muted">No matching models.</p>}
          {items.some((r) => r.estimate) && <p className="text-xs text-fg-muted">{BROWSE.estimateNote}</p>}
          {next && (
            <button type="button" disabled={busy} onClick={() => void more()} className="text-sm text-accent disabled:opacity-40">
              {busy ? "Loading…" : "Show more"}
            </button>
          )}
          <div>
            <button
              type="button"
              onClick={() => setAllGguf((v) => !v)}
              className={`rounded-sm text-xs text-fg-muted underline underline-offset-2 hover:text-fg ${FOCUS_RING}`}
            >
              {allGguf ? BROWSE_SHOW_WORDS.chatOnly : BROWSE_SHOW_WORDS.everyGguf}
            </button>
          </div>
          <p className="text-xs text-fg-muted">
            Results come from huggingface.co. Model cards are shown as plain text, without images.
          </p>
        </>
      )}
    </div>
  );
}
