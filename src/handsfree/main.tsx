import "../lib/freeze";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { installTrustedTypes } from "../lib/trustedTypes";
import { applyTheme, loadTheme } from "../lib/theme";
import { HandsFreePill } from "./HandsFreePill";
import "../styles.css";

installTrustedTypes();
applyTheme(loadTheme());

const root = document.getElementById("handsfree-root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <div className="flex min-h-screen items-start justify-center bg-transparent p-2">
        <HandsFreePill />
      </div>
    </StrictMode>,
  );
}
