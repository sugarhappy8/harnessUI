import { useState, type ReactNode } from "react";
import { CircleAlert, Info, X } from "lucide-react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { ErrorInfo } from "../lib/types";
import { isTauri } from "../lib/ipc";
import { useInputDelay } from "../lib/useInputDelay";
import { COPY_DETAILS } from "../lib/words";
import { CARD_BUTTON, ICON_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";

/** A plain-language error with a next step and the technical details behind
 *  "Copy details". Never a raw stack trace (ARCHITECTURE.md 15).
 *
 *  [0.3.0 C3] A Studio card: its icon in a soft tile of its colour (danger for an error, warning
 *  for a notice), its two lines, then its buttons under them; Dismiss at the top right. */
export function ErrorBanner(props: {
  error: ErrorInfo;
  onDismiss?: () => void;
  /** "notice": the app stopped on purpose and nothing is broken (a limit was reached). */
  tone?: "error" | "notice";
  /** The one thing to do about it, as a button. With `delayMs`, clicks on it are ignored for
   *  that long after it appears and after the app brings its window back (`useInputDelay`).
   *  [0.5.0 B3.4] `secondary` draws it as `SECONDARY_BUTTON` when another main button takes precedence. */
  action?: { label: string; onClick: () => void; delayMs?: number; secondary?: boolean };
  /** A second thing to do, beside the first in a quieter button (Task WW1). */
  also?: { label: string; onClick: () => void };
  /** [0.5.0 B3] Buttons of the caller's own, drawn first in the row, ahead of the action, the
   *  second action and Copy details: a too-long chat's choices (MemoryErrorActions), which need
   *  what `action` cannot carry (off while a summary is written, a hint, a busy mark). */
  children?: ReactNode;
}) {
  const notice = props.tone === "notice";
  const [copied, setCopied] = useState(false);
  async function copy() {
    const text = `${props.error.message}\n${props.error.nextStep}\ncode: ${props.error.code}\n\n${props.error.details}`;
    try {
      if (isTauri()) await writeText(text);
      else await navigator.clipboard.writeText(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  }
  const Icon = notice ? Info : CircleAlert;
  return (
    <div
      role={notice ? "status" : "alert"}
      className="enter flex items-start gap-3 rounded-2xl border border-border bg-surface p-4 text-sm shadow-soft"
    >
      <span
        className={
          "grid size-8 shrink-0 place-items-center rounded-lg " +
          (notice ? "bg-warning/10 text-warning" : "bg-danger/10 text-danger")
        }
      >
        <Icon size={16} aria-hidden />
      </span>
      <div className="min-w-0 flex-1 pt-1.5">
        <p className="font-medium break-words">{props.error.message}</p>
        {props.error.nextStep && <p className="break-words text-fg-muted">{props.error.nextStep}</p>}
        {(props.children || props.action || props.also || props.error.details) && (
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
            {props.children}
            {props.action &&
              (props.action.delayMs === undefined ? (
                // No focus ring of its own: `.btn-primary`'s shadow would cover it, so it keeps
                // the page's focus outline.
                <button
                  type="button"
                  className={props.action.secondary ? SECONDARY_BUTTON : PRIMARY_BUTTON}
                  onClick={props.action.onClick}
                >
                  {props.action.label}
                </button>
              ) : (
                <DelayedAction
                  label={props.action.label}
                  onClick={props.action.onClick}
                  delayMs={props.action.delayMs}
                  secondary={props.action.secondary}
                />
              ))}
            {props.also && (
              <button type="button" className={CARD_BUTTON} onClick={props.also.onClick}>
                {props.also.label}
              </button>
            )}
            {props.error.details && (
              <button type="button" className={`${CARD_BUTTON} text-fg-muted`} onClick={() => void copy()}>
                {copied ? COPY_DETAILS.done : COPY_DETAILS.label}
              </button>
            )}
          </div>
        )}
      </div>
      {props.onDismiss && (
        <button type="button" aria-label="Dismiss" onClick={props.onDismiss} className={`${ICON_BUTTON} -mr-1`}>
          <X size={14} aria-hidden />
        </button>
      )}
    </div>
  );
}

/** The action button with an input delay, which starts when the button appears. */
function DelayedAction(props: { label: string; onClick: () => void; delayMs: number; secondary?: boolean }) {
  const { armed, armedRef } = useInputDelay(props.delayMs);
  return (
    <button
      type="button"
      aria-disabled={!armed}
      className={`${props.secondary ? SECONDARY_BUTTON : PRIMARY_BUTTON} aria-disabled:opacity-50`}
      onClick={() => armedRef.current && props.onClick()}
    >
      {props.label}
    </button>
  );
}
