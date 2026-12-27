// Voice's error boundary (0.3.0 Task W1), as Studio has its own (studio/StudioBoundary.tsx).
// What Voice shows lives in its store, which outlives the boundary: Try again draws the same
// data, so a crash that comes from Get models would come back every time. This boundary gives a
// way out: *Back to Voice* on its notice, and leaving Voice while the notice shows, both go back
// to Voice's clips with Get models and every dialog closed.
import type { ReactNode } from "react";
import { PanelBoundary } from "../CrashNotice";
import type { ResetCause } from "../ErrorBoundary";
import { useStudio } from "../../store/studio";
import { useVoice } from "../../store/voice";
import { CRASH } from "../../lib/words";

/** Voice's clips again: Get models and every other full view (Transcribe, Read a document), the repository page open in it and every dialog closed
 *  (Task WW3, R3-25: a crash drawn by Make a voice, Your voices or Add a model file is left as
 *  well). (What Get models reads later, its search and the repositories it opened, is dropped
 *  here too once it is kept in the store.) */
export function backToVoiceHome(): void {
  useVoice.setState({
    getModelsOpen: false,
    fullView: null,
    makeVoiceOpen: false,
    voicesOpen: false,
    addFilesOpen: false,
    detail: null,
    detailError: null,
  });
}

/** Voice inside its boundary, as App draws it. */
export function VoiceBoundary(props: { children: ReactNode }) {
  const view = useStudio((s) => s.view);
  const getModelsOpen = useVoice((s) => s.getModelsOpen);
  const fullView = useVoice((s) => s.fullView);
  return (
    <PanelBoundary
      where="voice"
      fill
      resetKeys={[view, getModelsOpen, fullView]}
      onReset={(cause: ResetCause) => {
        // Try again keeps the place; anything else the person did while the notice showed
        // (back to the chat, to Studio) starts Voice from its clips.
        if (cause === "keys") backToVoiceHome();
      }}
      action={{ label: CRASH.backToVoice, run: backToVoiceHome }}
    >
      {props.children}
    </PanelBoundary>
  );
}
