import { useEffect, useState, type RefObject } from "react";
import { FileDown } from "lucide-react";
import { listenInEffect } from "../../lib/listen";
import * as ipc from "../../lib/ipc";

/** Where files held over the window are: nowhere, over the window, or over `el` itself. */
export type FilesOver = "none" | "window" | "here";

function isOver(el: HTMLElement | null, x: number, y: number): boolean {
  const box = el?.getBoundingClientRect();
  return box !== undefined && box.width > 0 && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
}

/** Follows files that are held over the window, so what takes them can say so before they are let
 *  go. Both ways they come: the app's own events (Tauri keeps the page's away on some systems) and
 *  the page's. Only looks; whoever takes the files does so as before. `off`: not now. */
export function useFilesOver(target: RefObject<HTMLElement | null>, off = false): FilesOver {
  const [over, setOver] = useState<FilesOver>("none");
  useEffect(() => {
    if (off) return;
    const at = (x: number, y: number) => setOver(isOver(target.current, x, y) ? "here" : "window");
    const gone = () => setOver("none");
    const onOver = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes("Files")) at(e.clientX, e.clientY);
    };
    // `dragleave` comes for every box that is crossed; leaving the window names nothing entered.
    const onLeave = (e: DragEvent) => {
      if (e.relatedTarget === null) gone();
    };
    window.addEventListener("dragover", onOver);
    window.addEventListener("dragleave", onLeave);
    window.addEventListener("drop", gone, true);
    const unlisten = listenInEffect(() =>
      Promise.resolve().then(() => ipc.onFilesOver((where) => (where === null ? gone() : at(where.x, where.y)))),
    );
    return () => {
      window.removeEventListener("dragover", onOver);
      window.removeEventListener("dragleave", onLeave);
      window.removeEventListener("drop", gone, true);
      unlisten();
      gone();
    };
  }, [target, off]);
  return over;
}

/** What covers a place that takes files while some are held over the window: its edge lights up,
 *  and over it, the words. It never takes the pointer, so the drop lands on what is under it. The
 *  place is `relative`. */
export function DropVeil(props: { over: FilesOver; label: string; className?: string }) {
  if (props.over === "none") return null;
  return (
    <div aria-hidden data-drop-veil={props.over} className={`drop-veil ${props.className ?? ""}`}>
      <span className="drop-words">
        <FileDown size={16} />
        {props.label}
      </span>
    </div>
  );
}
