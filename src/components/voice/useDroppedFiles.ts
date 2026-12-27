import { useEffect, useRef } from "react";
import * as ipc from "../../lib/ipc";
import { listenInEffect } from "../../lib/listen";
import { useStudio } from "../../store/studio";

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
            if (document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
            latest.current(paths);
          }),
        ),
      ),
    [],
  );
}
