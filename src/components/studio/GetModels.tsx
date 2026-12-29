import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import clsx from "clsx";
import {
  ArrowLeft,
  AudioLines,
  Clapperboard,
  Cpu,
  Crown,
  FilePlus2,
  Film,
  Flame,
  Gem,
  HardDrive,
  Laptop,
  Layers,
  Server,
  ThumbsUp,
  Trash2,
  TrendingUp,
  Type,
  type LucideIcon,
  Volume2,
  Paintbrush,
  Zap,
} from "lucide-react";
import { formatBytes } from "../../lib/format";
import type { ErrorInfo } from "../../lib/types";
import { GET_MODELS, LOCAL_MODELS, MAKE_BIGGER, MODEL_TIERS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useStudio } from "../../store/studio";
import { ErrorBanner } from "../ErrorBanner";
import { ListMotion } from "../light/ListMotion";
import { MovingLight } from "../light/MovingLight";
import { Skeleton, SkeletonLines } from "../light/Skeleton";
import { HardwareStrip, hardwareChips } from "../models/HardwareStrip";
import { FOCUS_RING } from "../ui/styles";
import { EngineLine } from "./EngineLine";
import { CatalogCard, InstalledCard, LoraCard, ResultCard, useTokenSaved } from "./ModelCard";
import { ModelDetail } from "./ModelDetail";
import { ModelSearch } from "./ModelSearch";
import { apartWords, installedApart } from "./sameName";
import { LocalNotice } from "./LocalNotice";
import { MODEL_CARD, MODEL_GRID, SECONDARY_BUTTON } from "./styles";
import type {
  HardwareLine,
  LocalEntry,
  LocalModels,
  LocalRepo,
  LocalSearchHit,
  MediaKind,
  PowerTier,
  QualityTier,
  SearchFilter,
} from "./types";

export { hardwareChips };

/** 0.8.0: How Recommended models are organized in Get models. */
export type CatalogGroupBy = "power" | "quality" | "all";

/** Power tiers in ascending hardware order. */
const POWER_ORDER: readonly PowerTier[] = ["light", "everyday", "heavy", "workstation"];
/** Quality tiers in descending output-quality order. */
const QUALITY_ORDER: readonly QualityTier[] = ["flagship", "high", "fast"];

const POWER_ICON: Record<PowerTier, LucideIcon> = {
  light: Laptop,
  everyday: Cpu,
  heavy: Flame,
  workstation: Server,
};

const QUALITY_ICON: Record<QualityTier, LucideIcon> = {
  flagship: Crown,
  high: Gem,
  fast: Zap,
};

/** Capability filter pills offered for each media kind, in user-friendly order. */
const CAPABILITY_FILTERS: Record<MediaKind, readonly { id: keyof typeof MODEL_TIERS.capability; icon: LucideIcon }[]> = {
  video: [
    { id: "nativeAudio", icon: Volume2 },
    { id: "motionRemix", icon: Film },
    { id: "omniRef", icon: Layers },
    { id: "startEndFrames", icon: Clapperboard },
    { id: "audioDriven", icon: AudioLines },
    { id: "fast", icon: Zap },
  ],
  image: [
    { id: "imageEdit", icon: Paintbrush },
    { id: "typography", icon: Type },
    { id: "fast", icon: Zap },
  ],
};

/** One grouped subsection of Recommended catalog cards. */
export interface CatalogGroup {
  id: string;
  title: string;
  subtitle: string;
  icon: LucideIcon;
  entries: LocalEntry[];
}

const QUALITY_RANK: Record<QualityTier, number> = { flagship: 0, high: 1, fast: 2 };

function sortWithinGroup(entries: LocalEntry[]): LocalEntry[] {
  return [...entries].sort((a, b) => {
    if (a.recommended !== b.recommended) return a.recommended ? -1 : 1;
    const qa = a.qualityTier ? QUALITY_RANK[a.qualityTier] : 9;
    const qb = b.qualityTier ? QUALITY_RANK[b.qualityTier] : 9;
    return qa - qb;
  });
}

/** Groups `entries` by hardware power needed or output quality tier (skipping empty tiers).
 *  Entries without tier metadata fall back cleanly so legacy fixtures still render. */
export function groupCatalogEntries(entries: LocalEntry[], mode: CatalogGroupBy): CatalogGroup[] {
  if (mode === "all") return [];
  if (mode === "power") {
    const groups: CatalogGroup[] = [];
    for (const tier of POWER_ORDER) {
      const matched = entries.filter((e) => e.powerTier === tier);
      if (matched.length === 0) continue;
      groups.push({
        id: `power-${tier}`,
        title: MODEL_TIERS.power[tier].title,
        subtitle: MODEL_TIERS.power[tier].subtitle,
        icon: POWER_ICON[tier],
        entries: sortWithinGroup(matched),
      });
    }
    const rest = entries.filter((e) => !e.powerTier);
    if (rest.length > 0 && groups.length > 0) {
      groups.push({ id: "power-other", title: MODEL_TIERS.groupBy.all, subtitle: "", icon: Gem, entries: rest });
    }
    return groups;
  }
  const groups: CatalogGroup[] = [];
  for (const tier of QUALITY_ORDER) {
    const matched = entries.filter((e) => e.qualityTier === tier);
    if (matched.length === 0) continue;
    groups.push({
      id: `quality-${tier}`,
      title: MODEL_TIERS.quality[tier].title,
      subtitle: MODEL_TIERS.quality[tier].subtitle,
      icon: QUALITY_ICON[tier],
      entries: sortWithinGroup(matched),
    });
  }
  const rest = entries.filter((e) => !e.qualityTier);
  if (rest.length > 0 && groups.length > 0) {
    groups.push({ id: "quality-other", title: MODEL_TIERS.groupBy.all, subtitle: "", icon: Gem, entries: rest });
  }
  return groups;
}

// Get models (0.1.0 Task B13; since 0.2.0 Task U5, design 10.3; 0.8.0 tiered catalog): Studio's full view for finding
// and downloading models, in place of the results, the composer and the side panel, opened at
// its top. The header says what this computer has, as quiet chips (so the fit and time can be
// checked), with the Studio engine's line, *Add a model file*, *Add a LoRA file* and Back. Then
// one large Hugging Face search (ModelSearch.tsx) with Pictures · Video · LoRAs (starting from
// the tab) and *Fits this computer* (off by default, ruling P35). Without a query it shows
// *Recommended for this computer* (categorized by Power needed or Quality with capability filters),
// *Popular on Hugging Face* (the most downloaded of the filter's kind, asked once each time the
// view opens) and *On this computer* (installed models and LoRAs, with Repair and Delete); with
// one, what Hugging Face found.

/** How many of the Popular list show before *Show all*: two rows of three. */
const POPULAR_SHOWN = 6;

/** A filter's Popular list while the view is open: what Hugging Face answered, or why it could
 *  not be read. No entry: not asked yet, or its request is on its way ("Searching…"); one is
 *  asked as soon as the list is shown without an entry. */
type Popular = { hits: LocalSearchHit[] } | { error: ErrorInfo };

/** `popular` without `filter`'s entry: its list is asked for again once it is shown. */
function forget(popular: Partial<Record<SearchFilter, Popular>>, filter: SearchFilter) {
  if (!(filter in popular)) return popular;
  const next = { ...popular };
  delete next[filter];
  return next;
}

/** The kind of model each filter is for; LoRAs are for models of either kind. */
const KIND_OF: Record<SearchFilter, MediaKind | null> = { pictures: "image", video: "video", loras: null };

/** The catalog models shown for `kind`: Studio's list, then (while *Fits this computer* is off)
 *  those that may not fit this computer, which keep Download. Its picks come first. */
export function catalogShown(local: LocalModels, kind: MediaKind, fitsOnly: boolean): LocalEntry[] {
  const fitting = local.recommended.filter((e) => e.kind === kind && !(fitsOnly && e.fit.word === "notHere"));
  const picks = [...fitting.filter((e) => e.recommended), ...fitting.filter((e) => !e.recommended)];
  return fitsOnly ? picks : [...picks, ...local.notHere.filter((e) => e.kind === kind)];
}

/** Whether a result shows: with *Fits this computer* on, a result opened this session with no
 *  file for this computer (no `best`) is hidden; one not opened yet stays. */
export function resultShown(hit: LocalSearchHit, repos: Record<string, LocalRepo>, fitsOnly: boolean): boolean {
  const opened = repos[hit.repo];
  return !fitsOnly || opened === undefined || opened.files.some((f) => f.best);
}

/** Get models, Studio's full view, with Back to the results. */
export function GetModelsView() {
  const local = useStudio((s) => s.local);
  const filter = useStudio((s) => s.searchFilter);
  const setSearchFilter = useStudio((s) => s.setSearchFilter);
  const fitsOnly = useStudio((s) => s.fitsOnly);
  const setFitsOnly = useStudio((s) => s.setFitsOnly);
  const found = useStudio((s) => s.localSearch);
  const repos = useStudio((s) => s.repos);
  const search = useStudio((s) => s.search);
  const openDetail = useStudio((s) => s.openDetail);
  const noticeOpen = useStudio((s) => s.noticeOpen);
  const setNoticeOpen = useStudio((s) => s.setNoticeOpen);
  const pendingSearch = useStudio((s) => s.pendingSearch);
  const clearPendingSearch = useStudio((s) => s.clearPendingSearch);
  const pendingCapability = useStudio((s) => s.pendingCapability);
  const clearPendingCapability = useStudio((s) => s.clearPendingCapability);
  const titleId = useId();
  // The words asked for ("" without a query) and what asking them gave.
  const [query, setQuery] = useState(() => pendingSearch ?? "");
  const [seenPendingSearch, setSeenPendingSearch] = useState<string | null>(pendingSearch);
  if (pendingSearch !== seenPendingSearch) {
    setSeenPendingSearch(pendingSearch);
    if (pendingSearch !== null) {
      setQuery(pendingSearch);
    }
  }
  const [queryError, setQueryError] = useState<ErrorInfo | null>(null);
  // 0.8.0: Organize Recommended models by Power needed, Quality, or flat All + capability filter.
  const [groupBy, setGroupBy] = useState<CatalogGroupBy>("power");
  const [capability, setCapability] = useState<string | null>(() => pendingCapability ?? null);
  const [seenPendingCap, setSeenPendingCap] = useState<string | null>(pendingCapability);
  if (pendingCapability !== null && pendingCapability !== seenPendingCap) {
    setSeenPendingCap(pendingCapability);
    setCapability(pendingCapability);
  }
  // The Popular list of each filter, as asked while the view is open, and the filters whose
  // request is on its way (so one is never asked twice at once).
  const [popular, setPopular] = useState<Partial<Record<SearchFilter, Popular>>>({});
  const [popularRetry, setPopularRetry] = useState(0);
  const [allPopular, setAllPopular] = useState(false);
  const asking = useRef(new Set<SearchFilter>());
  const retriedPopular = useRef(new Set<SearchFilter>());
  const [error, setError] = useState<ErrorInfo | null>(null);
  const fail = (e: unknown) => setError(toErrorInfo(e));
  const kind = KIND_OF[filter];
  const gated = local !== null && [...local.recommended, ...local.notHere].some((e) => e.gate.mode !== "none" && !e.installed);
  const tokenSaved = useTokenSaved(gated);

  // Run any prefilled search (e.g. *Find an upscaler* -> "esrgan") on mount or when arriving while mounted.
  useEffect(() => {
    if (!pendingSearch) return;
    const initial = pendingSearch;
    clearPendingSearch();
    search(initial, filter).catch((e: unknown) => setQueryError(toErrorInfo(e)));
  }, [pendingSearch, clearPendingSearch, search, filter]);

  // Clear consumed pending capability flag in the store.
  useEffect(() => {
    if (!pendingCapability) return;
    clearPendingCapability();
  }, [pendingCapability, clearPendingCapability]);

  // The Popular list of the filter, once per filter while the view is open (each opening mounts
  // it). Each filter keeps its own list or failure. If a concurrent search dropped the answer,
  // allow one bounded automatic retry (so emptying the box after a search still populates Popular)
  // rather than looping infinitely; Try again resets the retry budget.
  useEffect(() => {
    if (query !== "" || popular[filter] !== undefined || asking.current.has(filter)) return;
    const f = filter;
    asking.current.add(f);
    search("", f).then(
      () => {
        asking.current.delete(f);
        const now = useStudio.getState().localSearch;
        if (now !== null && now.text === "" && now.filter === f) {
          retriedPopular.current.delete(f);
          setPopular((p) => ({ ...p, [f]: { hits: now.hits } }));
        } else if (!retriedPopular.current.has(f)) {
          retriedPopular.current.add(f);
          setPopular((p) => forget(p, f));
          setPopularRetry((n) => n + 1);
        }
      },
      (e: unknown) => {
        asking.current.delete(f);
        retriedPopular.current.delete(f);
        setPopular((p) => ({ ...p, [f]: { error: toErrorInfo(e) } }));
      },
    );
  }, [filter, query, popular, popularRetry, search]);

  function ask(text: string, f: SearchFilter) {
    setQueryError(null);
    search(text, f).catch((e: unknown) => setQueryError(toErrorInfo(e)));
  }

  function onSearch(text: string) {
    setQuery(text);
    if (text === "") setQueryError(null);
    else ask(text, filter);
  }

  function onFilter(f: SearchFilter) {
    setSearchFilter(f);
    setAllPopular(false);
    setCapability(null);
    if (query !== "") ask(query, f);
  }

  /** *Try again*, or the failure dismissed: the list is asked for again. */
  function retryPopular() {
    retriedPopular.current.delete(filter);
    setPopular((p) => forget(p, filter));
    setPopularRetry((n) => n + 1);
  }

  /** Opens result `repo` in the detail panel: what was read of it this session shows at once,
   *  and it is read again at its latest commit (a failure is said in the panel). */
  function open(repo: string) {
    void openDetail({ repo });
  }

  const results = query !== "" && found !== null && found.text === query && found.filter === filter ? found.hits : null;
  const shownPopular = popular[filter];
  const popularHits = shownPopular && "hits" in shownPopular ? shownPopular.hits.filter((h) => resultShown(h, repos, fitsOnly)) : null;
  const catalogEntries = useMemo(
    () => (local && kind ? catalogShown(local, kind, fitsOnly) : []),
    [local, kind, fitsOnly],
  );
  const hasTiers = useMemo(
    () => catalogEntries.some((e) => e.powerTier !== undefined || e.qualityTier !== undefined),
    [catalogEntries],
  );

  return (
    <section
      data-local-models
      data-get-models
      aria-labelledby={titleId}
      className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-6 pt-5 pb-10 max-sm:px-4"
    >
      <GetModelsHeader titleId={titleId} local={local} />
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <ModelSearch
        filter={filter}
        onFilter={onFilter}
        fitsOnly={fitsOnly}
        onFitsOnly={setFitsOnly}
        onSearch={onSearch}
        initialQuery={query}
      />
      {query !== "" ? (
        <Section title={GET_MODELS.results} icon={TrendingUp}>
          {/* Dismissed, the words are asked for again, as Popular is: without an answer or its
              failure the results would say "Searching…" with nothing asked. */}
          {queryError && <ErrorBanner error={queryError} onDismiss={() => ask(query, filter)} />}
          {!queryError && results === null && <Searching />}
          {results !== null && <Results hits={results.filter((h) => resultShown(h, repos, fitsOnly))} empty={GET_MODELS.noResults[filter]} onOpen={open} />}
        </Section>
      ) : (
        <>
          {local && kind && (
            <Section
              title={GET_MODELS.recommended}
              icon={ThumbsUp}
              note={kind === "video" ? GET_MODELS.videoNote : undefined}
              action={hasTiers ? <GroupByToggle value={groupBy} onChange={setGroupBy} /> : undefined}
            >
              <Catalog
                entries={catalogEntries}
                kind={kind}
                tokenSaved={tokenSaved}
                groupBy={hasTiers ? groupBy : "all"}
                capability={capability}
                onCapability={setCapability}
              />
            </Section>
          )}
          <Section
            title={GET_MODELS.popular}
            icon={TrendingUp}
            action={
              popularHits !== null &&
              popularHits.length > POPULAR_SHOWN && (
                <button
                  type="button"
                  aria-expanded={allPopular}
                  className={`text-sm text-accent hover:underline ${FOCUS_RING}`}
                  onClick={() => setAllPopular((all) => !all)}
                >
                  {allPopular ? GET_MODELS.showFewer : GET_MODELS.showAll(popularHits.length)}
                </button>
              )
            }
          >
            {shownPopular && "error" in shownPopular ? (
              <div className="flex flex-col items-start gap-2">
                <ErrorBanner error={shownPopular.error} onDismiss={retryPopular} />
                <button type="button" className={`${SECONDARY_BUTTON} ${FOCUS_RING}`} onClick={retryPopular}>
                  {GET_MODELS.retry}
                </button>
              </div>
            ) : popularHits === null ? (
              <Searching />
            ) : (
              <Results
                hits={allPopular ? popularHits : popularHits.slice(0, POPULAR_SHOWN)}
                empty={GET_MODELS.noResults[filter]}
                onOpen={open}
              />
            )}
          </Section>
          {local && <OnThisComputer local={local} kind={kind} onError={fail} />}
        </>
      )}
      {local && (
        <footer className="flex flex-col gap-2 border-t border-border pt-4">
          <p className="text-sm text-fg-muted">
            {LOCAL_MODELS.notice}{" "}
            <button type="button" className={`underline hover:text-fg ${FOCUS_RING}`} onClick={() => setNoticeOpen("read")}>
              {LOCAL_MODELS.whatThatMeans}
            </button>
          </p>
        </footer>
      )}
      {/* The note read again from the footer; before a first download the panel shows it. */}
      <LocalNotice open={noticeOpen === "read"} readOnly onAccepted={() => undefined} onClose={() => setNoticeOpen(null)} />
      <ModelDetail />
    </section>
  );
}

/** The header: Back, "Get models", what this computer has, the engine's line, *Add a model
 *  file* and *Add a LoRA file*. Back puts focus on the top bar's *Get models*. */
export function GetModelsHeader(props: { titleId: string; local: LocalModels | null }) {
  const { local } = props;
  const showLocalModels = useStudio((s) => s.showLocalModels);
  const openImport = useStudio((s) => s.openImport);
  const back = () => {
    document.querySelector<HTMLElement>("[data-get-models-button]")?.focus();
    showLocalModels(false);
  };
  return (
    // Not a <header>: the top bar is Studio's one banner.
    <div data-get-models-header className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <button
          type="button"
          onClick={back}
          className={`-ml-2 inline-flex h-8 items-center gap-1.5 rounded-lg px-2 text-sm text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
        >
          <ArrowLeft size={16} aria-hidden />
          {GET_MODELS.back}
        </button>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <button type="button" onClick={() => openImport("model")} className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5 ${FOCUS_RING}`}>
            <FilePlus2 size={15} aria-hidden className="text-fg-muted" />
            {GET_MODELS.addModel}
          </button>
          <button type="button" onClick={() => openImport("lora")} className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5 ${FOCUS_RING}`}>
            <Layers size={15} aria-hidden className="text-fg-muted" />
            {GET_MODELS.addLora}
          </button>
        </div>
      </div>
      <div className="flex flex-col gap-1">
        <h2 id={props.titleId} className="text-view-title">
          {GET_MODELS.title}
        </h2>
        <p className="text-sm text-fg-muted">{GET_MODELS.subtitle}</p>
      </div>
      {local && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <HardwareChips hardware={local.hardware} />
          <EngineLine engine={local.engine} hasModel={local.installed.length > 0} removable compact />
        </div>
      )}
    </div>
  );
}

/** This computer as quiet chips: graphics card and memory, the computer's memory, free disk. */
export function HardwareChips(props: { hardware: HardwareLine }) {
  return <HardwareStrip hardware={props.hardware} />;
}

/** One of the view's sections: an icon heading, an optional quiet note and action, then its
 *  cards. Voice's Get models has its sections drawn by it too (0.3.0 Task W5). */
export function Section(props: { title: string; icon: LucideIcon; note?: string; action?: ReactNode; children: ReactNode }) {
  const id = useId();
  const Icon = props.icon;
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <h3 id={id} className="flex items-center gap-2 text-section">
          <Icon size={16} aria-hidden className="icon-glass shrink-0 text-accent" />
          {props.title}
        </h3>
        {props.note && <p className="text-meta">{props.note}</p>}
        {props.action && <div className="ml-auto">{props.action}</div>}
      </div>
      {props.children}
    </section>
  );
}

/** A quiet line in a section: what is on its way, or that there is nothing. */
export function Quiet(props: { children: ReactNode; status?: boolean }) {
  return (
    <p className="text-sm text-fg-muted" role={props.status ? "status" : undefined}>
      {props.children}
    </p>
  );
}

/** Segmented control to organize Recommended models by Power needed, Quality, or flat All. */
function GroupByToggle(props: { value: CatalogGroupBy; onChange(mode: CatalogGroupBy): void }) {
  const box = useRef<HTMLDivElement>(null);
  const options: readonly CatalogGroupBy[] = ["power", "quality", "all"];
  return (
    <div
      ref={box}
      role="group"
      aria-label={MODEL_TIERS.groupByLabel}
      data-catalog-group-by
      className="niche relative isolate inline-flex items-center gap-0.5 rounded-[0.625rem] p-0.5"
    >
      <MovingLight within={box} watch={props.value} />
      {options.map((mode) => {
        const active = props.value === mode;
        return (
          <button
            key={mode}
            type="button"
            aria-pressed={active}
            onClick={() => props.onChange(mode)}
            className={clsx(
              "rounded-md px-2.5 py-1 text-xs font-medium",
              active ? "text-fg" : "text-fg-muted hover:text-fg",
              FOCUS_RING,
            )}
          >
            {MODEL_TIERS.groupBy[mode]}
          </button>
        );
      })}
    </div>
  );
}

/** A chip of the capability filters; the light behind the chosen one is `MovingLight`'s. */
const capabilityChip = (active: boolean) =>
  clsx(
    "inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-medium",
    active ? "text-accent" : "text-fg-muted hover:bg-bg-muted hover:text-fg",
    FOCUS_RING,
  );

/** Catalog models as cards, organized by Power needed or Quality with optional capability filters. */
function Catalog(props: {
  entries: LocalEntry[];
  kind: MediaKind;
  tokenSaved: boolean | null;
  groupBy: CatalogGroupBy;
  capability: string | null;
  onCapability(cap: string | null): void;
}) {
  const chips = useRef<HTMLDivElement>(null);
  const cards = useRef<HTMLDivElement>(null);
  if (props.entries.length === 0) return <Quiet>{GET_MODELS.noneFit[props.kind]}</Quiet>;
  const availableCaps = CAPABILITY_FILTERS[props.kind].filter((cap) =>
    props.entries.some((e) => e.capabilities?.includes(cap.id)),
  );
  const filtered = props.capability
    ? props.entries.filter((e) => e.capabilities?.includes(props.capability!))
    : props.entries;
  const groups = props.groupBy === "all" ? [] : groupCatalogEntries(filtered, props.groupBy);

  return (
    <div ref={cards} className="relative flex flex-col gap-4">
      <ListMotion list={cards} items={(groups.length > 0 ? groups.flatMap((g) => g.entries) : filtered).map((e) => e.id)} />
      {availableCaps.length > 0 && (
        <div
          ref={chips}
          role="group"
          aria-label={MODEL_TIERS.filterLabel}
          data-capability-filters
          className="relative isolate flex flex-wrap items-center gap-1"
        >
          <MovingLight within={chips} watch={props.capability} className="lit-chip" />
          <button
            type="button"
            aria-pressed={props.capability === null}
            onClick={() => props.onCapability(null)}
            className={capabilityChip(props.capability === null)}
          >
            {MODEL_TIERS.allCapabilities}
          </button>
          {availableCaps.map(({ id, icon: Icon }) => {
            const active = props.capability === id;
            return (
              <button
                key={id}
                type="button"
                aria-pressed={active}
                onClick={() => props.onCapability(active ? null : id)}
                className={capabilityChip(active)}
              >
                <Icon size={12} aria-hidden />
                {MODEL_TIERS.capability[id].filter}
              </button>
            );
          })}
        </div>
      )}
      {filtered.length === 0 ? (
        <div className="flex flex-wrap items-center gap-3">
          <Quiet>{MODEL_TIERS.noneMatchFilter}</Quiet>
          <button
            type="button"
            className={`${SECONDARY_BUTTON} text-xs ${FOCUS_RING}`}
            onClick={() => props.onCapability(null)}
          >
            {MODEL_TIERS.clearFilter}
          </button>
        </div>
      ) : groups.length > 0 ? (
        <div className="flex flex-col gap-5">
          {groups.map((group) => {
            const Icon = group.icon;
            return (
              <div key={group.id} data-catalog-group={group.id} className="flex flex-col gap-2.5">
                <div className="flex flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
                  <h4 className="inline-flex items-center gap-1.5 text-sm font-semibold text-fg">
                    <Icon size={14} aria-hidden className="text-accent" />
                    {group.title}
                  </h4>
                  <span className="rounded-full tint px-2 py-0.5 text-xs text-fg-muted tabular-nums">
                    {group.entries.length}
                  </span>
                  {group.subtitle && <p className="text-xs text-fg-muted">{group.subtitle}</p>}
                </div>
                <div className={MODEL_GRID}>
                  {group.entries.map((entry) => (
                    <CatalogCard key={entry.id} entry={entry} tokenSaved={props.tokenSaved} />
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      ) : (
        <div className={MODEL_GRID}>
          {filtered.map((entry) => (
            <CatalogCard key={entry.id} entry={entry} tokenSaved={props.tokenSaved} />
          ))}
        </div>
      )}
    </div>
  );
}

/** Results on their way: the word, over the shape of the cards. */
function Searching() {
  return (
    <>
      <Quiet status>{GET_MODELS.searching}</Quiet>
      <div aria-hidden className={MODEL_GRID}>
        {[0, 1, 2].map((i) => (
          <div key={i} className={MODEL_CARD}>
            <Skeleton className="h-4 w-3/5" />
            <SkeletonLines lines={3} className="pt-1" />
          </div>
        ))}
      </div>
    </>
  );
}

/** Hugging Face results as cards, or `empty`. */
function Results(props: { hits: LocalSearchHit[]; empty: string; onOpen(repo: string): void }) {
  if (props.hits.length === 0) return <Quiet>{props.empty}</Quiet>;
  return (
    <div className={`${MODEL_GRID} enter-fade`}>
      {props.hits.map((hit) => (
        <ResultCard key={hit.repo} hit={hit} onOpen={() => props.onOpen(hit.repo)} />
      ))}
    </div>
  );
}

/** The models of the filter's kind on this computer (none under LoRAs), then the LoRAs and upscalers. */
function OnThisComputer(props: { local: LocalModels; kind: MediaKind | null; onError(e: unknown): void }) {
  const { local, kind } = props;
  const upscalers = useStudio((s) => s.upscalers);
  const deleteUpscaler = useStudio((s) => s.deleteUpscaler);
  const cards = useRef<HTMLDivElement>(null);
  const [removingId, setRemovingId] = useState<string | null>(null);
  const models = kind === null ? [] : local.installed.filter((m) => m.kind === kind);
  // Two installed models of one name each say what tells them apart.
  const apart = installedApart(local.installed);
  const empty = models.length === 0 && local.loras.length === 0 && upscalers.length === 0;
  return (
    <Section title={GET_MODELS.here} icon={HardDrive}>
      {empty ? (
        <Quiet>{kind === null ? GET_MODELS.noLorasHere : GET_MODELS.nothingHere}</Quiet>
      ) : (
        <div className="flex flex-col gap-4">
          {(models.length > 0 || local.loras.length > 0) && (
            <div ref={cards} className={`${MODEL_GRID} relative`}>
              {models.map((row) => {
                const said = apart.get(row.id);
                return <InstalledCard key={row.id} row={row} apart={said ? apartWords(said) : null} onError={props.onError} />;
              })}
              {local.loras.map((lora) => (
                <LoraCard key={lora.id} lora={lora} onError={props.onError} />
              ))}
            </div>
          )}
          <ListMotion list={cards} items={[...models, ...local.loras].map((m) => m.id)} />
          {upscalers.length > 0 && (
            <div className="flex flex-col gap-2">
              <h4 className="text-sm font-medium text-fg-muted">{MAKE_BIGGER.upscalers}</h4>
              <div className={MODEL_GRID}>
                {upscalers.map((u) => (
                  <div
                    key={u.id}
                    className="slab flex items-start justify-between gap-3 rounded-xl p-3.5"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-medium">{u.name}</p>
                      <p className="mt-0.5 text-xs text-fg-muted">
                        {MAKE_BIGGER.upscalerLine(u.scale)} · {formatBytes(u.sizeBytes)}
                      </p>
                    </div>
                    <button
                      type="button"
                      disabled={removingId === u.id}
                      onClick={() => {
                        setRemovingId(u.id);
                        deleteUpscaler(u.id)
                          .catch(props.onError)
                          .finally(() => setRemovingId(null));
                      }}
                      className={`${SECONDARY_BUTTON} inline-flex shrink-0 items-center gap-1 text-danger ${FOCUS_RING}`}
                    >
                      <Trash2 size={13} aria-hidden />
                      Remove
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </Section>
  );
}
