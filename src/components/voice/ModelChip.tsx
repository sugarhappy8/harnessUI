import { useRef, useState } from "react";
import { ChevronDown } from "lucide-react";
import { VOICE } from "../../lib/words";
import { useVoice } from "../../store/voice";
import { FOCUS_RING } from "../ui/styles";
import { modelDoes, ModelSheet } from "./ModelSheet";
import { chosenModel } from "./VoicePicker";

// The composer's model chip (0.3.0 Task W2), drawn as Studio's is (studio/ModelChip.tsx): the
// model Voice speaks with by name, what it does ("Clones voices", "7 voices"; left out on a
// narrow composer), and the green dot of a model on this computer (every voice model is: the
// line under the composer says where the text stays). Pressing the chip opens the model sheet
// anchored to it, and pressing it again closes it (ModelSheet.tsx).

/** The model chip, with the model sheet it opens. */
export function ModelChip() {
  const model = useVoice(chosenModel);
  const [open, setOpen] = useState(false);
  const chip = useRef<HTMLDivElement>(null);
  return (
    <>
      <div
        ref={chip}
        data-voice-model-chip
        className="inline-flex h-8 min-w-0 items-center rounded-full bg-bg-muted/70 hover:bg-bg-muted has-[[aria-expanded=true]]:bg-bg-muted"
      >
        <button
          type="button"
          aria-label={model ? VOICE.models.chip(model.name) : VOICE.models.choose}
          aria-haspopup="dialog"
          aria-expanded={open}
          onClick={(e) => {
            // Focused first (WebKit does not focus a pressed button), so the sheet gives focus
            // back here as it closes.
            e.currentTarget.focus();
            setOpen(!open);
          }}
          className={`flex h-8 min-w-0 items-center gap-1.5 rounded-full pr-2.5 pl-3 text-sm ${FOCUS_RING}`}
        >
          {model && <span aria-hidden className="size-2 shrink-0 rounded-full bg-success" />}
          <span className="max-w-[14rem] min-w-0 truncate font-medium">{model?.name ?? VOICE.models.choose}</span>
          {model && <span className="shrink-0 text-fg-muted @max-2xl:hidden">{modelDoes(model)}</span>}
          <ChevronDown size={14} aria-hidden className="shrink-0 text-fg-muted" />
        </button>
      </div>
      <ModelSheet open={open} onOpenChange={setOpen} anchor={chip} />
    </>
  );
}
