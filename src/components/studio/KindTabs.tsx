import { Tabs } from "radix-ui";
import { Clapperboard } from "lucide-react";
import { STUDIO_BAR, STUDIO_REMIX_TAB, STUDIO_TABS } from "../../lib/words";
import type { StudioTab } from "../../store/studio";
import { FOCUS_RING } from "../ui/styles";

// Studio's [Pictures | Video | Remix] (0.1.0 Task B2; 0.8.0 Remix workbench): the top bar's
// segmented navigation bound to the active Studio section inside the Radix `Tabs.Root`.

const TABS: readonly StudioTab[] = ["image", "video"];

const TAB_CLASS =
  "inline-flex items-center gap-1.5 rounded-md px-3 py-1 text-sm data-[state=active]:bg-surface data-[state=active]:font-medium data-[state=active]:text-fg data-[state=active]:shadow-soft hover:text-fg " +
  FOCUS_RING;

/** [Pictures | Video | Remix]; `onSelect` is told the tab picked. */
export function KindTabs(props: { onSelect: (tab: StudioTab | "remix") => void }) {
  const { onSelect } = props;
  return (
    <Tabs.List aria-label={STUDIO_BAR.tabs} className="flex gap-0.5 rounded-lg bg-bg-muted p-0.5 text-fg-muted">
      {TABS.map((t) => (
        // A click selects too: assistive technology may send one without a mouse press.
        <Tabs.Trigger key={t} value={t} className={TAB_CLASS} onClick={() => onSelect(t)}>
          {STUDIO_TABS[t]}
        </Tabs.Trigger>
      ))}
      <Tabs.Trigger key="remix" value="remix" className={TAB_CLASS} onClick={() => onSelect("remix")}>
        <Clapperboard size={13} aria-hidden className="text-accent" />
        {STUDIO_REMIX_TAB}
      </Tabs.Trigger>
    </Tabs.List>
  );
}

