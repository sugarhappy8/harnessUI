import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft } from "lucide-react";
import * as ipc from "../../lib/ipc";
import { VOICE } from "../../lib/words";
import { useStudio } from "../../store/studio";
import { followVoice, isFirstRun, useVoice, voicesUnsure } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { FOCUS_RING } from "../ui/styles";
import { Clips } from "./Clips";
import { Composer } from "./Composer";
import { FirstRun } from "./EmptyStates";
import { MakeVoice } from "./MakeVoice";
import { SuggestedModels } from "./SuggestedModels";
import { ProcessorNote, TopBar } from "./TopBar";
import { chosenModel } from "./VoicePicker";
import { VoicesDialog } from "./VoicesList";
import type { VoiceEngineStatus } from "./types";

// Voice's view (0.3.0 Task W1, design 6.1). It mirrors Studio's (studio/StudioView.tsx): the top
// bar (TopBar.tsx) with, under it, the line that says why Voice runs on the processor; then the
// page, which scrolls: the banner every failure goes to, and the clips, newest first
// (Clips.tsx), or, on the first run, "Get a voice model" with the suggested models
// (EmptyStates.tsx); and at its foot the composer (Composer.tsx). While Get models is open it is
// a full view: it takes the whole page under the top bar, without the clips or the composer,
// and opens at its top.
//
// The first run (Task W2): it shows while no model is chosen and none is installed, by the
// store's one rule (`isFirstRun`); the composer is there exactly when it is not, so the first
// run has no text box and nothing to press but the models' own buttons. A model that finishes
// installing is chosen by the store as it reads the models, whether Voice is shown then (the
// composer takes the first run's place, with the cursor in its text box) or shown again later.
//
// A model that clones and was never loaded may have a voice of its own or none, and until that
// is known the composer cannot say what Create would speak with. So shown with such a model
// chosen and no voice of the person's picked, Voice has its voices got (`voice_model_prepare`,
// which starts the voice engine, as design 6.2 says choosing such a model does): once by itself
// for each model, and never behind the chat or Studio. A failure goes to the banner.
//
// Opening Voice reads what is saved (`load`), and showing it again, or closing Settings over it,
// reads the models, voices, preferences and engine again (`reread`); a first read that failed is
// done again the next time, or on the banner's *Try again*. From the moment Voice first opens it
// follows its events and the app's downloads (`followVoice`) for as long as the app runs (App
// keeps this view mounted), so a model that finishes while the chat is shown is listed at once.
//
// Task W3: *Make a voice* (MakeVoice.tsx) and the person's voices (VoicesList.tsx) are dialogs
// over the view, one at a time (the store's `makeVoiceOpen` and `voicesOpen`), opened from the
// voice picker, from "Nothing made yet." with a model that clones, and from each other.

export function VoiceView() {
  const shown = useStudio((s) => s.view === "voice");
  const loaded = useVoice((s) => s.loaded);
  const firstRun = useVoice(isFirstRun);
  const getModelsOpen = useVoice((s) => s.getModelsOpen);
  const startedClip = useVoice((s) => s.startedClip);
  const makeVoiceOpen = useVoice((s) => s.makeVoiceOpen);
  const voicesOpen = useVoice((s) => s.voicesOpen);
  // The chosen model, while what it would speak with cannot be told (the store's `voicesUnsure`).
  const unsure = useVoice((s) => {
    const model = chosenModel(s);
    return model !== null && voicesUnsure(s.voice, s.voices, model) ? model.id : null;
  });
  const scroller = useRef<HTMLElement>(null);

  // What is saved, each time Voice is shown (App keeps it mounted while the chat or Studio is
  // shown) and when Settings closes over it: a preference may have changed there. All are reads
  // of what is saved, never a fetch. Outside the app there is nothing to read.
  useEffect(() => {
    if (!ipc.isTauri() || !shown) return;
    const read = () => {
      const s = useVoice.getState();
      (s.loaded ? s.reread() : s.load()).catch(s.fail);
    };
    read();
    window.addEventListener("app:settings-closed", read);
    return () => window.removeEventListener("app:settings-closed", read);
  }, [shown]);

  // Voice's events and the app's downloads, from the moment Voice first opens.
  useEffect(() => followVoice(), []);

  // The voices of a cloning model never loaded, got once by Voice itself while it is shown.
  // (Its own ask on its way already, from *Use it* or the model sheet, is that same ask.)
  const askedVoices = useRef(new Set<string>());
  useEffect(() => {
    if (!shown || !loaded || unsure === null || askedVoices.current.has(unsure)) return;
    askedVoices.current.add(unsure);
    const voice = useVoice.getState();
    if (!voice.gettingVoices.includes(unsure)) voice.prepareModel(unsure).catch(voice.fail);
  }, [shown, loaded, unsure]);

  // Get models opens at its top, whatever the clips' scroll was, and so do the clips after it.
  // A clip Create just started is the newest: its card is brought into sight at the top.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = 0;
  }, [getModelsOpen, startedClip]);

  // The first run over while it was on screen (its model finished installing and was chosen):
  // the buttons that had focus went with it, so the cursor goes to the composer's text box,
  // unless focus is somewhere else by now.
  const onFirstRun = useRef(false);
  useEffect(() => {
    const was = onFirstRun.current;
    onFirstRun.current = loaded && shown && firstRun;
    if (!was || firstRun || !shown) return;
    const now = document.activeElement;
    if (now === null || now === document.body) {
      requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-voice-text")));
    }
  }, [loaded, shown, firstRun]);

  return (
    <div className="studio-page flex min-w-0 flex-1 flex-col" data-voice-view>
      <TopBar />
      <ProcessorNote />
      <div className="flex min-h-0 flex-1 flex-col">
        <main ref={scroller} className="min-h-0 flex-1 overflow-y-auto">
          {getModelsOpen ? (
            <>
              <div className="mx-auto max-w-5xl px-6 pt-4 empty:hidden max-sm:px-4">
                <Banner />
              </div>
              <GetModelsView />
            </>
          ) : (
            <div className="mx-auto flex min-h-full max-w-4xl flex-col gap-3 px-4 pt-4 pb-3">
              <Banner />
              {loaded &&
                (firstRun ? (
                  // In the middle of the page, as Studio's empty states sit.
                  <div className="my-auto w-full">
                    <FirstRun />
                  </div>
                ) : (
                  <Clips />
                ))}
            </div>
          )}
        </main>
        {/* Only once a model is chosen: the first run has no text box. Get models is a full
            view: no composer under it. */}
        {loaded && !getModelsOpen && !firstRun && (
          <div className="shrink-0 px-4 pt-1 pb-3">
            <Composer onMakeVoice={openMakeVoice} onManageVoices={openVoices} />
          </div>
        )}
      </div>
      {makeVoiceOpen && <MakeVoice />}
      {voicesOpen && <VoicesDialog />}
    </div>
  );
}

/** Opens *Make a voice*. */
function openMakeVoice() {
  useVoice.getState().showMakeVoice(true);
}

/** Opens the person's voices. */
function openVoices() {
  useVoice.getState().showVoices(true);
}

/** The section's banner: what an action or a read said went wrong, until it is dismissed (a
 *  first read that failed offers *Try again*); else why the voice engine failed, for as long as
 *  it has not run again (or until that is dismissed). */
function Banner() {
  const error = useVoice((s) => s.error);
  const loaded = useVoice((s) => s.loaded);
  const engine = useVoice((s) => s.engine);
  // The failed status put away: a later failure is another status, and shows again.
  const [putAway, setPutAway] = useState<VoiceEngineStatus | null>(null);

  if (error !== null) {
    const again = () => {
      const s = useVoice.getState();
      s.dismissError();
      s.load().catch(s.fail);
    };
    // Before the first read worked there is nothing under the banner: it stays, with Try again.
    return loaded ? (
      <ErrorBanner error={error} onDismiss={() => useVoice.getState().dismissError()} />
    ) : (
      <ErrorBanner error={error} action={{ label: VOICE.tryAgain, onClick: again }} />
    );
  }
  if (engine !== null && engine.state === "failed" && engine.error !== null && engine !== putAway) {
    return <ErrorBanner error={engine.error} onDismiss={() => setPutAway(engine)} />;
  }
  return null;
}

/** Get models (Task W1: the suggested models; its search, a model's page and *Add a model file*
 *  join it in Task W5). Back puts focus on the top bar's *Get models*. */
function GetModelsView() {
  const titleId = useId();
  const suggestedId = useId();
  const showGetModels = useVoice((s) => s.showGetModels);
  const back = () => {
    document.querySelector<HTMLElement>("[data-voice-get-models-button]")?.focus();
    showGetModels(false);
  };
  return (
    <section aria-labelledby={titleId} data-voice-get-models className="mx-auto flex max-w-5xl flex-col gap-6 px-6 py-5 max-sm:px-4">
      {/* Not a <header>: the top bar is Voice's one banner. */}
      <div className="flex flex-col gap-3">
        <button
          type="button"
          onClick={back}
          className={`-ml-2 inline-flex h-8 items-center gap-1.5 self-start rounded-lg px-2 text-sm text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
        >
          <ArrowLeft size={16} aria-hidden />
          {VOICE.getModels.back}
        </button>
        <div className="flex flex-col gap-1">
          <h2 id={titleId} className="text-view-title">
            {VOICE.getModels.title}
          </h2>
          <p className="text-sm text-fg-muted">{VOICE.getModels.subtitle}</p>
        </div>
      </div>
      <section aria-labelledby={suggestedId} className="flex flex-col gap-3">
        <h3 id={suggestedId} className="text-title">
          {VOICE.getModels.suggested}
        </h3>
        <SuggestedModels />
      </section>
    </section>
  );
}
