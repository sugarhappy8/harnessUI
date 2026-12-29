import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ChevronRight, Download, Loader2, Lock, Search, X } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { CatalogListEntry, ErrorInfo, HubSort, RepoView, SearchResult } from "../../lib/types";
import { licenseWords } from "../../lib/abilities";
import { formatBytes } from "../../lib/format";
import { move } from "../../lib/motion";
import { BROWSE, BROWSE_SHOW_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { COMPARE_FULL, COMPARE_LIMIT, useCompare, useRepoInComparison } from "../../store/compare";
import { ErrorBanner } from "../ErrorBanner";
import { FitDot } from "../FitBadge";
import { ListMotion } from "../light/ListMotion";
import { EmptyPanel, Scene } from "../light/Scene";
import { Skeleton } from "../light/Skeleton";
import { CARD_OPEN_BUTTON, MODEL_CARD, MODEL_GRID, NOTICE_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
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
type RecommendedGoal = "all" | "everyday" | "coding" | "reasoning" | "vision" | "light";

const GOAL_OPTIONS: { value: RecommendedGoal; label: string }[] = [
  { value: "all", label: "All" },
  { value: "everyday", label: "Everyday" },
  { value: "coding", label: "Coding" },
  { value: "reasoning", label: "Reasoning" },
  { value: "vision", label: "Vision" },
  { value: "light", label: "Fast & light" },
];

function matchesGoal(entry: CatalogListEntry, goal: RecommendedGoal): boolean {
  if (goal === "all") return true;
  const goodAt = entry.catalog.goodAt.map((g) => g.toLowerCase());
  const caps = entry.catalog.capabilities.map((c) => c.toLowerCase());
  switch (goal) {
    case "everyday":
      return goodAt.some((g) => g === "chat" || g === "writing" || g === "everyday");
    case "coding":
      return goodAt.some((g) => g.includes("code") || g.includes("coding"));
    case "reasoning":
      return caps.includes("thinking") || goodAt.some((g) => g.includes("reason") || g.includes("math"));
    case "vision":
      return caps.includes("vision") || goodAt.some((g) => g.includes("vision") || g.includes("image"));
    case "light":
      return entry.sizeBytes <= 4.5e9;
  }
}

const SHOW_OPTIONS: { value: BrowseShow; label: string }[] = [
  { value: "chat", label: BROWSE_SHOW_WORDS.chat },
  { value: "voice", label: BROWSE_SHOW_WORDS.voice },
  { value: "pictures", label: BROWSE_SHOW_WORDS.pictures },
];

/** Shimmer placeholders shown in the result grid while Hugging Face responds. */
function ResultSkeletons() {
  return (
    <div aria-busy="true" className={MODEL_GRID}>
      <span className="sr-only">{BROWSE.searching}</span>
      {[0, 1, 2, 3].map((k) => (
        <div
          key={k}
          aria-hidden="true"
          className={MODEL_CARD}
        >
          <Skeleton className="h-4 w-3/4" />
          <div className="flex gap-2">
            <Skeleton className="h-4 w-16" />
            <Skeleton className="h-4 w-24" />
          </div>
          <div className="mt-1 flex justify-end">
            <Skeleton className="h-7 w-28" />
          </div>
        </div>
      ))}
    </div>
  );
}

/** One search result: a card that comes off the wall under the pointer; opens the repository; Add to comparison puts it in without a file. */
function ResultRow(props: { repo: SearchResult; onOpen: () => void }) {
  const r = props.repo;
  const compare = useRepoInComparison(r.id);
  return (
    <li data-item={r.id} className={`${MODEL_CARD} lift relative justify-between gap-2 text-sm`}>
      <div className="min-w-0 space-y-1.5">
        <button
          type="button"
          onClick={props.onOpen}
          className={`group flex w-full min-w-0 cursor-pointer items-start justify-between gap-2 text-left text-sm font-medium ${CARD_OPEN_BUTTON}`}
        >
          {/* The hint sits under the name, not beside it: a long name keeps its room at any width. */}
          <span className="min-w-0 flex-1">
            <span
              className="block truncate font-semibold text-fg group-hover:underline"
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
          <ChevronRight
            size={14}
            className="mt-0.5 shrink-0 text-fg-muted transition-transform duration-150 group-hover:translate-x-0.5 group-hover:text-fg"
            aria-hidden
          />
        </button>
        <div className="flex flex-wrap items-center gap-1.5 text-xs text-fg-muted">
          {r.gated !== "no" && <Lock size={12} className="text-fg-muted" aria-label="gated" />}
          {r.license && (
            <Badge>
              <Outside text={licenseWords(r.license)} cap={60} />
            </Badge>
          )}
          <span className="inline-flex items-center gap-1">
            <Download size={11} className="shrink-0" aria-hidden />
            {BROWSE.downloads(r.downloads)}
          </span>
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
      <div className="relative z-10 flex items-center justify-end pt-1">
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
export function Browse(props: { onStarted: () => void; initialQuery?: string; initialQueryKey?: number }) {
  const [show, setShow] = useState<BrowseShow>("chat");
  const [text, setText] = useState(props.initialQuery ?? "");
  const [seenSeedKey, setSeenSeedKey] = useState(props.initialQueryKey);
  if (props.initialQueryKey !== seenSeedKey) {
    setSeenSeedKey(props.initialQueryKey);
    if (props.initialQuery !== undefined) {
      setShow("chat");
      setText(props.initialQuery);
    }
  }
  const [sort, setSort] = useState<HubSort>("downloads");
  const [allGguf, setAllGguf] = useState(false);
  const [items, setItems] = useState<SearchResult[]>([]);
  // [0.4.0] The app's own list for this computer, read once; null until read, and left null when
  // it cannot be read (the section is then not shown, Browse works as before).
  const [recommended, setRecommended] = useState<CatalogListEntry[] | null>(null);
  const [goal, setGoal] = useState<RecommendedGoal>("all");
  const [showAllRecommended, setShowAllRecommended] = useState(false);
  const [next, setNext] = useState<string | null>(null);
  // What the list answers (`queryKey`); `null` until the first search has answered.
  const [answered, setAnswered] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [page, setPage] = useState<OpenPage | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  // The results change by "Show more" alone: what is new comes in. A new search's are simply there.
  const [grown, setGrown] = useState(false);
  const results = useRef<HTMLUListElement>(null);
  // Back from a model's page, the list comes from the other side than the page did.
  const place = useRef<HTMLDivElement>(null);
  const paged = useRef(false);
  useLayoutEffect(() => {
    if (paged.current && !page) move(place.current, [{ opacity: 0, transform: "translateX(-12px)" }, {}], { ms: 160, name: "page" });
    paged.current = page !== null;
  }, [page]);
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
      setGrown(false);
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
      setGrown(true);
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

  function pickQuickSearch(term: string) {
    typed.current += 1;
    setText(term);
    inputRef.current?.focus();
  }

  if (page) {
    return <RepoDetail repoId={page.id} loaded={page.view} onBack={back} onStarted={props.onStarted} />;
  }
  // Said only of the text in the box: never before its search has answered.
  const none = !busy && !error && items.length === 0 && answered === queryKey(text, sort, allGguf);
  const showSkeletons = busy && !error && items.length === 0;
  const availableGoals =
    recommended && recommended.length >= 2
      ? GOAL_OPTIONS.filter((opt) => opt.value === "all" || recommended.some((e) => matchesGoal(e, opt.value)))
      : [];
  const showGoalChips = availableGoals.length >= 3; // "All" + at least 2 distinct goal buckets
  const activeGoal: RecommendedGoal = showGoalChips ? goal : "all";
  const filteredRecommended = recommended ? recommended.filter((e) => matchesGoal(e, activeGoal)) : null;
  return (
    <div ref={place} className="space-y-4">
      <HardwareStrip showGuidance />
      <div className="space-y-2.5">
        {show === "chat" && (
          <div className="space-y-2">
            <label className="niche flex h-11 items-center gap-2.5 rounded-xl px-3">
              <span className="sr-only">Search Hugging Face</span>
              {busy ? (
                <Loader2 size={16} className="shrink-0 animate-spin text-accent" aria-hidden />
              ) : (
                <Search size={16} className="shrink-0 text-fg-muted" aria-hidden />
              )}
              <input
                ref={inputRef}
                value={text}
                onChange={(e) => {
                  typed.current += 1;
                  setText(e.target.value);
                  if (e.target.value.trim() !== "") setGoal("all");
                }}
                onKeyDown={(e) => {
                  if (e.key === "Escape" && text !== "") {
                    e.preventDefault();
                    e.stopPropagation();
                    typed.current += 1;
                    setText("");
                  }
                }}
                placeholder="Search models, or paste owner/repo"
                className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-fg-muted"
              />
              {text !== "" && (
                <button
                  type="button"
                  aria-label={BROWSE.clearSearch}
                  onClick={() => {
                    typed.current += 1;
                    setText("");
                    inputRef.current?.focus();
                  }}
                  className={`grid size-6 shrink-0 place-items-center rounded-md text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
                >
                  <X size={14} aria-hidden />
                </button>
              )}
            </label>
            {text.trim() === "" && (
              <div className="flex flex-wrap items-center gap-1.5" aria-label={BROWSE.quickSearchLabel}>
                {BROWSE.quickSearches.map((term) => (
                  <button
                    key={term}
                    type="button"
                    onClick={() => pickQuickSearch(term)}
                    className={`chip rounded-full px-2.5 py-0.5 text-xs text-fg ${FOCUS_RING}`}
                  >
                    {term}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <ChipGroup
            label={BROWSE_SHOW_WORDS.label}
            value={show}
            options={SHOW_OPTIONS}
            onChange={setShow}
            size="md"
          />
          {show === "chat" && (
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
          )}
        </div>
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
          {/* No connection, and nothing to show from before: the banner's words, as a picture. */}
          {error?.code === "network" && items.length === 0 && <Scene name="offline" className="mx-auto my-6" />}
          {text.trim() === "" && !error && filteredRecommended && (
            <section aria-labelledby="browse-recommended" className="space-y-2.5">
              <div className="flex flex-wrap items-end justify-between gap-2">
                <div>
                  <h3 id="browse-recommended" className="text-section">
                    {BROWSE.recommended}
                  </h3>
                  <p className="text-xs text-fg-muted">{BROWSE.recommendedNote}</p>
                </div>
                {showGoalChips && (
                  <ChipGroup
                    label="Filter recommended models by use"
                    value={activeGoal}
                    options={availableGoals}
                    onChange={(nextGoal) => {
                      setGoal(nextGoal);
                      setShowAllRecommended(false);
                    }}
                    size="sm"
                  />
                )}
              </div>
              {filteredRecommended.length === 0 ? (
                <p className="text-sm text-fg-muted">{BROWSE.noneFit}</p>
              ) : (
                <ul className={MODEL_GRID}>
                  {(showAllRecommended ? filteredRecommended : filteredRecommended.slice(0, BROWSE.recommendedShown)).map((e) => (
                    <RecommendedCard
                      key={e.catalog.id}
                      entry={e}
                      onOpen={(id) => setPage({ id })}
                      onStarted={props.onStarted}
                    />
                  ))}
                </ul>
              )}
              {filteredRecommended.length > BROWSE.recommendedShown && (
                <button
                  type="button"
                  className={`rounded-md text-xs text-accent underline underline-offset-2 hover:text-fg ${FOCUS_RING}`}
                  onClick={() => setShowAllRecommended((v) => !v)}
                >
                  {showAllRecommended ? BROWSE.showFewer : BROWSE.showMore(filteredRecommended.length - BROWSE.recommendedShown)}
                </button>
              )}
            </section>
          )}
          <section className="space-y-2.5">
            {(items.length > 0 || none || showSkeletons) && (
              <h3 className="text-section">{text.trim() === "" ? BROWSE.popular : BROWSE.results}</h3>
            )}
            {compareFull && items.length > 0 && <p className="text-xs text-fg-muted">{COMPARE_FULL}</p>}
            {showSkeletons ? (
              <ResultSkeletons />
            ) : (
              <ul ref={results} className={`${MODEL_GRID} enter-fade relative`}>
                {items.map((r) => (
                  <ResultRow key={r.id} repo={r} onOpen={() => setPage({ id: r.id })} />
                ))}
              </ul>
            )}
            <ListMotion list={results} items={items.map((r) => r.id)} still={!grown} />
            {none && (
              <EmptyPanel
                scene="search"
                title="No matching models."
                actions={text.trim() !== "" && (
                  <button
                    type="button"
                    onClick={() => {
                      typed.current += 1;
                      setText("");
                      inputRef.current?.focus();
                    }}
                    className={SECONDARY_BUTTON}
                  >
                    {BROWSE.clearSearch}
                  </button>
                )}
              />
            )}
            {items.some((r) => r.estimate) && <p className="text-xs text-fg-muted">{BROWSE.estimateNote}</p>}
            {next && (
              <div className="flex justify-center pt-1">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void more()}
                  className={SECONDARY_BUTTON}
                >
                  {busy ? "Loading…" : "Show more"}
                </button>
              </div>
            )}
          </section>
          <div className="flex flex-wrap items-center justify-between gap-2 groove pt-3 text-xs text-fg-muted">
            <button
              type="button"
              onClick={() => setAllGguf((v) => !v)}
              className={`rounded-sm text-xs text-fg-muted underline underline-offset-2 hover:text-fg ${FOCUS_RING}`}
            >
              {allGguf ? BROWSE_SHOW_WORDS.chatOnly : BROWSE_SHOW_WORDS.everyGguf}
            </button>
            <p>Results come from huggingface.co. Model cards are shown as plain text, without images.</p>
          </div>
        </>
      )}
    </div>
  );
}
