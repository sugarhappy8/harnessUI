import "../lib/freeze";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { WindowErrorBoundary } from "../components/ErrorBoundary";
import { rootErrorHandlers } from "../lib/crash";
import { applyTextSize, loadTextSize } from "../lib/textSize";
import { applyTheme, loadTheme } from "../lib/theme";
import { useWindowAppearance } from "../lib/useWindowAppearance";
import { INDICATOR } from "../lib/words";
import "../styles.css";

applyTheme(loadTheme());
applyTextSize(loadTextSize());

/**
 * The computer-use indicator's Stop button (ARCHITECTURE.md 9.3, "Indicator"). This window
 * renders no model output and may call one command: stop. Input injection never targets
 * it (it belongs to this app).
 */
function Indicator() {
  useWindowAppearance();
  const [hotkey, setHotkey] = useState<string>(INDICATOR.defaultHotkey);
  useEffect(() => {
    let alive = true;
    const off = listen<string>("indicator-hotkey", (e) => {
      if (alive) setHotkey(e.payload.replace(/\+/g, " "));
    });
    return () => {
      alive = false;
      void off.then((f) => f());
    };
  }, []);
  return (
    <div className="flex h-screen items-center justify-between gap-3 rounded-full border-2 border-danger bg-surface px-4 text-sm text-fg">
      <span>
        {INDICATOR.prefix} <span className="font-mono">{hotkey}</span> {INDICATOR.suffix}
      </span>
      <button
        type="button"
        onClick={() => void invoke("overlay_stop").catch(() => undefined)}
        className="shrink-0 rounded-full bg-danger px-3 py-1 font-medium text-danger-fg hover:bg-danger-hover"
      >
        {INDICATOR.stop}
      </button>
    </div>
  );
}

const root = document.getElementById("indicator-root");
if (root) {
  createRoot(root, rootErrorHandlers(root)).render(
    <StrictMode>
      <WindowErrorBoundary name="Indicator">
        <Indicator />
      </WindowErrorBoundary>
    </StrictMode>,
  );
}
