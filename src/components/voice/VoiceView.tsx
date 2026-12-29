import { useEffect, useLayoutEffect, useRef } from "react";
import * as ipc from "../../lib/ipc";
import { VOICE } from "../../lib/words";
import { useStudio } from "../../store/studio";
import { engineFailure, isFirstRun, noModelLeft, useVoice, voicesUnsure } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { AddFiles } from "./AddFiles";
import { Clips } from "./Clips";
import { Composer } from "./Composer";
import { FirstRun, NoModelStrip } from "./EmptyStates";
import { GetModelsView } from "./GetModels";
import { MakeVoice } from "./MakeVoice";
import { ReadDocumentView } from "./ReadDocument";
import { ProcessorNote, TopBar } from "./TopBar";
import { TranscribeView } from "./Transcribe";
import { VoiceFolderWarning } from "./VoiceFolderWarning";
import { chosenModel } from "./VoicePicker";
import { VoicesDialog } from "./VoicesList";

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
// Task WW1 (R2-01): with clips made and no model left, the clips stay in sight, and a short strip
// over them takes the composer's place (EmptyStates.tsx `NoModelStrip`).
//
// A model that clones and was never loaded may have a voice of its own or none, and until that
// is known the composer cannot say what Create would speak with. So shown with such a model
// chosen and no voice of the person's picked, Voice has its voices got (`voice_model_prepare`,
// which starts the voice engine, as design 6.2 says choosing such a model does): once by itself
// for each model, and never behind the chat or Studio. A failure goes to the banner.
//
// Opening Voice reads what is saved (`load`), and showing it again, or closing Settings over it,
// reads the models, voices, preferences, engine and newest clips again (`reread`); a first read
// that failed is done again the next time, or on the banner's *Try again*. Its events and the
// app's downloads are followed by App (`followVoice`) for as long as the app runs, outside
// Voice's boundary (Task WW3, R3-26), so a model that finishes while the chat is shown is listed
// at once, and a clip that ends while Voice's crash notice shows is shown as it ended.
//
// Task W3: *Make a voice* (MakeVoice.tsx) and the person's voices (VoicesList.tsx) are dialogs
// over the view, one at a time (the store's `makeVoiceOpen` and `voicesOpen`), opened from the
// voice picker, from "Nothing made yet." with a model that clones, and from each other.
//
// Task W5: Get models (GetModels.tsx) searches Hugging Face and opens a model's page; *Add a
// model file* (AddFiles.tsx) is a dialog over the view too (the store's `addFilesOpen`), opened
// from Get models and from the model sheet's foot.

export function VoiceView() {
  const shown = useStudio((s) => s.view === "voice");
  const loaded = useVoice((s) => s.loaded);
  const firstRun = useVoice(isFirstRun);
  const noModel = useVoice(noModelLeft);
  const getModelsOpen = useVoice((s) => s.getModelsOpen);
  const fullView = useVoice((s) => s.fullView);
  const startedClip = useVoice((s) => s.startedClip);
  const makeVoiceOpen = useVoice((s) => s.makeVoiceOpen);
  const voicesOpen = useVoice((s) => s.voicesOpen);
  const addFilesOpen = useVoice((s) => s.addFilesOpen);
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

  // The voices of a cloning model never loaded, got once by Voice itself while it is shown.
  // (Its own ask on its way already, from *Use it* or the model sheet, is that same ask.)
  const askedVoices = useRef(new Set<string>());
  useEffect(() => {
    if (!shown || !loaded || unsure === null || askedVoices.current.has(unsure)) return;
    askedVoices.current.add(unsure);
    const voice = useVoice.getState();
    if (!voice.gettingVoices.includes(unsure)) voice.prepareModel(unsure).catch(voice.fail);
  }, [shown, loaded, unsure]);

  // Full views open at their top, whatever the clips' scroll was, and so do the clips after them.
  // A clip Create just started is the newest: its card is brought into sight at the top.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el) el.scrollTop = 0;
  }, [getModelsOpen, fullView, startedClip]);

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

  const anyFullView = getModelsOpen || fullView !== null;

  return (
    <div className="studio-page flex min-w-0 flex-1 flex-col" data-voice-view>
      <TopBar />
      <ProcessorNote />
      <div className="flex min-h-0 flex-1 flex-col">
        <main ref={scroller} className="min-h-0 flex-1 overflow-y-auto fade-ends">
          {getModelsOpen ? (
            <>
              <div className="mx-auto max-w-5xl px-6 pt-4 empty:hidden max-sm:px-4">
                <Banner />
              </div>
              <GetModelsView />
            </>
          ) : fullView === "transcribe" ? (
            <TranscribeView />
          ) : fullView === "books" ? (
            <ReadDocumentView />
          ) : (
            <div className="mx-auto flex min-h-full max-w-4xl flex-col gap-3 px-4 pt-4 pb-3">
              <VoiceFolderWarning />
              <Banner />
              {loaded &&
                (firstRun ? (
                  // In the middle of the page, as Studio's empty states sit.
                  <div className="my-auto w-full">
                    <FirstRun />
                  </div>
                ) : (
                  <>
                    {noModel && <NoModelStrip />}
                    <Clips />
                  </>
                ))}
            </div>
          )}
        </main>
        {/* Only once a model is chosen: the first run has no text box, nor have clips kept
            with no model left. Full views (Get models, Transcribe, Read a document) hide the composer. */}
        {loaded && !anyFullView && !firstRun && !noModel && (
          <div className="shrink-0 px-4 pt-1 pb-3">
            <Composer onMakeVoice={openMakeVoice} onManageVoices={openVoices} />
          </div>
        )}
      </div>
      {makeVoiceOpen && <MakeVoice />}
      {voicesOpen && <VoicesDialog />}
      {addFilesOpen && <AddFiles />}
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
 *  it has not run again (or until that is dismissed). Task WW1 (R1-2): the dismissal is kept in
 *  the store (`engineFailure`), not here: this banner is drawn in two places (over Get models and
 *  over the clips), and the same failure read again is still the one put away. */
function Banner() {
  const error = useVoice((s) => s.error);
  const loaded = useVoice((s) => s.loaded);
  const failure = useVoice(engineFailure);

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
  if (failure !== null) {
    return <ErrorBanner error={failure} onDismiss={() => useVoice.getState().dismissEngine()} />;
  }
  return null;
}
