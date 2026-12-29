import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import clsx from "clsx";
import { ArrowRight, AudioLines, CircleCheck, Download, Languages, Loader2, Square, Volume2 } from "lucide-react";
import { formatBytes } from "../../lib/format";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import { STUDIO_DOWNLOADS, VOICE, VOICE_D8, VOICE_POLISH } from "../../lib/words";
import { useDownloads } from "../../store/downloads";
import { playbackEnded, playbackStarted, useVoice, voiceProblem, voicesUnsure } from "../../store/voice";
import { DownloadState, isRunning } from "../studio/DownloadState";
import { LicenceBadge } from "../studio/ModelCard";
import { MODEL_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";
import type { SuggestedVoiceModel, Voice, VoiceChoice, VoiceDownloadGroup, VoiceModel } from "./types";

// The suggested voice models as cards (0.3.0 Task W1, design 6.1 and 6.3), drawn as Get models'
// cards in Studio are (studio/ModelCard.tsx): the model's name and where it comes from, what it
// is for, its voices and languages as the catalog words them (in the accent for a model that
// clones), its licence badge, its size, and one Download. While it downloads, the card shows the
// download as Studio shows one (studio/DownloadState.tsx): how far it got, its bar, Pause or
// Resume and Cancel, which are the app's own download commands; once done, "Ready" with *Use
// it*. A model already on this computer says "Installed", with *Use it*; the one Voice speaks
// with now says "In use", with nothing to press. Shown under "Get a
// voice model" while no model is chosen, and in Get models.

const NONE: SuggestedVoiceModel[] = [];

/** The cards' grid: Get models' grid in Studio (`MODEL_GRID`) with wider columns, so the four
 *  suggested models sit as two rows of two (not three and one), and one column when narrow. */
const SUGGESTED_GRID = "grid grid-cols-[repeat(auto-fill,minmax(min(100%,20rem),1fr))] gap-3";

/** The download a suggested model's card shows: the one running, else one that finished while
 *  Voice followed it (`done`, the store's `doneDownloads`, until the model is used); `null`
 *  otherwise (never started, cancelled, or finished before this session). */
export function shownDownload(
  groups: readonly VoiceDownloadGroup[],
  done: readonly string[],
  model: SuggestedVoiceModel,
): DownloadGroup | null {
  const mine = groups.filter(
    (g) =>
      (model.downloadGroup !== null && g.id === model.downloadGroup) ||
      (model.installedId !== null && g.voiceModelId === model.installedId),
  );
  return mine.find(isRunning) ?? mine.find((g) => g.status === "done" && done.includes(g.id)) ?? null;
}

/** *Use it*: installed model `id` is the one Voice speaks with, Get models closes, and the
 *  cursor is in the text box, ready for words. */
export function pickModelAndFocus(id: string) {
  useVoice.getState().pickModel(id);
  requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-voice-text")));
}

/** A small pill: a model's voices, its languages. */
function Pill(props: { children: ReactNode; accent?: boolean }) {
  return (
    <span
      className={clsx(
        "inline-flex max-w-full items-center gap-1 rounded-full px-2 py-0.5 text-xs",
        props.accent ? "bg-accent/10 font-medium text-accent" : "chip text-fg",
      )}
    >
      {props.children}
    </span>
  );
}

const ACTION = `${PRIMARY_BUTTON} inline-flex items-center gap-1.5 disabled:opacity-60 ${FOCUS_RING}`;
const QUIET_ACTION = `${SECONDARY_BUTTON} inline-flex items-center gap-1.5 font-medium`;
const SAMPLE_ACTION = `${SECONDARY_BUTTON} inline-flex items-center gap-1.5 text-xs disabled:opacity-60 ${FOCUS_RING}`;

/** What the banner was given when a suggested model's download last could not start. */
let refusedStart: ErrorInfo | null = null;
let sampleSeq = 0;

/** The voice a sample of `model` is spoken in: the model's own, else (a model that clones and has
 *  none) one of the person's: the one chosen in Voice, or their first. `null` with none of either. */
function sampleVoice(model: VoiceModel | null, chosen: VoiceChoice, voices: readonly Voice[]): VoiceChoice | null {
  const own: VoiceChoice = { kind: "default" };
  if (model === null || voiceProblem(own, voices, model) === null) return own;
  if (voiceProblem(chosen, voices, model) === null) return chosen;
  return voices[0] ? { kind: "own", voiceId: voices[0].id } : null;
}

/** One suggested model. */
function SuggestedCard(props: {
  model: SuggestedVoiceModel;
  topPick?: boolean;
  /** Its Download is the page's main action: the first model's, as on Models' recommended cards. */
  main?: boolean;
}) {
  const { model } = props;
  const nameId = useId();
  const done = useVoice((s) => s.doneDownloads);
  const download = useDownloads((s) => shownDownload(s.groups, done, model));
  const [starting, setStarting] = useState(false);
  const [sampleState, setSampleState] = useState<"idle" | "loading" | "playing">("idle");
  const sampleAudio = useRef<HTMLAudioElement | null>(null);
  const sampleUrl = useRef<string | null>(null);
  const sampleReq = useRef<string | null>(null);
  const sampleListener = useRef<(() => void) | null>(null);
  const installedId = model.installedId;
  // The model Voice speaks with now: *Use it* would do what has happened already.
  const inUse = useVoice((s) => installedId !== null && s.modelId === installedId);
  const installed = useVoice((s) => s.models?.installed.find((m) => m.id === installedId) ?? null);
  // Nothing to hear from a model with no voice of its own while the person has made none.
  const canSample = useVoice((s) => installedId !== null && sampleVoice(installed, s.voice, s.voices) !== null);

  const haltSample = useCallback(() => {
    if (sampleReq.current !== null) {
      void useVoice.getState().cancelSpeak(sampleReq.current).catch(() => undefined);
      sampleReq.current = null;
    }
    if (sampleAudio.current) {
      const a = sampleAudio.current;
      if (sampleListener.current) {
        a.removeEventListener("ended", sampleListener.current);
        a.removeEventListener("error", sampleListener.current);
        sampleListener.current = null;
      }
      a.pause();
      sampleAudio.current = null;
    }
    if (sampleUrl.current) {
      URL.revokeObjectURL(sampleUrl.current);
      sampleUrl.current = null;
    }
    setSampleState("idle");
  }, []);

  const stopSample = useCallback(() => {
    haltSample();
    playbackEnded(haltSample);
  }, [haltSample]);

  useEffect(() => () => stopSample(), [stopSample]);

  async function toggleSample() {
    if (sampleState !== "idle") {
      stopSample();
      return;
    }
    if (installedId === null) return;
    const reqId = `sample-${++sampleSeq}`;
    sampleReq.current = reqId;
    setSampleState("loading");
    let myAudio: HTMLAudioElement | null = null;
    try {
      // A model that clones and was never loaded may have no voice of its own: that is found first.
      const { voice: chosen, voices, prepareModel } = useVoice.getState();
      const unsure = installed !== null && voicesUnsure({ kind: "default" }, voices, installed);
      const model = unsure ? await prepareModel(installedId) : installed;
      if (sampleReq.current !== reqId) return;
      const voice = sampleVoice(model, chosen, voices) ?? { kind: "default" };
      const bytes = await useVoice.getState().speak(reqId, VOICE_POLISH.sampleSentence, installedId, voice);
      if (sampleReq.current !== reqId) return;
      sampleReq.current = null;
      const url = URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
      sampleUrl.current = url;
      const audio = new Audio(url);
      myAudio = audio;
      sampleAudio.current = audio;
      sampleListener.current = stopSample;
      playbackStarted(haltSample);
      audio.addEventListener("ended", stopSample, { once: true });
      audio.addEventListener("error", stopSample, { once: true });
      setSampleState("playing");
      await audio.play();
    } catch (e) {
      const isAbort = e instanceof Error && e.name === "AbortError";
      const stillMine = myAudio !== null ? sampleAudio.current === myAudio : sampleReq.current === reqId;
      // Stopped, or asked again since: what plays or is on its way now is not this one's to stop.
      if (!stillMine) return;
      stopSample();
      if (!isAbort) useVoice.getState().fail(e);
    }
  }

  /** Download: its progress then comes on this card; why it did not start goes to the banner.
   *  Task WW1 (R2-03): a download that starts takes away the banner a refused start put there
   *  (the disk was full; space was freed), so the page never says both. Another banner stays. */
  function start() {
    const voice = useVoice.getState();
    setStarting(true);
    voice
      .downloadSuggested(model.catalogId)
      .then(
        () => {
          if (refusedStart !== null && useVoice.getState().error === refusedStart) voice.dismissError();
          refusedStart = null;
        },
        (e: unknown) => {
          voice.fail(e);
          refusedStart = useVoice.getState().error;
        },
      )
      .finally(() => setStarting(false));
  }

  return (
    <article aria-label={model.name} data-suggested-card={model.catalogId} className={MODEL_CARD}>
      <div className="min-w-0">
        <div className="flex flex-wrap items-start gap-2">
          <h3 id={nameId} className="text-[0.9375rem] leading-snug font-semibold">
            {model.name}
          </h3>
          {/* [0.4.0] The first suggested model, marked as Studio's top pick is. */}
          {props.topPick && <Pill accent>{VOICE.card.topPick}</Pill>}
          {/* [0.7.0 D8.2b] Fastest local voice model for live Talk mode. */}
          {model.talk && <Pill accent>{VOICE_D8.quickestForTalk}</Pill>}
        </div>
        <p className="text-meta break-words">{VOICE.card.from(model.repo)}</p>
      </div>
      <p className="text-sm text-fg-muted">{model.why}</p>
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <Pill accent={model.clones}>
          <AudioLines size={12} aria-hidden className="shrink-0" />
          <span className="truncate">{model.voicesNote}</span>
        </Pill>
        <Pill>
          <Languages size={12} aria-hidden className="shrink-0" />
          <span className="truncate">{model.languagesNote}</span>
        </Pill>
      </div>
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <LicenceBadge licence={model.licence} />
      </div>
      <div className="mt-auto flex min-h-8 flex-wrap items-center justify-between gap-2 pt-1">
        {download ? (
          <DownloadState
            group={download}
            name={model.name}
            // Offered once the model is listed as installed (the models are read again as its
            // download ends).
            onUse={installedId !== null && !inUse ? () => pickModelAndFocus(installedId) : undefined}
          />
        ) : (
          <>
            <span className="inline-flex items-center gap-3">
              <span className="text-sm text-fg-muted tabular-nums">{formatBytes(model.sizeBytes)}</span>
              {installedId !== null && (
                <span className="inline-flex items-center gap-1.5 text-sm font-medium text-success">
                  <CircleCheck size={15} aria-hidden />
                  {inUse ? VOICE.card.inUse : VOICE.card.installed}
                </span>
              )}
            </span>
            <div className="flex flex-wrap items-center gap-1.5">
              {canSample && (
                <button type="button" className={SAMPLE_ACTION} onClick={() => void toggleSample()}>
                  {sampleState === "loading" ? (
                    <Loader2 size={13} aria-hidden className="animate-spin" />
                  ) : sampleState === "playing" ? (
                    <Square size={12} aria-hidden />
                  ) : (
                    <Volume2 size={13} aria-hidden />
                  )}
                  {sampleState === "idle" ? VOICE_POLISH.hearSample : VOICE_POLISH.stopSample}
                </button>
              )}
              {inUse ? null : installedId !== null ? (
                <button type="button" aria-describedby={nameId} className={QUIET_ACTION} onClick={() => pickModelAndFocus(installedId)}>
                  {STUDIO_DOWNLOADS.useIt}
                  <ArrowRight size={14} aria-hidden />
                </button>
              ) : (
                <button type="button" aria-describedby={nameId} disabled={starting} className={props.main ? ACTION : QUIET_ACTION} onClick={start}>
                  <Download size={14} aria-hidden />
                  {VOICE.card.download}
                </button>
              )}
            </div>
          </>
        )}
      </div>
    </article>
  );
}

/** The catalog's suggested models, as a grid of cards. `clonesOnly`: only those that clone
 *  voices (after *Make a voice* saved a voice with no such model installed, Task W3). */
export function SuggestedModels(props: { clonesOnly?: boolean }) {
  const suggested = useVoice((s) => s.models?.suggested ?? NONE);
  const shown = props.clonesOnly ? suggested.filter((m) => m.clones) : suggested;
  return (
    <div data-suggested-models className={SUGGESTED_GRID}>
      {shown.map((model, i) => (
        <SuggestedCard key={model.catalogId} model={model} topPick={i === 0 && shown.length > 1} main={i === 0} />
      ))}
    </div>
  );
}
