// [0.6.5 B16.2] Shared Settings page frame: title + one-sentence lead, controls, and closed Advanced fold.
import type { ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import { SETTINGS_PLAIN_WORDS } from "../../lib/words";
import { IconTile } from "../light/IconTile";
import { FOCUS_RING } from "../ui/styles";
import { SECTION_ICONS } from "./icons";
import { SETTINGS_SECTIONS, type SettingsSection } from "./sections";

/** A fold of a page: its heading with the chevron all folds have. What it holds comes in as every
 *  `<details>` does (styles/motion.css). */
export function Fold(props: { label: string; children: ReactNode; className?: string; advanced?: boolean }) {
  return (
    <details data-advanced={props.advanced ? "" : undefined} className={`group/fold ${props.className ?? ""}`}>
      <summary
        className={`flex w-fit cursor-pointer list-none items-center gap-1.5 rounded-md py-0.5 pr-2 text-sm font-medium text-fg-muted select-none hover:text-fg [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}
      >
        <ChevronRight size={14} aria-hidden className="shrink-0 transition-transform group-open/fold:rotate-90" />
        {props.label}
      </summary>
      <div className="mt-3 space-y-4">{props.children}</div>
    </details>
  );
}

/** Closed-by-default Advanced disclosure used for rarely changed settings. */
export function AdvancedFold(props: { children: ReactNode; label?: string }) {
  return (
    <Fold advanced label={props.label ?? SETTINGS_PLAIN_WORDS.advanced} className="groove pt-3">
      {props.children}
    </Fold>
  );
}

/** One part of a page, under a groove: used inside Settings pages to group related settings clearly. */
export function SettingsCard(props: {
  title?: string;
  headingId?: string;
  description?: string;
  badge?: ReactNode;
  action?: ReactNode;
  ariaLabel?: string;
  children: ReactNode;
}) {
  const labelledBy = props.headingId && props.title ? props.headingId : undefined;
  return (
    <section
      aria-labelledby={labelledBy}
      aria-label={labelledBy ? undefined : (props.ariaLabel ?? props.title)}
      className="groove space-y-3 pt-5"
    >
      {(props.title || props.description || props.badge || props.action) && (
        <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
          <div className="min-w-72 flex-1 space-y-0.5">
            {(props.title || props.badge) && (
              <div className="flex flex-wrap items-center gap-2">
                {props.title && (
                  <h3 id={props.headingId} className="text-section text-fg">
                    {props.title}
                  </h3>
                )}
                {props.badge}
              </div>
            )}
            {props.description && <p className="text-xs text-fg-muted">{props.description}</p>}
          </div>
          {props.action && <div className="shrink-0">{props.action}</div>}
        </div>
      )}
      {props.children}
    </section>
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
    <div data-settings-page={props.section} className="space-y-6">
      <header className="flex items-start gap-3.5">
        <IconTile icon={SECTION_ICONS[props.section]} size="lg" />
        <div className="min-w-0 space-y-0.5">
          <h2 className="text-view-title">{title}</h2>
          <p className="text-sm text-fg-muted">{lead}</p>
        </div>
      </header>
      {props.children}
      {props.advanced && <AdvancedFold>{props.advanced}</AdvancedFold>}
    </div>
  );
}
