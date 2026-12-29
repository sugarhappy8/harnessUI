import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { IconTile, type Tone } from "../light/IconTile";

const PILL_TONES: Record<Exclude<Tone, "lamp">, string> = {
  plain: "tint text-fg-muted",
  accent: "bg-accent/10 text-accent",
  success: "bg-success/10 text-success",
  warning: "bg-warning/10 text-warning",
  danger: "bg-danger/10 text-danger",
};

export type PillTone = keyof typeof PILL_TONES;

/** How one thing is, in a word or two beside its name. `mark` is for what a test looks for. */
export function StatusPill(props: {
  tone?: PillTone;
  children: ReactNode;
  mark?: Record<`data-${string}`, string>;
}) {
  return (
    <span
      {...props.mark}
      className={`inline-flex max-w-full items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium tabular-nums transition-colors ${PILL_TONES[props.tone ?? "plain"]}`}
    >
      {props.children}
    </span>
  );
}

/** A notice or a question on the page itself: one shape and one entrance on every page. An error
 *  is an `ErrorBanner`, which has the same shape and its details. */
export function PageNotice(props: {
  icon: LucideIcon;
  tone?: Tone;
  title?: ReactNode;
  children?: ReactNode;
  actions?: ReactNode;
  role?: "region" | "status" | "alert";
  label?: string;
  mark?: Record<`data-${string}`, string>;
}) {
  return (
    <div
      role={props.role}
      aria-label={props.label}
      {...props.mark}
      className="slab enter flex items-start gap-3 rounded-xl p-3 text-xs"
    >
      <IconTile icon={props.icon} tone={props.tone} size="sm" />
      <div className="min-w-0 flex-1 space-y-1.5 self-center">
        {props.title && <p className="text-sm font-medium break-words text-fg">{props.title}</p>}
        {props.children && <div className="space-y-1.5 leading-relaxed break-words text-fg-muted">{props.children}</div>}
        {props.actions && <div className="flex flex-wrap items-center gap-2 pt-1">{props.actions}</div>}
      </div>
    </div>
  );
}
