import { useId } from "react";
import { AudioLines } from "lucide-react";
import { VOICE } from "../../lib/words";
import { NOTICE_CARD } from "../studio/styles";
import { SuggestedModels } from "./SuggestedModels";

// What Voice shows in place of clips (0.3.0 Task W1, design 6.1), drawn as Studio's empty states
// are (studio/EmptyStates.tsx: an icon in a soft tile, one line, and what to do about it):
// while no model is chosen, "Get a voice model" over the suggested models, each with its one
// Download; with a model and no clip yet, "Nothing made yet.".

/** The soft tile an empty state's icon sits in. */
function IconTile() {
  return (
    <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-accent/10 text-accent">
      <AudioLines size={20} aria-hidden />
    </span>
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
        </div>
      </div>
      <SuggestedModels />
    </section>
  );
}

/** A model is chosen and no clip was made yet. */
export function NothingMade() {
  return (
    <div className={`${NOTICE_CARD} flex items-center gap-3.5`}>
      <IconTile />
      <p className="text-title">{VOICE.clips.none}</p>
    </div>
  );
}
