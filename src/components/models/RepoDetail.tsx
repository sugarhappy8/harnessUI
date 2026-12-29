import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft, ChevronRight, CircleSlash, Download, ExternalLink, Lock } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo, RepoView, VariantView } from "../../lib/types";
import { licenseWords, quantWords } from "../../lib/abilities";
import { formatBytes, formatParams } from "../../lib/format";
import { move } from "../../lib/motion";
import { CANT_OPEN, REPO_PAGE, refusedFileWords, tokensWithWords } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { COMPARE_FULL, COMPARE_LIMIT, useAddToComparison, useCompare } from "../../store/compare";
import { ErrorBanner } from "../ErrorBanner";
import { FitBadge } from "../FitBadge";
import { SafeLink } from "../Markdown";
import { DoneMark } from "../light/Marks";
import { Meter } from "../light/Meter";
import { Reveal } from "../light/Reveal";
import { Skeleton } from "../light/Skeleton";
import { GHOST_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { SwitchField } from "../ui/SwitchField";
import { Badge } from "./Badge";
import { bestFile } from "./bestFile";
import { CantOpenBox } from "./CantOpen";
import { AddToComparison, Outside, shown } from "./Compare";
import { tokenAction } from "./gated";
import { useFileChecks } from "./useFileChecks";
import { Tip } from "../ui/Tip";

/** A file's quantisation in plain words with a capital ("Smaller file, good quality"); null
 *  for a label this app does not know. */
function quantLine(label: string): string | null {
  const words = quantWords(label);
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : null;
}

/** The most of a model card shown (the backend reads at most 256 KB of it). */
const CARD_CHARS = 262_144;

/**
 * Add to comparison for one file of the repository (the file picked on this page). The
 * page is remembered so the Compare tab's Change menu needs no new request.
 */
function CompareVariant(props: { view: RepoView; variant: VariantView }) {
  const file = props.variant.files[0]?.path ?? null;
  const compare = useAddToComparison({ repo: props.view.id, file });
  const rememberRepo = useCompare((s) => s.rememberRepo);
  if (file === null) return null;
  return (
    <AddToComparison
      added={compare.added}
      full={compare.full}
      onAdd={() => {
        rememberRepo(props.view, null);
        compare.add();
      }}
      onRemove={compare.remove}
      name={shown(props.variant.label, 80)}
    />
  );
}

/**
 * Where Download is on a file's row, for a file whose own first bytes say what the click would
 * find (`check`, 0.3.0 F7): Download when the chat can open it; the reason in words when it
 * cannot (an early layout, a speech or picture model, a kind the runner has not learned);
 * and "Not checked yet" beside a plain Download when they could not be read ("Checking…" while
 * the checks of the page's files run, `checking`). That click reads the file first, as every
 * click does, and then starts or says why not.
 */
function DownloadSlot(props: {
  variant: VariantView;
  /** The page's main action: the best file's. With none marked, no Download is filled. */
  main: boolean;
  checking: boolean;
  starting: boolean;
  onDownload: () => void;
}) {
  const labelId = useId();
  const check = props.variant.check ?? null;
  const refused = refusedFileWords(check);
  if (refused) {
    // As tall as the Download it stands for, so the row keeps its height when a check answers.
    // Its reason is the row's line under the file's name (R3-33).
    return <span className="border border-transparent py-1 text-sm text-fg-muted">{refused.short}</span>;
  }
  const read = check === "opens";
  // One line whatever it says, so the row keeps its height when the check answers.
  const label = props.checking ? CANT_OPEN.checkingFile : CANT_OPEN.notChecked;
  return (
    <>
      {!read && (
        <Tip content={label.title}>
          <span id={labelId} tabIndex={0} className="rounded-sm text-xs whitespace-nowrap text-fg-muted">
            {label.short}
          </span>
        </Tip>
      )}
      <button
        type="button"
        onClick={props.onDownload}
        disabled={props.starting}
        aria-describedby={read ? undefined : labelId}
        className={
          "inline-flex items-center gap-1.5 border " +
          // Filled only once the file was read and opens: no promise before the check. The same
          // box either way, so the row keeps its height when the check answers.
          (read && props.main ? `${PRIMARY_BUTTON} border-transparent` : `${SECONDARY_BUTTON} px-3 py-1 ${read ? "font-medium" : ""}`)
        }
      >
        <Download size={14} aria-hidden /> Download
      </button>
    </>
  );
}

/**
 * [R3-33] Why the check of a file refused it, as its row's line under the file's name, where a
 * verdict would be: a keyboard and a screen reader reach it, where a tooltip reached only a
 * mouse. One line, like the line kept for a verdict while the check runs, so the row keeps its
 * height when the check answers.
 */
function RefusedLine(props: { check: VariantView["check"] }) {
  const refused = refusedFileWords(props.check);
  return refused && <p className="mt-0.5 text-xs text-fg-muted">{refused.line}</p>;
}

/**
 * One Hugging Face repository: its files with a fit badge each, and Download. For a model this
 * version cannot open yet (the model runner it comes with does not know its kind) the page says
 * that once, in a box, and nothing contradicts it: no memory verdict, no image-file offer, and
 * words where Download would be, never a dimmed button.
 */
export function RepoDetail(props: {
  repoId: string;
  /** The page as Browse has just read it, to know the repository is there: not read again. */
  loaded?: RepoView;
  onBack: () => void;
  onStarted: () => void;
}) {
  const [read, setView] = useState<RepoView | null>(props.loaded ?? null);
  // [0.3.0 F7, fix round 1] The page shows at once; its rows fill in when the checks of its
  // files answer, asked once it shows.
  const { view, checking } = useFileChecks(read);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // Counts the reads asked for after the first (one that failed for want of a token).
  const [again, setAgain] = useState(0);
  const [withProjector, setWithProjector] = useState(true);
  const [showCard, setShowCard] = useState(false);
  // [0.0.7 P6] While a download starts (the app asks Hugging Face first), Download is off: a
  // second click started a second download of the same files, and the two spoiled each other.
  const [starting, setStarting] = useState(false);
  const startingRef = useRef(false);
  const compareFull = useCompare((s) => s.entries.length >= COMPARE_LIMIT);

  useEffect(() => {
    if (props.loaded) return;
    let alive = true;
    ipc
      .hubRepo(props.repoId, null)
      .then((v) => alive && setView(v))
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, [props.repoId, props.loaded, again]);

  // A token saved in Settings changes the answer. Once Settings closes, the page no longer
  // says one is missing, and a page that could not be read without it is read again (as
  // Studio's is).
  const needsToken = error?.code === "hf_needs_token";
  const unread = view === null;
  useEffect(() => {
    if (!needsToken) return;
    const closed = () => {
      setError(null);
      if (unread) setAgain((n) => n + 1);
    };
    window.addEventListener("app:settings-closed", closed);
    return () => window.removeEventListener("app:settings-closed", closed);
  }, [needsToken, unread]);

  const cantOpen = view?.architectureSupported === false;
  // Picture, video, speech, an early layout: no update would change it, so the words say what
  // it is instead.
  const noUpdate = cantOpen && view?.cantOpenWhy ? CANT_OPEN[view.cantOpenWhy] : null;
  // [0.4.0] The one file marked "Best for this computer".
  const best = view ? bestFile(view) : null;

  async function download(v: VariantView) {
    if (!view || cantOpen || startingRef.current) return;
    startingRef.current = true;
    setStarting(true);
    try {
      await ipc.startDownload(view.id, view.commit, v.label, withProjector && !!view.projector);
      props.onStarted();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      startingRef.current = false;
      setStarting(false);
    }
  }

  // It comes from the side it leads to; Browse comes back from the other.
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    move(place.current, [{ opacity: 0, transform: "translateX(12px)" }, {}], { ms: 160, name: "page" });
  }, []);

  const hfUrl = `https://huggingface.co/${props.repoId}`;
  return (
    <div ref={place} className="space-y-3">
      <button type="button" onClick={props.onBack} className={`${GHOST_BUTTON} -ml-2`}>
        <ArrowLeft size={14} aria-hidden /> Back to results
      </button>
      {error && <ErrorBanner error={error} action={tokenAction(error)} onDismiss={() => setError(null)} />}
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h3
            className="truncate text-title"
            title={props.repoId} // title: shows the whole cut-off name
          >
            {props.repoId}
          </h3>
          {view && (
            <div className="mt-1 flex flex-wrap gap-1">
              {view.architecture && (
                <Badge tone={cantOpen ? "danger" : undefined}>
                  {cantOpen && <CircleSlash size={10} className="mr-0.5 inline" aria-hidden />}
                  <Outside text={view.architecture} cap={60} />
                </Badge>
              )}
              {formatParams(view.parameters) && <Badge>{formatParams(view.parameters)}</Badge>}
              {view.contextLength && <Badge>remembers up to {tokensWithWords(view.contextLength)}</Badge>}
              {view.templateTools && <Badge>tools</Badge>}
              {view.templateThinking && <Badge>thinking</Badge>}
              {view.projector && <Badge>vision</Badge>}
              {view.license && (
                <Badge>
                  <Outside text={licenseWords(view.license)} cap={60} />
                </Badge>
              )}
              {view.gated !== "no" && (
                <Badge title="You need a Hugging Face token and must accept the terms on the model page">
                  <Lock size={10} className="mr-0.5 inline" aria-hidden /> gated
                </Badge>
              )}
            </div>
          )}
        </div>
        {/* Through the destination-confirm dialog, like links in model output. */}
        <span className="flex shrink-0 items-center gap-1 text-xs">
          <SafeLink href={hfUrl}>Open on Hugging Face</SafeLink>
          <ExternalLink size={11} aria-hidden />
        </span>
      </div>
      {view && cantOpen && <CantOpenBox architecture={view.architecture} why={view.cantOpenWhy} />}
      {!view && !error && (
        <div aria-busy="true" className="space-y-2">
          <p className="text-sm text-fg-muted">Loading files…</p>
          {[0, 1, 2].map((k) => (
            <div
              key={k}
              aria-hidden="true"
              className="slab flex items-center justify-between gap-3 rounded-xl px-4 py-3"
            >
              <div className="flex-1 space-y-2">
                <Skeleton className="h-4 w-44" />
                <Skeleton className="h-3 w-64" />
              </div>
              <Skeleton className="h-7 w-24" />
            </div>
          ))}
        </div>
      )}
      {view && (
        <>
          {view.projector && !cantOpen && (
            <SwitchField
              label={`Also download the image file (${formatBytes(view.projector.size)}) so the model can read images`}
              checked={withProjector}
              onChange={setWithProjector}
            />
          )}
          {/* A model no update would open gets no memory line: "once this version can open it"
              would promise what is not true. */}
          {!noUpdate && (
            <p className="text-xs text-fg-muted">
              {cantOpen
                ? CANT_OPEN.memory
                : `Memory estimates assume the model remembers ${tokensWithWords(view.fitContext)}.`}
            </p>
          )}
          {compareFull && <p className="text-xs text-fg-muted">{COMPARE_FULL}</p>}
          <ul className="space-y-2">
            {view.variants.map((v) => (
              <li
                key={v.label}
                className={
                  "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-xl px-4 py-3 text-sm " +
                  (v.label === best ? "choice choice-lit" : "slab")
                }
              >
                <div className="min-w-56 flex-1">
                  <div className="flex items-center gap-3">
                    <p className="text-section">
                      <Outside text={v.label} cap={80} />
                      <span className="ml-2 text-xs font-normal text-fg-muted tabular-nums">
                        {formatBytes(v.totalSize)}
                        {v.files.length > 1 ? ` · ${v.files.length} parts` : ""}
                      </span>
                      {v.label === best && (
                        <span className="ml-2 font-normal">
                          <Badge title={REPO_PAGE.bestHint}>{REPO_PAGE.best}</Badge>
                        </span>
                      )}
                    </p>
                    {/* What it takes of the free memory, one under the other: the figures are in the words. */}
                    {v.fit && !cantOpen && v.fit.availableBytes > 0 && (
                      <Meter
                        className="ml-auto h-1.5! w-16! max-md:hidden"
                        value={v.installed || v.check === "opens" ? v.fit.neededBytes / v.fit.availableBytes : null}
                        model={v.fit.neededBytes / v.fit.availableBytes}
                      />
                    )}
                  </div>
                  {/* What the file is like, in plain words; nothing for an upload's own label
                      this app does not know (no guessing). */}
                  {quantLine(v.label) && <p data-quant className="text-xs text-fg-muted">{quantLine(v.label)}</p>}
                  {/* A verdict only for a file that was read and opens (or is on this computer):
                      "Fits" beside "Not checked yet" or "Can't be read" would promise too much. */}
                  {v.fit &&
                    !cantOpen &&
                    (v.installed || v.check === "opens" ? (
                      <FitBadge fit={v.fit} />
                    ) : (
                      // [0.3.0 F7, fix round 1] The verdict's line, kept blank while the check of
                      // its file runs: the row keeps its height if a verdict comes. [Task M1] Only
                      // then: "Not checked yet" gets no verdict, so no line; "Can't be read" and
                      // the other refusals get their reason on it (R3-33, `RefusedLine`).
                      checking &&
                      (v.check ?? null) === null && <p aria-hidden className="mt-0.5 h-4" />
                    ))}
                  {!v.installed && !cantOpen && <RefusedLine check={v.check} />}
                  {!v.hasChecksum && (
                    <p className="text-xs text-fg-muted">No checksum is published for this file.</p>
                  )}
                </div>
                <div className="ml-auto flex shrink-0 flex-wrap items-center justify-end gap-3">
                  <CompareVariant view={view} variant={v} />
                  {v.installed ? (
                    <span className="flex items-center gap-1.5 text-sm font-medium text-success">
                      <DoneMark size={15} /> Installed
                    </span>
                  ) : cantOpen ? (
                    <Tip content={noUpdate ? noUpdate.title : CANT_OPEN.title}>
                      <span className="text-xs text-fg-muted">
                        {noUpdate ? noUpdate.short : CANT_OPEN.short}
                      </span>
                    </Tip>
                  ) : (
                    <DownloadSlot
                      variant={v}
                      main={v.label === best}
                      checking={checking}
                      starting={starting}
                      onDownload={() => void download(v)}
                    />
                  )}
                </div>
              </li>
            ))}
            {view.variants.length === 0 && (
              <li className="text-sm text-fg-muted">This repository has no GGUF model files.</li>
            )}
          </ul>
          {view.incomplete.length > 0 && (
            <p className="text-xs text-fg-muted">
              Not shown because parts are missing: <Outside text={view.incomplete.join(", ")} cap={600} />
            </p>
          )}
          {view.card && (
            <div>
              <button type="button" aria-expanded={showCard} className={`${GHOST_BUTTON} -ml-2`} onClick={() => setShowCard((s) => !s)}>
                <ChevronRight size={14} className={`transition-transform ${showCard ? "rotate-90" : ""}`} aria-hidden />
                {showCard ? "Hide model card" : "Show model card"}
              </button>
              <Reveal open={showCard}>
                <pre className="niche mt-2 max-h-64 overflow-auto rounded-xl p-3 text-xs whitespace-pre-wrap">
                  {shown(view.card, CARD_CHARS, true)}
                </pre>
              </Reveal>
            </div>
          )}
        </>
      )}
    </div>
  );
}
