import { useEffect, useState } from "react";
import { Dialog } from "radix-ui";
import * as dictateApi from "../../lib/dictate/api";
import * as ipc from "../../lib/ipc";
import { listenInEffect } from "../../lib/listen";
import { TRANSCRIBE_WORDS } from "../../lib/words";
import { useStudio } from "../../store/studio";
import { useVoice } from "../../store/voice";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";

/** [0.7.0 C12] Confirmation dialog shown when the user tries to quit with an unsaved transcript. */
export function QuitWithTranscript() {
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (!ipc.isTauri()) return;
    return listenInEffect(() => dictateApi.onDictateQuitRequested(() => setOpen(true)));
  }, []);

  function stayAndSave() {
    setOpen(false);
    useStudio.getState().showVoice();
    useVoice.getState().showFullView("transcribe");
  }

  function quitAnyway() {
    setOpen(false);
    void dictateApi.dictateQuitNow().catch(() => undefined);
  }

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/50 backdrop-blur-xs" />
        <Dialog.Content className="fixed top-1/2 left-1/2 z-50 w-[min(26rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-lg">
          <Dialog.Title className="text-base font-semibold">{TRANSCRIBE_WORDS.quitTitle}</Dialog.Title>
          <Dialog.Description className="mt-2 text-sm text-fg-muted">{TRANSCRIBE_WORDS.quitBody}</Dialog.Description>
          <div className="mt-4 flex justify-end gap-2">
            <button type="button" onClick={quitAnyway} className={SECONDARY_BUTTON}>
              {TRANSCRIBE_WORDS.quitAnyway}
            </button>
            <button type="button" onClick={stayAndSave} className={PRIMARY_BUTTON}>
              {TRANSCRIBE_WORDS.quitKeep}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
