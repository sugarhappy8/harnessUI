import { useEffect, useId, useState, type ReactNode } from "react";
import { RadioGroup } from "radix-ui";
import clsx from "clsx";
import { CircleCheck, RotateCw } from "lucide-react";
import type { ErrorInfo } from "../../lib/types";
import { MODEL_DETAIL, VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useVoice } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { visiblePath } from "../FolderChip";
import { GateLine, TONE_DOT, useTokenSaved } from "../studio/ModelCard";
import { ActionBar, ChoiceBody, FilesLink, RadioMark, Summary, TILE, TILES, Why, type TileLayout } from "../studio/ModelDetail";
import { Licences, Section } from "../studio/PlanParts";
import { SECONDARY_BUTTON } from "../studio/styles";
import type { Gate } from "../studio/types";
import { SlideOver } from "../ui/SlideOver";
import { FOCUS_RING } from "../ui/styles";
import { CantRunLine, useRepoDownload, VerdictBadge } from "./ModelCard";
import { pickModelAndFocus } from "./SuggestedModels";
import type { VoiceDownloadGroup, VoicePair, VoiceRepoDetail } from "./types";

// A voice model's page (0.3.0 Task W5, design 6.3): the detail panel of Voice's Get models, drawn
// with Studio's (studio/ModelDetail.tsx: its slide-over, summary, tiles, licences and action bar,
// imported, not copied). It opens on a result's card, or on a full repository id typed in the
// search, and shows what was read of the repository this session at once while it is read again
// (the store's `openRepo`). Then: the verdict, who published it and a link to its files; the pairs
// of files the backend found (a model file and its speech part, downloaded together), each with
// its size and its fit here, the backend's choice picked and changeable; the licence; and at the
// foot the total and Download. A model that cannot run never offers Download: its reason stands
// where Download would be (with *Try again* for files that could not be read). One that may not
// fit says so as a warning, and keeps Download (design 9.2: a warning, never a refusal). While its
// download runs, the foot shows it with Pause and Cancel, then "Ready" with *Use it*; installed,
// "Installed" with *Use it*. A gated repository says what it needs, with *Open Settings* (or the
// model's page for its terms), and is read again once Settings closes.
//
// Studio's own page is not used as it is: it plans a picture model's parts and its file list,
// which a voice model (always two files, chosen as a pair) does not have.

/** The fit dot's colour of a pair: green when it fits, amber when only just, red when it may
 *  not fit, and grey while not known. */
const FIT_DOT: Record<VoicePair["fit"], string> = {
  comfortable: TONE_DOT.green,
  tight: TONE_DOT.amber,
  tooBig: TONE_DOT.red,
  unknown: "bg-border-strong",
};

/** A repository's licence alone is shown; it has no gate of its own to say beside it (a gated
 *  repository's line says what it needs). */
const NO_GATE: Gate = { mode: "none", collects: [] };

/** A file's name from its path, on any system. */
function nameOf(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Whether an error is a gated repository's: no token saved, or the model's terms not accepted. */
function gateCode(e: ErrorInfo | null): "hf_needs_token" | "hf_needs_terms" | null {
  return e?.code === "hf_needs_token" || e?.code === "hf_needs_terms" ? e.code : null;
}

/** What a gated repository needs: Studio's gate line (*Open Settings* for a token, the model's
 *  page for its terms), with *Try again* for the terms (accepted on Hugging Face, nothing in the
 *  app says so). */
function Gate(props: { problem: "hf_needs_token" | "hf_needs_terms"; repo: string; wide?: boolean }) {
  return (
    <div className={clsx("flex flex-col gap-2", props.wide ? "items-stretch" : "items-start")}>
      <GateLine problem={props.problem} repo={props.repo} size="sm" />
      {props.problem === "hf_needs_terms" && (
        <div>
          <TryAgain repo={props.repo} />
        </div>
      )}
    </div>
  );
}

/** *Try again*: the repository is read again. */
function TryAgain(props: { repo: string }) {
  return (
    <button
      type="button"
      onClick={() => void useVoice.getState().refreshRepo(props.repo)}
      className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
    >
      <RotateCw size={14} aria-hidden className="text-fg-muted" />
      {VOICE.detail.tryAgain}
    </button>
  );
}

/** The page of the store's `detail`, in a SlideOver over the right half titled by the
 *  repository; closed while there is none. */
export function ModelDetail() {
  const detail = useVoice((s) => s.detail);
  const page = useVoice((s) => (s.detail === null ? null : (s.repos[s.detail] ?? null)));
  const detailError = useVoice((s) => s.detailError);
  const closeRepo = useVoice((s) => s.closeRepo);
  const gate = gateCode(detailError);
  const unread = page !== null && page.verdict.kind === "cantRun" && page.verdict.reason === "notRead";
  // Whether a Hugging Face token is saved: asked while a gated repository is shown.
  const tokenSaved = useTokenSaved(detail !== null && (gate !== null || (page?.gated ?? false)));
  const needsToken = gate === "hf_needs_token" || (page !== null && page.gated && unread && tokenSaved !== true);
  // What the page's own foot says of a gate (a gated repository whose files were not read).
  const pageGate = page !== null && page.gated && unread && tokenSaved !== null ? (tokenSaved ? "hf_needs_terms" : "hf_needs_token") : null;
  // A page read before and refused when read again: what it needs is said over the page.
  const over = page !== null && gate !== null && gate !== pageGate ? gate : null;

  // Settings closed (a token may have been saved there): a repository that could not be read
  // for want of one is read again.
  useEffect(() => {
    if (detail === null || !needsToken) return;
    const closed = () => void useVoice.getState().refreshRepo(detail);
    window.addEventListener("app:settings-closed", closed);
    return () => window.removeEventListener("app:settings-closed", closed);
  }, [detail, needsToken]);

  return (
    <SlideOver open={detail !== null} onOpenChange={(open) => !open && closeRepo()} title={detail === null ? "" : visiblePath(detail)} width="half">
      {detail !== null && (
        <div className="flex min-h-full flex-col gap-4">
          {detailError && gate === null && (
            <ErrorBanner error={detailError} action={{ label: VOICE.detail.tryAgain, onClick: () => void useVoice.getState().refreshRepo(detail) }} />
          )}
          {/* A page read before and refused when read again (0.3.0 VP2): what it needs, over the
              page as it was read, unless the page's foot says it already. */}
          {over !== null && <Gate problem={over} repo={detail} wide />}
          {page !== null ? (
            <RepoPage
              key={`${page.repo}@${page.revision}`}
              page={page}
              tokenSaved={tokenSaved}
              tokenRefused={over === "hf_needs_token"}
            />
          ) : gate !== null ? (
            <GatedPage repo={detail} problem={gate} />
          ) : (
            !detailError && (
              <p role="status" className="text-sm text-fg-muted">
                {MODEL_DETAIL.reading}
              </p>
            )
          )}
        </div>
      )}
    </SlideOver>
  );
}

/** A repository Hugging Face would not let be read: what it is as far as that goes (its files
 *  not checked, who published it, a link to its files), then at once what it needs and one line
 *  on why nothing more is shown (0.3.0 VP2: no foot far below an empty body). */
function GatedPage(props: { repo: string; problem: "hf_needs_token" | "hf_needs_terms" }) {
  const slash = props.repo.indexOf("/");
  return (
    <div className="flex flex-col gap-4">
      <Summary
        badge={<VerdictBadge verdict={null} />}
        by={slash < 0 ? "" : visiblePath(props.repo.slice(0, slash))}
        summary={null}
        note={null}
        link={<FilesLink repo={{ repo: props.repo, commit: "main" }} />}
      />
      <GateLine problem={props.problem} repo={props.repo} size="sm" />
      <p className="text-sm text-fg-muted">{VOICE.detail.gatedBody}</p>
      {props.problem === "hf_needs_terms" && (
        <div>
          <TryAgain repo={props.repo} />
        </div>
      )}
    </div>
  );
}

/** A repository read: its verdict, its pairs of files, its licence, and its foot. Task FW1:
 *  `tokenRefused` while reading it again was refused for want of a token (the line over the
 *  page says so): its download would be refused too, so Download is off, with a shorter reason
 *  (Task VB). */
function RepoPage(props: { page: VoiceRepoDetail; tokenSaved: boolean | null; tokenRefused: boolean }) {
  const { page } = props;
  const downloadRepo = useVoice((s) => s.downloadRepo);
  const { group: repoGroup, usable } = useRepoDownload(page.repo);
  // The pair the person chose (`null`: the backend's choice), a download on its way, and why
  // the last one did not start. Task WW4 (P-11): the page opens on the pair whose download its
  // card shows (running, or Ready), so the two never seem to disagree; else on the backend's.
  const [picked, setPicked] = useState<number | null>(() => {
    const at = repoGroup === null ? -1 : page.pairs.findIndex((p) => namesPair(repoGroup, p));
    return at < 0 ? null : at;
  });
  const [starting, setStarting] = useState(false);
  const [problem, setProblem] = useState<ErrorInfo | null>(null);
  const index = picked ?? page.chosen ?? 0;
  const pair = page.pairs[index] ?? page.pairs[0] ?? null;
  // Task WW1 (R2-14): a finished download of another pair of the repository is not this pair's,
  // which keeps its Download. One still on its way shows on every pair, so a second is not
  // started beside it.
  const group = repoGroup !== null && repoGroup.status === "done" && !ofPair(repoGroup, pair) ? null : repoGroup;
  // Task WW1 (R2-14): the model installed from the pair chosen, only that pair's: another pair
  // of the repository installed leaves this one its Download.
  const installedId = pair?.installedId ?? null;
  // Installed while the models list still holds it: a model deleted since the page was read is
  // not (its Download is offered again).
  const listed = useVoice((s) => installedId !== null && (s.models?.installed.some((m) => m.id === installedId) ?? false));
  // And not the model Voice speaks with now (*Use it* would do what has happened).
  const installedHere = useVoice((s) => listed && installedId !== s.modelId);
  const works = page.verdict.kind === "works";
  const unread = page.verdict.kind === "cantRun" && page.verdict.reason === "notRead";
  // A gated repository whose files could not be read: for want of a token, or (with one saved)
  // of the model's terms accepted. Not said before it is known whether a token is saved.
  const gate = page.gated && unread && props.tokenSaved !== null ? (props.tokenSaved ? "hf_needs_terms" : "hf_needs_token") : null;
  const refused = gateCode(problem);
  const slash = page.repo.indexOf("/");

  function download() {
    if (pair === null) return;
    setStarting(true);
    setProblem(null);
    downloadRepo(page.repo, page.revision, pair.backbone, pair.mmproj)
      .catch((e: unknown) => setProblem(toErrorInfo(e)))
      .finally(() => setStarting(false));
  }

  // What stands where Download would be: why a model that cannot run cannot (or what a gated
  // one needs); nothing for a model that can, whose Download is there.
  let instead: ReactNode | undefined;
  if (page.verdict.kind === "cantRun") {
    instead =
      gate !== null ? (
        <Gate problem={gate} repo={page.repo} />
      ) : (
        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
          {/* As the card says it (0.3.0 VP2): one look for why a model cannot run. */}
          <CantRunLine reason={page.verdict.reason} />
          {unread && <TryAgain repo={page.repo} />}
        </div>
      );
  } else if (pair === null) {
    instead = <Why>{VOICE.detail.noPairs}</Why>;
  }

  // A model that cannot run, with no files to choose and no licence named, has nothing between
  // its summary and its foot (0.3.0 VP2): the foot follows the summary, as a gated page's line does.
  const body = page.pairs.length > 0 || page.licence !== null || page.verdict.kind !== "cantRun";

  return (
    // With a body, it fills the panel, so its foot sits at the bottom of a short page.
    <div className={clsx("flex flex-col gap-6", body && "flex-1")}>
      <Summary
        badge={<VerdictBadge verdict={page.verdict} />}
        by={slash < 0 ? "" : visiblePath(page.repo.slice(0, slash))}
        summary={null}
        note={null}
        link={<FilesLink repo={{ repo: page.repo, commit: page.revision }} />}
      />
      {page.pairs.length > 0 && <Pairs pairs={page.pairs} value={index} onChange={setPicked} />}
      <Licences
        licences={page.licence ? [page.licence] : []}
        kind={null}
        gate={NO_GATE}
        pageRepo={page.repo}
        engineBytes={null}
        engineLicence=""
        // A model that cannot run is not offered (0.3.0 VP2): a warning about its licence would
        // only alarm. A licence it names is still shown.
        none={page.verdict.kind === "cantRun" ? undefined : MODEL_DETAIL.noLicence}
      />
      <ActionBar
        total={works && pair !== null ? pair.sizeBytes : null}
        warnings={works && pair?.fit === "tooBig" ? [VOICE.detail.tooBig] : []}
        why={
          refused !== null ? (
            <GateLine problem={refused} repo={page.repo} size="sm" />
          ) : props.tokenRefused ? (
            // Shorter than the line over the page, which says the whole sentence (Task VB).
            <Why>{VOICE.detail.needsToken}</Why>
          ) : null
        }
        off={props.tokenRefused}
        busy={starting}
        planning={false}
        installed={listed}
        group={group}
        name={visiblePath(pair ? nameOf(pair.backbone) : page.repo)}
        onUse={
          group !== null
            ? usable !== null
              ? () => pickModelAndFocus(usable)
              : undefined
            : installedHere && installedId !== null
              ? () => pickModelAndFocus(installedId)
              : undefined
        }
        error={refused === null ? problem : null}
        onDismiss={() => setProblem(null)}
        onDownload={download}
        instead={instead}
      />
    </div>
  );
}

/** Whether `group` downloads `pair`'s two files; a group that does not name its files may. */
function ofPair(group: VoiceDownloadGroup, pair: VoicePair | null): boolean {
  if (group.voiceBackbone == null) return true;
  return pair !== null && group.voiceBackbone === pair.backbone && group.voiceMmproj === pair.mmproj;
}

/** Whether `group` names `pair`'s two files as the ones it downloads. */
function namesPair(group: VoiceDownloadGroup, pair: VoicePair): boolean {
  return group.voiceBackbone === pair.backbone && group.voiceMmproj === pair.mmproj;
}

/** *Files*: one tile per pair (a radio group; one pair alone is shown as chosen), each with its
 *  label, its size and its fit here; under them, the chosen pair's two files. */
function Pairs(props: { pairs: VoicePair[]; value: number; onChange(index: number): void }) {
  const id = useId();
  const chosen = props.pairs[props.value] ?? props.pairs[0]!;
  // As Studio lays its tiles out: three to a row while each is named by a short label, two once
  // one is longer, and one alone across the row.
  const layout: TileLayout = props.pairs.length === 1 ? "alone" : props.pairs.some((p) => p.label.length > 9) ? "wide" : "narrow";
  const body = (pair: VoicePair, mark: ReactNode) => {
    const label = visiblePath(pair.label);
    return (
      <ChoiceBody
        choice={{
          value: pair.backbone,
          label,
          sizeBytes: pair.sizeBytes,
          fit: { dot: FIT_DOT[pair.fit] ?? FIT_DOT.unknown, words: VOICE.detail.fit[pair.fit] ?? VOICE.detail.fit.unknown },
          best: false,
        }}
        name={label}
        under=""
        mark={mark}
      />
    );
  };
  return (
    <Section title={VOICE.detail.files} labelId={id} note={<p className="text-sm text-fg-muted">{VOICE.detail.filesNote}</p>}>
      {props.pairs.length > 1 ? (
        <RadioGroup.Root
          aria-labelledby={id}
          value={String(props.value)}
          onValueChange={(v) => props.onChange(Number(v))}
          data-tiles={layout}
          className={TILES[layout]}
        >
          {props.pairs.map((pair, i) => (
            <RadioGroup.Item key={`${pair.backbone}|${pair.mmproj}`} value={String(i)} className={`${TILE} hover:border-border-strong ${FOCUS_RING}`}>
              {body(pair, <RadioMark />)}
            </RadioGroup.Item>
          ))}
        </RadioGroup.Root>
      ) : (
        <div data-tiles={layout} className={TILES[layout]}>
          <div data-state="checked" className={TILE}>
            {body(chosen, <CircleCheck size={16} aria-hidden className="shrink-0 text-accent" />)}
          </div>
        </div>
      )}
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5 text-xs text-fg-muted">
        <dt>{VOICE.detail.model}</dt>
        <dd className="truncate" title={visiblePath(chosen.backbone)}>
          <bdi dir="ltr">{visiblePath(chosen.backbone)}</bdi>
        </dd>
        <dt>{VOICE.detail.speech}</dt>
        <dd className="truncate" title={visiblePath(chosen.mmproj)}>
          <bdi dir="ltr">{visiblePath(chosen.mmproj)}</bdi>
        </dd>
      </dl>
    </Section>
  );
}
