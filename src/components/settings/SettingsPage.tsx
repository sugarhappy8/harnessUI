// [0.6.5 B16.2] Shared Settings page frame: title + one-sentence lead, controls, and closed Advanced fold.
import type { ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import { SETTINGS_PLAIN_WORDS } from "../../lib/words";
import { FOCUS_RING } from "../ui/styles";
import { SETTINGS_SECTIONS, type SettingsSection } from "./sections";

/** Closed-by-default Advanced disclosure used for rarely changed settings. */
export function AdvancedFold(props: { children: ReactNode; label?: string }) {
  return (
    <details data-advanced className="group/advanced border-t border-border pt-3">
      <summary
        className={`flex cursor-pointer list-none items-center gap-1.5 rounded-md text-sm font-medium text-fg-muted select-none hover:text-fg [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}
      >
        <ChevronRight
          size={14}
          aria-hidden
          className="shrink-0 transition-transform group-open/advanced:rotate-90"
        />
        {props.label ?? SETTINGS_PLAIN_WORDS.advanced}
      </summary>
      <div className="mt-3 space-y-4">{props.children}</div>
    </details>
  );
}

/**
 * Standard header and spacing for every Settings page: the section's title, one plain sentence
 * under it, the page's controls, and an optional closed Advanced fold.
 */
export function SettingsPage(props: {
  section: SettingsSection;
  children: ReactNode;
  advanced?: ReactNode;
}) {
  const info = SETTINGS_SECTIONS.find((s) => s.value === props.section);
  const title = info?.label ?? props.section;
  const lead = SETTINGS_PLAIN_WORDS.leads[props.section];
  return (
    <div data-settings-page={props.section} className="space-y-5">
      <header className="space-y-1">
        <h2 className="text-base font-semibold">{title}</h2>
        <p className="text-sm text-fg-muted">{lead}</p>
      </header>
      {props.children}
      {props.advanced && <AdvancedFold>{props.advanced}</AdvancedFold>}
    </div>
  );
}
