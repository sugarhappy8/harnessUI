import { useEffect } from "react";
import { applyTextSize, loadTextSize } from "./textSize";
import { applyTheme, loadTheme } from "./theme";

/**
 * Applies saved theme & root text size on mount and reacts to live changes made in another
 * window sharing the same origin `localStorage` (via the browser `storage` event).
 */
export function useWindowAppearance(): void {
  useEffect(() => {
    applyTheme(loadTheme());
    applyTextSize(loadTextSize());

    const onStorage = (e: StorageEvent) => {
      if (e.key === "theme" || e.key === null) {
        applyTheme(loadTheme());
      }
      if (e.key === "textSize" || e.key === null) {
        applyTextSize(loadTextSize());
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);
}
