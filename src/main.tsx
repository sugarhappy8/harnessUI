import "./lib/freeze";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { UiProviders } from "./components/ui/UiProviders";
import { AppRoot } from "./components/CrashNotice";
import { applyTheme, loadTheme } from "./lib/theme";
import { applyTextSize, loadTextSize } from "./lib/textSize";
import { APP_NAME } from "./lib/app";
import { installTrustedTypes } from "./lib/trustedTypes";
import { rootErrorHandlers } from "./lib/crash";
import "./styles.css";

// Before anything is drawn: the window's Trusted Types rule refuses HTML strings, and the one a
// library writes (Radix Select's style) needs the app's policy (src/lib/trustedTypes.ts).
installTrustedTypes();
applyTheme(loadTheme());
applyTextSize(loadTextSize());
document.title = APP_NAME;

const root = document.getElementById("root");
if (root) {
  // Errors are reported by the boundaries, cleaned (src/lib/crash.ts); one even the root's
  // notice could not show leaves a plain notice with Reload, not a blank window.
  createRoot(root, rootErrorHandlers(root)).render(
    <StrictMode>
      {/* An error drawing any part of the app shows a notice with Try again, never a blank
          window (React removes everything up to the nearest error boundary). */}
      <AppRoot>
        <UiProviders>
          <App />
        </UiProviders>
      </AppRoot>
    </StrictMode>,
  );
}
