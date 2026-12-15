import { useId } from "react";
import clsx from "clsx";
import { CircleSlash, Download, Heart, History, LockKeyhole, TriangleAlert } from "lucide-react";
import type { DownloadGroup } from "../../lib/types";
import { GET_MODELS, updatedWhen, VOICE } from "../../lib/words";
import { useDownloads } from "../../store/downloads";
import { useVoice } from "../../store/voice";
import { visiblePath } from "../FolderChip";
import { DownloadState, isRunning } from "../studio/DownloadState";
import { GateLine, VERDICT_STYLE, type VerdictTone } from "../studio/ModelCard";
import { CARD_OPEN_BUTTON, RESULT_CARD } from "../studio/styles";
import { Tip } from "../ui/Tip";
import { FOCUS_RING } from "../ui/styles";
import { pickModelAndFocus } from "./SuggestedModels";
import type { CantRunReason, VoiceDownloadGroup, VoiceSearchResult, VoiceVerdict } from "./types";

// A Hugging Face result in Voice's Get models (0.3.0 Task W5, design 6.3), drawn as Studio's
// result card is (studio/ModelCard.tsx: its card, heading button, figures and gate line, imported,
// not copied): the verdict badge, the repository's name and author, why a model cannot run, its
// downloads, likes and when it was updated, and its licence. The whole card opens the model's
// page (ModelDetail.tsx). A gated repository, while no Hugging Face token is saved, says so with
// *Open Settings* (Studio's gate line, which opens Settings on its Hugging Face page as Task F4's
// buttons do). While its download runs, the card shows it, then "Ready" with *Use it*.
//
// Studio's own card and badge are not used as they are: they take Studio's verdict (a picture
// model's kind, LoRAs, a hint from the name), which a voice model does not have. Their colours,
// icons and class strings are.

/** The families with one fixed voice (design 5): their verdict says "One voice". */
const ONE_VOICE = new Set(["soprano"]);

/** Why a model cannot run, in plain words. A reason this version does not know reads as the
 *  files not read: never shown as a code. */
export function reasonWords(reason: CantRunReason): string {
  return (VOICE.verdict.reasons as Record<string, string>)[reason] ?? VOICE.verdict.reasons.notRead;
}

/** Why a model cannot run, as its card and its page's foot both say it (0.3.0 VP2): the slash
 *  in red, then the reason. Files that could not be read judged nothing (its badge says "Not
 *  checked yet"): the warning's triangle in amber, as a problem to try again, never the red of a
 *  model that cannot run (Task WW4). */
export function CantRunLine(props: { reason: CantRunReason; id?: string }) {
  const unread = props.reason === "notRead";
  const Icon = unread ? TriangleAlert : CircleSlash;
  return (
    <p id={props.id} data-voice-cant-run className="flex items-start gap-1.5 text-sm text-fg-muted">
      <Icon size={14} aria-hidden className={clsx("mt-0.5 shrink-0", unread ? "text-warning" : "text-danger")} />
      {reasonWords(props.reason)}
    </p>
  );
}

/** A small pill under a result (its licence; "Gated" while whether a token is saved is not
 *  known). */
const PILL = "inline-flex max-w-full items-center gap-1 rounded-full border border-border px-2 py-0.5 text-xs text-fg-muted";

/** Whether `verdict` judged nothing: none yet (`null`), or its files could not be read (rate
 *  limited, slow, offline while they were read), which says nothing of whether it runs (Task WW3,
 *  R3-23). */
export function notJudged(verdict: VoiceVerdict | null): boolean {
  return verdict === null || (verdict.kind === "cantRun" && verdict.reason === "notRead");
}

/** A verdict in the design's words (6.3): "Works in Voice · Clones voices", "Works in Voice ·
 *  Built-in voices", "Works in Voice · One voice", "Should work in Voice · not tried yet",
 *  "Can't run in Voice", and "Not checked yet" while its files are not read (`notJudged`). */
export function verdictWords(verdict: VoiceVerdict | null): string {
  if (verdict === null || notJudged(verdict)) return VOICE.verdict.notChecked;
  if (verdict.kind === "cantRun") return VOICE.verdict.cantRun;
  if (!verdict.tried) return VOICE.verdict.untried;
  const does = verdict.clones ? VOICE.verdict.clones : ONE_VOICE.has(verdict.family) ? VOICE.verdict.oneVoice : VOICE.verdict.builtIn;
  return `${VOICE.verdict.works}${VOICE.verdict.joiner}${does}`;
}

/** The verdict as Studio's badge draws one: filled for what was read and run, lighter (dashed)
 *  for a family not tried yet and for files not read yet, or that could not be read (its tooltip
 *  says so), red for a model that cannot run (its reason is its tooltip). */
export function VerdictBadge(props: { verdict: VoiceVerdict | null }) {
  const { verdict } = props;
  const unknown = notJudged(verdict);
  const tone: VerdictTone = verdict === null || unknown ? "unknown" : verdict.kind === "cantRun" ? "cantRun" : "works";
  const exact = verdict !== null && !unknown && (verdict.kind === "cantRun" || verdict.tried);
  const style = VERDICT_STYLE[tone];
  const Icon = style.icon;
  const tip =
    verdict === null
      ? VOICE.verdict.notCheckedTip
      : verdict.kind === "cantRun"
        ? reasonWords(verdict.reason)
        : verdict.tried
          ? null
          : VOICE.verdict.untriedTip;
  const badge = (
    <span
      data-voice-verdict={tone}
      data-exact={exact}
      tabIndex={tip === null ? undefined : 0}
      // The design's words are never cut: on a narrow card the longest ("Should work in Voice ·
      // not tried yet") goes onto a second line, and the pill's ends stay round.
      className={clsx(
        "inline-flex max-w-full items-start gap-1.5 rounded-[0.8125rem] border px-2.5 py-0.5 text-sm font-medium",
        exact ? style.exact : ["border-dashed", style.hint],
        tip !== null && FOCUS_RING,
      )}
    >
      <Icon size={14} aria-hidden className="mt-[3px] shrink-0" />
      <span className="min-w-0">{verdictWords(verdict)}</span>
    </span>
  );
  return tip === null ? badge : <Tip content={tip}>{badge}</Tip>;
}

/** The download a repository's card and page show: the voice model download of its files that
 *  runs, else one that finished while Voice followed it (`done`, until the model is used);
 *  `null` otherwise. */
export function repoDownload(groups: readonly VoiceDownloadGroup[], done: readonly string[], repo: string): DownloadGroup | null {
  const mine = groups.filter((g) => g.repo === repo && g.voiceModelId != null);
  return mine.find(isRunning) ?? mine.find((g) => g.status === "done" && done.includes(g.id)) ?? null;
}

/** The download `repo`'s card and page show, and the model *Use it* picks once it is listed as
 *  installed (`null` before). */
export function useRepoDownload(repo: string): { group: DownloadGroup | null; usable: string | null } {
  const done = useVoice((s) => s.doneDownloads);
  const group = useDownloads((s) => repoDownload(s.groups, done, repo));
  const modelId = (group as VoiceDownloadGroup | null)?.voiceModelId ?? null;
  const installed = useVoice((s) => modelId !== null && (s.models?.installed.some((m) => m.id === modelId) ?? false));
  return { group, usable: installed ? modelId : null };
}

/** A Hugging Face result. `tokenSaved`: whether a Hugging Face token is saved (`null` while not
 *  known). Its verdict is the page's once the page was read this session, and its files were. */
export function ResultCard(props: { result: VoiceSearchResult; tokenSaved: boolean | null; onOpen(): void }) {
  const { result } = props;
  const page = useVoice((s) => s.repos[result.repo] ?? null);
  const { group, usable } = useRepoDownload(result.repo);
  const reasonId = useId();
  // A page whose files could not be read judged nothing: the card keeps its own verdict (R3-23).
  const verdict = page && !notJudged(page.verdict) ? page.verdict : result.verdict;
  // Why it cannot run, once that was judged.
  const cantRun = verdict !== null && verdict.kind === "cantRun" && !notJudged(verdict) ? verdict.reason : null;
  // A name from Hugging Face can hold any character: shown with invisible ones as codes.
  const repo = visiblePath(result.repo);
  const slash = repo.indexOf("/");
  const name = slash < 0 ? repo : repo.slice(slash + 1);
  const author = slash < 0 ? "" : repo.slice(0, slash);
  const updated = result.updated === null ? Number.NaN : Date.parse(result.updated);
  // Gated: the full line, with *Open Settings*, once it is known no token is saved; a plain
  // "Gated" pill while that is not known yet (nothing to press that may not be needed).
  const gatedRepo = page?.gated ?? result.gated;
  const gated = gatedRepo && props.tokenSaved === false;
  return (
    <article aria-label={repo} data-voice-result-card className={RESULT_CARD}>
      {/* Above the button's area, so its tooltip shows on hover too. */}
      <div className="relative z-10 self-start">
        <VerdictBadge verdict={verdict} />
      </div>
      <div className="min-w-0">
        <h3 className="text-[0.9375rem] leading-snug font-semibold">
          {/* The whole card opens the result: the button's area covers it. */}
          <button
            type="button"
            aria-label={repo}
            aria-describedby={cantRun !== null ? reasonId : undefined}
            onClick={(e) => {
              // Focused first (WebKit does not focus a pressed button), so focus returns here
              // as the page closes.
              e.currentTarget.focus();
              props.onOpen();
            }}
            className={CARD_OPEN_BUTTON}
          >
            <bdi dir="ltr">{name}</bdi>
          </button>
        </h3>
        {author !== "" && (
          <p className="truncate text-sm text-fg-muted">
            <bdi dir="ltr">{author}</bdi>
          </p>
        )}
      </div>
      {cantRun !== null && <CantRunLine id={reasonId} reason={cantRun} />}
      <p className="mt-auto flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-fg-muted">
        <span className="inline-flex items-center gap-1">
          <Download size={12} aria-hidden />
          {GET_MODELS.downloads(result.downloads)}
        </span>
        <span className="inline-flex items-center gap-1">
          <Heart size={12} aria-hidden />
          {GET_MODELS.likes(result.likes)}
        </span>
        {Number.isFinite(updated) && (
          <span className="inline-flex items-center gap-1">
            <History size={12} aria-hidden />
            {GET_MODELS.updated(updatedWhen(updated))}
          </span>
        )}
      </p>
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <span data-voice-licence={result.licence === null ? "none" : "named"} className={PILL}>
          <span className="truncate">
            <bdi dir="ltr">{result.licence === null ? VOICE.result.noLicence : VOICE.result.licence(visiblePath(result.licence))}</bdi>
          </span>
        </span>
        {gatedRepo && props.tokenSaved === null && !group && (
          <span data-voice-gated className={PILL}>
            <LockKeyhole size={11} aria-hidden className="shrink-0" />
            {VOICE.result.gated}
          </span>
        )}
      </div>
      {gated && !group && <GateLine problem="hf_needs_token" repo={result.repo} />}
      {group && (
        // Above the heading button's area, so its buttons can be pressed.
        <div className="relative z-10 border-t border-border pt-2.5">
          <DownloadState group={group} name={name} onUse={usable !== null ? () => pickModelAndFocus(usable) : undefined} />
        </div>
      )}
    </article>
  );
}
