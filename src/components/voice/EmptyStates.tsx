import { useId } from "react";
import { ArrowRight, AudioLines, Info, Plus } from "lucide-react";
import { VOICE } from "../../lib/words";
import { useVoice } from "../../store/voice";
import { NOTICE_CARD, PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";
import { SuggestedModels } from "./SuggestedModels";
import { chosenModel } from "./VoicePicker";

// What Voice shows in place of clips (0.3.0 Task W1, design 6.1), drawn as Studio's empty states
// are (studio/EmptyStates.tsx: an icon in a soft tile, one line, and what to do about it):
// while no model is chosen, "Get a voice model" over the suggested models, each with its one
// Download; with a model and no clip yet, "Nothing made yet." (and, with a model that clones
// and no voice of the person's, *Make a voice from your audio*: Task W3). Task WW1 (R2-01): with
// clips made and no model left, the clips stay, under a short strip in the composer's place.

/** The soft tile an empty state's icon sits in. */
function IconTile() {
  return (
    <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-accent/10 text-accent">
      <AudioLines size={20} aria-hidden />
    </span>
  );
}

/** Why Voice was opened on its way to a model (Task W4: a reply read aloud in a chat with no voice
 *  model yet), while no model is chosen: over the first run and over Get models. Plain words with
 *  a small mark, never the accent a link is drawn in (0.3.0 VP2): there is nothing to press. A
 *  little room above it (Task FW1): at 720x480 it sat tight under the line before it. */
export function GetModelsWhy() {
  const why = useVoice((s) => (s.modelId === null ? s.getModelsWhy : null));
  if (why === null) return null;
  return (
    <p role="status" data-voice-why className="mt-1 flex items-start gap-1.5 text-sm text-fg">
      <Info size={14} aria-hidden className="mt-0.5 shrink-0 text-fg-muted" />
      {why}
    </p>
  );
}

/** No model chosen yet: the title, one line, and the suggested models as cards. */
export function FirstRun() {
  const titleId = useId();
  return (
    <section aria-labelledby={titleId} data-voice-first-run className="enter flex flex-col gap-4">
      <div className="flex items-start gap-3.5">
        <IconTile />
        <div className="flex min-w-0 flex-col gap-0.5">
          <h2 id={titleId} className="text-view-title">
            {VOICE.firstRun.title}
          </h2>
          <p className="text-sm text-fg-muted">{VOICE.firstRun.intro}</p>
          <GetModelsWhy />
        </div>
      </div>
      <SuggestedModels />
    </section>
  );
}

/** No model left, with clips made (the only model deleted): one short strip over the clips, in
 *  the composer's place. It says the clips stay and opens Get models; why Read aloud opened
 *  Voice, when it did, is said in it too. */
export function NoModelStrip() {
  const titleId = useId();
  return (
    <section aria-labelledby={titleId} data-voice-no-model className={`${NOTICE_CARD} flex flex-wrap items-center gap-x-3.5 gap-y-2.5 py-3`}>
      <IconTile />
      <div className="flex min-w-56 flex-1 flex-col gap-0.5">
        <h2 id={titleId} className="text-title">
          {VOICE.firstRun.title}
        </h2>
        <p className="text-sm text-fg-muted">{VOICE.firstRun.clipsStay}</p>
        <GetModelsWhy />
      </div>
      <button
        type="button"
        className={`${PRIMARY_BUTTON} inline-flex items-center gap-1.5 ${FOCUS_RING}`}
        onClick={() => useVoice.getState().showGetModels(true)}
      >
        {VOICE.firstRun.choose}
        <ArrowRight size={14} aria-hidden />
      </button>
    </section>
  );
}

/** A model is chosen and no clip was made yet. With a model that clones and no voice of the
 *  person's, it offers *Make a voice* (Task W3, design 6.1). */
export function NothingMade() {
  const offer = useVoice((s) => (chosenModel(s)?.clones ?? false) && s.voices.length === 0);
  return (
    <div className={`${NOTICE_CARD} flex flex-wrap items-center gap-3.5`}>
      <IconTile />
      <div className="flex min-w-56 flex-1 flex-col gap-0.5">
        <p className="text-title">{VOICE.clips.none}</p>
        {offer && <p className="text-sm text-fg-muted">{VOICE.make.offer}</p>}
      </div>
      {offer && (
        <button type="button" className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`} onClick={() => useVoice.getState().showMakeVoice(true)}>
          <Plus size={14} aria-hidden className="text-accent" />
          {VOICE.picker.make}
        </button>
      )}
    </div>
  );
}
