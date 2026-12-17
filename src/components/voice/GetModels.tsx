import { useId, useRef, useState } from "react";
import { ArrowLeft, CircleAlert, CloudOff, FilePlus2, Hourglass, RotateCw, Sparkles, TrendingUp } from "lucide-react";
import type { ErrorInfo } from "../../lib/types";
import { VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useDictate } from "../../store/dictate";
import { SEARCH_MAX_CHARS, useVoice } from "../../store/voice";
import { Quiet, Section } from "../studio/GetModels";
import { HardwareStrip } from "../models/HardwareStrip";
import { useTokenSaved } from "../studio/ModelCard";
import { SearchBox } from "../studio/ModelSearch";
import { MODEL_GRID, SECONDARY_BUTTON } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";
import { DictateSection } from "./DictateCard";
import { GetModelsWhy } from "./EmptyStates";
import { ResultCard } from "./ModelCard";
import { ModelDetail } from "./ModelDetail";
import { SuggestedModels } from "./SuggestedModels";
import type { VoiceSearchResult } from "./types";

// Voice's Get models (Task W1: the suggested models; Task W5, design 6.3: its search, a model's
// page and *Add a model file*), a full view drawn as Studio's is, with Studio's sections, search
// field, grid and cards' styles imported (studio/GetModels.tsx, studio/ModelSearch.tsx):
// - the header: Back (focus goes to the top bar's *Get models*), *Add a model file*, the title;
// - the search field, which asks Hugging Face only on Search or Enter, and says first that the
//   words go to huggingface.co. Emptying it goes back to the suggested models;
// - without a query, the suggested models; with one, "Found on Hugging Face": the results as
//   cards (ModelCard.tsx), "Searching…" while asked, or that nothing was found. Each search
//   counts, so an older answer never takes a newer one's place, and one asked before the field
//   was emptied is dropped. Hugging Face limiting requests or not reached is one plain line, in
//   the backend's words, with *Try again*: never an empty list that looks like "no models";
// - a full repository id ("owner/name") also opens its page (ModelDetail.tsx) as it is asked.

/** A full Hugging Face repository id: an owner, a slash, a name, no spaces. */
const REPO_ID = /^[A-Za-z0-9][\w.-]*\/[A-Za-z0-9][\w.-]*$/;

/** What the search gave: nothing asked yet (`query` ""), on its way, its results, or why it
 *  could not ask; `n` counts the searches, so each one's answer is its own line. */
type Asked = { n: number; query: string; results: VoiceSearchResult[] | null; error: ErrorInfo | null };

/** Get models, Voice's full view; VoiceView draws it while `getModelsOpen`. */
export function GetModelsView() {
  // The hint points at the speech model above while it is offered and not on this computer.
  const hasSpeech = useDictate((s) => s.status?.offer != null && s.status.installed == null);
  const titleId = useId();
  const sendsId = useId();
  const showGetModels = useVoice((s) => s.showGetModels);
  const showAddFiles = useVoice((s) => s.showAddFiles);
  const [asked, setAsked] = useState<Asked>({ n: 0, query: "", results: null, error: null });
  // Counts the searches (and the field emptied): only the newest one's answer is shown.
  const seq = useRef(0);
  const gated = asked.results?.some((r) => r.gated) ?? false;
  const tokenSaved = useTokenSaved(gated);

  const back = () => {
    document.querySelector<HTMLElement>("[data-voice-get-models-button]")?.focus();
    showGetModels(false);
  };

  /** Asks Hugging Face for `text` ("" goes back to the suggested models, and asks nothing). */
  function ask(text: string) {
    const mine = ++seq.current;
    setAsked({ n: mine, query: text, results: null, error: null });
    if (text === "") return;
    useVoice
      .getState()
      .search(text)
      .then(
        (results) => mine === seq.current && setAsked({ n: mine, query: text, results, error: null }),
        (e: unknown) => mine === seq.current && setAsked({ n: mine, query: text, results: null, error: toErrorInfo(e) }),
      );
  }

  function onSearch(text: string) {
    ask(text);
    if (REPO_ID.test(text)) void useVoice.getState().openRepo(text);
  }

  return (
    <section
      aria-labelledby={titleId}
      data-voice-get-models
      className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-6 pt-5 pb-10 max-sm:px-4"
    >
      {/* Not a <header>: the top bar is Voice's one banner. */}
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <button
            type="button"
            onClick={back}
            className={`-ml-2 inline-flex h-8 items-center gap-1.5 rounded-lg px-2 text-sm text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
          >
            <ArrowLeft size={16} aria-hidden />
            {VOICE.getModels.back}
          </button>
          <div className="ml-auto">
            <button
              type="button"
              data-voice-add-files-button
              onClick={() => showAddFiles(true)}
              className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
            >
              <FilePlus2 size={15} aria-hidden className="text-fg-muted" />
              {VOICE.add.title}
            </button>
          </div>
        </div>
        <div className="flex flex-col gap-1">
          <h2 id={titleId} className="text-view-title">
            {VOICE.getModels.title}
          </h2>
          <p className="text-sm text-fg-muted">{VOICE.getModels.subtitle}</p>
          <GetModelsWhy />
        </div>
        <HardwareStrip />
      </div>
      <div className="flex flex-col gap-2">
        <SearchBox
          label={VOICE.search.label}
          placeholder={VOICE.search.placeholder}
          button={VOICE.search.search}
          describedBy={sendsId}
          maxLength={SEARCH_MAX_CHARS}
          onSearch={onSearch}
        />
        <p id={sendsId} className="text-meta">
          {VOICE.search.sends}
        </p>
      </div>
      {asked.query === "" ? (
        <>
          {/* [0.4.0 B2] The speech model, for speaking instead of typing: first, so the person
              who wants to speak finds it before the voices. */}
          <DictateSection />
          <Section title={VOICE.getModels.suggested} icon={Sparkles} note={hasSpeech ? VOICE.getModels.suggestedHint : undefined}>
            <SuggestedModels />
          </Section>
        </>
      ) : (
        <Section title={VOICE.search.results} icon={TrendingUp}>
          {asked.error !== null ? (
            <Unreachable error={asked.error} onRetry={() => ask(asked.query)} />
          ) : asked.results === null ? (
            <Quiet status>{VOICE.search.searching}</Quiet>
          ) : asked.results.length === 0 ? null : (
            <div className={MODEL_GRID}>
              {asked.results.map((result) => (
                <ResultCard
                  key={result.repo}
                  result={result}
                  tokenSaved={tokenSaved}
                  onOpen={() => void useVoice.getState().openRepo(result.repo)}
                />
              ))}
            </div>
          )}
          {/* A search's answer, said as it comes (Task WW3, R3-24): how many it found, or that it
              found none (also what the page shows). There, empty, while each search is asked;
              last, so its room is under all else. Task WW4: with the words searched for, and a
              new line for each search (its key), so each answer is said once, also one that
              found as many as the search before it. */}
          <div aria-live="polite">
            {asked.error === null && asked.results !== null &&
              (asked.results.length === 0 ? (
                <Quiet key={asked.n}>
                  {/* Words of up to 200 characters with no space break at the column's edge. */}
                  <span className="[overflow-wrap:anywhere]">{VOICE.search.none(asked.query)}</span>
                </Quiet>
              ) : (
                <span key={asked.n} className="sr-only">
                  {VOICE.search.found(asked.results.length, asked.query)}
                </span>
              ))}
          </div>
        </Section>
      )}
      <ModelDetail />
    </section>
  );
}

/** Why the search could not ask, as one plain line in the backend's words, with *Try again*. */
function Unreachable(props: { error: ErrorInfo; onRetry(): void }) {
  const { error } = props;
  const Icon = error.code === "network" ? CloudOff : error.code === "hf_rate_limited" ? Hourglass : CircleAlert;
  const line = error.nextStep === "" ? error.message : `${error.message} ${error.nextStep}`;
  return (
    <div data-voice-search-error={error.code} className="flex flex-wrap items-center gap-x-4 gap-y-2">
      <p role="status" className="flex min-w-0 items-start gap-2 text-sm text-fg-muted">
        <Icon size={16} aria-hidden className="mt-0.5 shrink-0" />
        <span>{line}</span>
      </p>
      <button type="button" onClick={props.onRetry} className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}>
        <RotateCw size={14} aria-hidden />
        {VOICE.search.tryAgain}
      </button>
    </div>
  );
}
