import "../lib/freeze";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { OverlayStage } from "./OverlayStage";
import "../styles.css";

const root = document.getElementById("overlay-root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <OverlayStage />
    </StrictMode>,
  );
}
