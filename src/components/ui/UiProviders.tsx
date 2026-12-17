import type { ReactNode } from "react";
import { Tooltip } from "radix-ui";
import { TooltipProvided } from "./Tip";

/** The one provider the shared controls need. It sits above `<App />` in `main.tsx` and in
 *  the preview harness, so it covers every branch of App, first run included. */
export function UiProviders(props: { children: ReactNode }) {
  return (
    <TooltipProvided.Provider value={true}>
      <Tooltip.Provider delayDuration={300}>{props.children}</Tooltip.Provider>
    </TooltipProvided.Provider>
  );
}
