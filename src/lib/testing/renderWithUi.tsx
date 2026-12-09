// Testing Library's render with the app's shared UI providers around it (the tooltip's), as
// main.tsx puts them above <App />: for tests of views whose controls show the app's tooltip.
import type { ReactElement } from "react";
import { render as renderBare, type RenderOptions } from "@testing-library/react";
import { UiProviders } from "../../components/ui/UiProviders";

export function render(ui: ReactElement, options: Omit<RenderOptions, "wrapper"> = {}) {
  return renderBare(ui, { ...options, wrapper: UiProviders });
}
