import { useEffect, useState } from "react";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo } from "../../lib/types";
import { NOTIFY_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";

// [0.4.0] Settings → General: system notices when a picture, a video or a download is ready
// or an approval waits, while the window is not in front. On unless saved as `false`
// (`settings::notifications_on` in src-tauri/src/settings.rs reads it the same way).

/** The setting's key ("notifications" in `src-tauri/src/settings.rs`). */
export const NOTIFICATIONS = "notifications";

export function Notifications() {
  const [on, setOn] = useState(true);
  const [error, setError] = useState<ErrorInfo | null>(null);
  useEffect(() => {
    let alive = true;
    ipc
      .getSetting<unknown>(NOTIFICATIONS)
      .then((v) => alive && setOn(v !== false))
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);

  async function change(next: boolean) {
    setError(null);
    setOn(next);
    try {
      await ipc.setSetting(NOTIFICATIONS, next);
    } catch (err) {
      setOn(!next);
      setError(toErrorInfo(err));
    }
  }

  return (
    <section aria-label={NOTIFY_WORDS.heading}>
      <h3 className="mb-1 text-sm font-medium">{NOTIFY_WORDS.heading}</h3>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={on} onChange={(e) => void change(e.target.checked)} />
        {NOTIFY_WORDS.label}
      </label>
      <p className="mt-1 text-xs text-fg-muted">{NOTIFY_WORDS.help}</p>
      {error && (
        <div className="mt-2">
          <ErrorBanner error={error} onDismiss={() => setError(null)} />
        </div>
      )}
    </section>
  );
}
