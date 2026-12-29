import { Monitor, X } from "lucide-react";
import { CONNECT } from "../../lib/words";
import { useConnect } from "../../store/connect";
import { IconTile } from "../light/IconTile";
import { ICON_BUTTON } from "../studio/styles";

/** The shape of the app's other bars at the top (`TopBar` in AppNotices). */
const BAR =
  "enter-fade flex min-h-11 shrink-0 items-center justify-between gap-3 border-b border-border bg-surface px-4 py-1.5 text-xs text-fg";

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
        className={BAR}
      >
        <div className="flex min-w-0 items-center gap-2">
          <IconTile icon={Monitor} size="sm" tone="lamp" />
          <span className="truncate font-medium">{CONNECT.usingBar(activeNames)}</span>
        </div>
        <button
          type="button"
          onClick={() => void stopNow().catch(() => undefined)}
          className="shrink-0 raised rounded-lg px-2.5 py-1 text-xs font-medium"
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
        className={BAR}
      >
        <span>{CONNECT.usingBarStopped}</span>
        <div className="flex shrink-0 items-center gap-2">
          <button
            type="button"
            onClick={() => void setSharing(true).catch(() => undefined)}
            className="raised rounded-lg px-2.5 py-1 text-xs font-medium"
          >
            {CONNECT.usingBarSwitchOn}
          </button>
          <button
            type="button"
            aria-label={CONNECT.cancel}
            onClick={dismissStoppedBanner}
            className={ICON_BUTTON}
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
        className={BAR}
      >
        <span className="truncate">{notice}</span>
        <button
          type="button"
          aria-label={CONNECT.cancel}
          onClick={clearNotice}
          className={ICON_BUTTON}
        >
          <X size={13} aria-hidden />
        </button>
      </div>
    );
  }

  return null;
}
