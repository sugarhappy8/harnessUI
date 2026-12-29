import type { ReactNode } from "react";
import { DoneMark, useJustHappened } from "../light/Marks";
import type { StepStatus, TaskStatus } from "./types";

export const STATUS_LABEL: Record<TaskStatus, string> = {
  active: "Active",
  paused: "Paused",
  done: "Done",
};

/** The task's status, as a small chip. */
export function StatusChip(props: { status: TaskStatus }) {
  const tone =
    props.status === "active"
      ? "bg-accent/10 text-accent"
      : props.status === "paused"
        ? "bg-warning/10 text-warning"
        : "bg-success/10 text-success";
  return (
    <span
      data-task-status={props.status}
      className={"rounded-md px-1.5 py-0.5 text-xs font-medium " + tone}
      aria-label={`Status: ${STATUS_LABEL[props.status].toLowerCase()}`}
    >
      {STATUS_LABEL[props.status]}
    </span>
  );
}

/** Marks text the user wrote, so it can be told apart from what the model wrote. */
export function ByYou() {
  return <span className="ml-1.5 rounded tint px-1 text-xs text-fg-muted">written by you</span>;
}

/** A step's mark: a ring, half of it filled while the step is in progress, then a tick, drawn once
 *  when the step is ticked off in front of the person. Still in between: what works is the reply. */
export function StepMark(props: { status: StepStatus }) {
  const now = useJustHappened(props.status === "done");
  if (props.status === "done") return <DoneMark draw={now} />;
  const doing = props.status === "doing";
  return (
    <svg
      aria-hidden
      data-mark={props.status}
      width={16}
      height={16}
      viewBox="0 0 16 16"
      fill="none"
      className={`shrink-0 ${doing ? "text-accent" : "text-fg-muted"}`}
    >
      <circle cx="8" cy="8" r="6.75" stroke="currentColor" strokeWidth="1.5" />
      {doing && <path className="pop-on" style={{ transformOrigin: "center" }} fill="currentColor" d="M8 4a4 4 0 0 1 0 8z" />}
    </svg>
  );
}

export const STEP_LABEL: Record<StepStatus, string> = {
  todo: "to do",
  doing: "in progress",
  done: "done",
};

/** One part of the tab: a heading, an optional action, and its content. */
export function Section(props: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section aria-label={props.title} className="slab rounded-xl p-3 text-sm">
      <header className="mb-1.5 flex items-center justify-between gap-2">
        <h3 className="text-xs font-medium text-fg-muted">{props.title}</h3>
        {props.action}
      </header>
      {props.children}
    </section>
  );
}

export function when(ms: number): string {
  return new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** A small text button for a section's action. */
export function LinkButton(props: { label: string; onClick: () => void; ariaLabel?: string; disabled?: boolean }) {
  return (
    <button
      type="button"
      aria-label={props.ariaLabel}
      disabled={props.disabled}
      onClick={props.onClick}
      className="rounded px-1.5 py-0.5 text-xs text-accent hover:bg-bg-muted disabled:opacity-50"
    >
      {props.label}
    </button>
  );
}
