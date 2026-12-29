// [0.5.0 E1.1] Whether the Panel covers the chat: the page is under 42.5rem (680 px) wide at the
// 100% Text size (lib/layout.ts, PANEL_COVERS_BELOW). Only a zoomed window, or one with larger
// text, is ever that narrow. The Panel's own classes (Workbench.tsx) and the chat's `inert`
// (App.tsx) both follow this, so the two change in the same drawing.
import { useSyncExternalStore } from "react";
import { panelCoversQuery } from "./layout";

function query(): MediaQueryList | null {
  return typeof window.matchMedia === "function" ? window.matchMedia(panelCoversQuery()) : null;
}

function subscribe(changed: () => void): () => void {
  let asked = panelCoversQuery();
  let list = query();
  list?.addEventListener("change", changed);
  // The Text size changed (applyTextSize says it as a resize): another width is asked about.
  const onResize = () => {
    if (panelCoversQuery() === asked) return;
    asked = panelCoversQuery();
    list?.removeEventListener("change", changed);
    list = query();
    list?.addEventListener("change", changed);
    changed();
  };
  window.addEventListener("resize", onResize);
  return () => {
    window.removeEventListener("resize", onResize);
    list?.removeEventListener("change", changed);
  };
}

const covers = () => query()?.matches ?? false;

/** True while the page is too narrow for the Panel beside the chat, so it covers the chat. */
export function usePanelCovers(): boolean {
  return useSyncExternalStore(subscribe, covers, () => false);
}
