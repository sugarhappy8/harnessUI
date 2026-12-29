import "../lib/freeze";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { WindowErrorBoundary } from "../components/ErrorBoundary";
import { rootErrorHandlers } from "../lib/crash";
import { installMotion } from "../lib/motion";
import { installTrustedTypes } from "../lib/trustedTypes";
import { applyTextSize, loadTextSize } from "../lib/textSize";
import { applyTheme, loadTheme } from "../lib/theme";
import { HandsFreePill } from "./HandsFreePill";
import "../styles.css";

installTrustedTypes();
applyTheme(loadTheme());
applyTextSize(loadTextSize());
installMotion();

const root = document.getElementById("handsfree-root");
if (root) {
  createRoot(root, rootErrorHandlers(root)).render(
    <StrictMode>
      <div className="flex min-h-screen items-end justify-center bg-transparent px-4 pb-3 pt-4">
        <WindowErrorBoundary name="HandsFreePill">
          <HandsFreePill />
        </WindowErrorBoundary>
      </div>
    </StrictMode>,
  );
}
