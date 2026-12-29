import "../lib/freeze";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { WindowErrorBoundary } from "../components/ErrorBoundary";
import { rootErrorHandlers } from "../lib/crash";
import { installMotion } from "../lib/motion";
import { applyTextSize, loadTextSize } from "../lib/textSize";
import { applyTheme, loadTheme } from "../lib/theme";
import { installTrustedTypes } from "../lib/trustedTypes";
import "../styles.css";
import { QuickAsk } from "./QuickAsk";

installTrustedTypes();
applyTheme(loadTheme());
applyTextSize(loadTextSize());
installMotion();

const root = document.getElementById("root");
if (root) {
  createRoot(root, rootErrorHandlers(root)).render(
    <StrictMode>
      <WindowErrorBoundary name="QuickAsk">
        <QuickAsk />
      </WindowErrorBoundary>
    </StrictMode>,
  );
}
