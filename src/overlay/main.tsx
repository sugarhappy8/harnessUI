import "../lib/freeze";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { WindowErrorBoundary } from "../components/ErrorBoundary";
import { rootErrorHandlers } from "../lib/crash";
import { applyTextSize, loadTextSize } from "../lib/textSize";
import { applyTheme, loadTheme } from "../lib/theme";
import { OverlayStage } from "./OverlayStage";
import "../styles.css";

applyTheme(loadTheme());
applyTextSize(loadTextSize());

const root = document.getElementById("overlay-root");
if (root) {
  createRoot(root, rootErrorHandlers(root)).render(
    <StrictMode>
      <WindowErrorBoundary name="OverlayStage" silent>
        <OverlayStage />
      </WindowErrorBoundary>
    </StrictMode>,
  );
}
