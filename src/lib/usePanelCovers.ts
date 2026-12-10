// [0.5.0 E1.1] Whether the Panel covers the chat: the page is under 42.5rem (680 px) wide, the
// media query of the Panel's own classes (Workbench.tsx), so the two change in the same drawing.
// Only a zoomed window is ever that narrow (lib/layout.ts, PANEL_COVERS_BELOW).
import { useSyncExternalStore } from "react";
import { PANEL_COVERS_QUERY } from "./layout";

function query(): MediaQueryList | null {
  return typeof window.matchMedia === "function" ? window.matchMedia(PANEL_COVERS_QUERY) : null;
}

function subscribe(changed: () => void): () => void {
  const list = query();
  list?.addEventListener("change", changed);
  return () => list?.removeEventListener("change", changed);
}

const covers = () => query()?.matches ?? false;

/** True while the page is too narrow for the Panel beside the chat, so it covers the chat. */
export function usePanelCovers(): boolean {
  return useSyncExternalStore(subscribe, covers, () => false);
}
