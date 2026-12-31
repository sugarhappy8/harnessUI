import { createContext, useContext, useState, type ReactElement } from "react";
import { Tooltip } from "radix-ui";
import { isQuietFocus } from "./quietFocus";
import { POPUP } from "./styles";

/** True inside `UiProviders` (app root and preview harness), so `Tip` uses that single provider. */
export const TooltipProvided = createContext(false);

/** A short hint on hover or keyboard focus. Uses the app's root `Tooltip.Provider` when mounted
 *  inside `UiProviders`, and falls back to a local provider in isolated unit tests. */
export function Tip(props: {
  content: string | null | undefined;
  side?: "top" | "right" | "bottom" | "left";
  children: ReactElement;
}) {
  const provided = useContext(TooltipProvided);
  const [open, setOpen] = useState(false);
  const text = props.content || undefined;
  const tip = (
    <Tooltip.Root open={Boolean(text) && open} onOpenChange={(v) => setOpen(Boolean(text) && v)}>
      <Tooltip.Trigger
        asChild
        data-tip={text}
        // Radix opens the hint on any focus whose event is not prevented (see `focusQuietly`).
        onFocus={(e) => {
          if (isQuietFocus()) e.preventDefault();
        }}
      >
        {props.children}
      </Tooltip.Trigger>
      {text && (
        <Tooltip.Portal>
          <Tooltip.Content
            side={props.side ?? "top"}
            sideOffset={6}
            className={`${POPUP} max-w-72 px-2.5 py-1.5 text-xs`}
          >
            {text}
          </Tooltip.Content>
        </Tooltip.Portal>
      )}
    </Tooltip.Root>
  );
  return provided ? tip : <Tooltip.Provider delayDuration={0}>{tip}</Tooltip.Provider>;
}
