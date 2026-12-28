import { useEffect, useRef } from "react";
import * as ipc from "../../lib/ipc";
import { listenInEffect } from "../../lib/listen";
import { useStudio } from "../../store/studio";

/** Whether a dialog is open over what is shown. Not the approval card of the chat, which has a
 *  dialog's role and stays in the page while the chat is hidden behind Voice. */
function dialogOpen(): boolean {
  return [...document.querySelectorAll('[role="dialog"], [role="alertdialog"]')].some((el) => !el.closest("[hidden]"));
}

/** Hands files dropped on the window to a full view of Voice while it is on screen (Voice stays
 *  mounted behind the chat and Studio) and no dialog is open over it. */
export function useDroppedFiles(onDrop: (paths: string[]) => void): void {
  const latest = useRef(onDrop);
  useEffect(() => {
    latest.current = onDrop;
  });
  useEffect(
    () =>
      listenInEffect(() =>
        Promise.resolve().then(() =>
          ipc.onDroppedPaths((paths) => {
            if (paths.length === 0 || useStudio.getState().view !== "voice") return;
            if (dialogOpen()) return;
            latest.current(paths);
          }),
        ),
      ),
    [],
  );
}
