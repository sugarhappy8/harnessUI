import "../lib/freeze";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../styles.css";
import { QuickAsk } from "./QuickAsk";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <QuickAsk />
    </StrictMode>,
  );
}
