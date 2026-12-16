import { Monitor, X } from "lucide-react";
import { CONNECT } from "../../lib/words";
import { useConnect } from "../../store/connect";

/**
 * Slim bar at the top of the host window (above the main content, never covering the chat header)
 * when a paired computer is actively using this computer's graphics card, or right after clicking
 * *Stop* to offer *Switch on again* (CN1.12, CN1.13).
 */
export function UsingBar() {
  const status = useConnect((s) => s.status);
  const stoppedBanner = useConnect((s) => s.stoppedBanner);
  const notice = useConnect((s) => s.notice);
  const stopNow = useConnect((s) => s.stopNow);
  const setSharing = useConnect((s) => s.setSharing);
  const dismissStoppedBanner = useConnect((s) => s.dismissStoppedBanner);
  const clearNotice = useConnect((s) => s.clearNotice);

  const usingNow = status?.usingNow ?? [];
  const activeNames = usingNow.map((u) => u.name).join(", ");

  if (usingNow.length > 0) {
    return (
      <div
        role="status"
        data-connect-using-bar="active"
        className="flex shrink-0 items-center justify-between gap-3 border-b border-accent/30 bg-accent/10 px-4 py-1.5 text-xs text-fg"
      >
        <div className="flex min-w-0 items-center gap-2">
          <Monitor size={13} className="shrink-0 text-accent" aria-hidden />
          <span className="truncate font-medium">{CONNECT.usingBar(activeNames)}</span>
        </div>
        <button
          type="button"
          onClick={() => void stopNow().catch(() => undefined)}
          className="shrink-0 rounded-md border border-border bg-surface px-2.5 py-0.5 text-xs font-medium hover:bg-bg-muted"
        >
          {CONNECT.usingBarStop}
        </button>
      </div>
    );
  }

  if (stoppedBanner && !status?.sharing) {
    return (
      <div
        role="status"
        data-connect-using-bar="stopped"
        className="flex shrink-0 items-center justify-between gap-3 border-b border-border bg-bg-muted/80 px-4 py-1.5 text-xs text-fg"
      >
        <span>{CONNECT.usingBarStopped}</span>
        <div className="flex shrink-0 items-center gap-2">
          <button
            type="button"
            onClick={() => void setSharing(true).catch(() => undefined)}
            className="rounded-md border border-border bg-surface px-2.5 py-0.5 text-xs font-medium hover:bg-bg-muted"
          >
            {CONNECT.usingBarSwitchOn}
          </button>
          <button
            type="button"
            aria-label={CONNECT.cancel}
            onClick={dismissStoppedBanner}
            className="rounded p-0.5 text-fg-muted hover:bg-bg-muted hover:text-fg"
          >
            <X size={13} aria-hidden />
          </button>
        </div>
      </div>
    );
  }

  if (notice) {
    return (
      <div
        role="status"
        data-connect-using-bar="notice"
        className="flex shrink-0 items-center justify-between gap-3 border-b border-border bg-bg-muted/70 px-4 py-1.5 text-xs text-fg"
      >
        <span className="truncate">{notice}</span>
        <button
          type="button"
          aria-label={CONNECT.cancel}
          onClick={clearNotice}
          className="shrink-0 rounded p-0.5 text-fg-muted hover:bg-bg-muted hover:text-fg"
        >
          <X size={13} aria-hidden />
        </button>
      </div>
    );
  }

  return null;
}
