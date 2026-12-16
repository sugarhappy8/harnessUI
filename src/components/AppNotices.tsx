import { useEffect, useState } from "react";
import { AlertTriangle, Info } from "lucide-react";
import * as ipc from "../lib/ipc";
import type { HotkeyStatus, Shortlist, ServiceLine, StartNotice } from "../lib/types";
import { CRASH_NOTICE, START_NOTICE } from "../lib/words";
import { UpdateBox, type UpdatePlacement } from "./UpdateBox";

function formatShortlist(list: Shortlist): string {
  const parts = [...list.names];
  if (list.more > 0) parts.push(START_NOTICE.andMore(list.more));
  return parts.join(", ");
}

function formatServices(services: ServiceLine[], more: number): string {
  const parts = services.map((s) => `${s.name} (${s.address})`);
  if (more > 0) parts.push(START_NOTICE.andMore(more));
  return parts.join(", ");
}

function restoreDetails(notice: Extract<StartNotice, { kind: "fromBackup" }>): string[] {
  const lines: string[] = [];
  if (notice.newServices.length > 0 || notice.newServicesMore > 0) {
    lines.push(START_NOTICE.newServices(formatServices(notice.newServices, notice.newServicesMore)));
  }
  if (notice.serversOff.names.length > 0 || notice.serversOff.more > 0) {
    lines.push(START_NOTICE.serversOff(formatShortlist(notice.serversOff)));
  }
  if (notice.serversKeys.names.length > 0 || notice.serversKeys.more > 0) {
    lines.push(START_NOTICE.serversKeys(formatShortlist(notice.serversKeys)));
  }
  if (notice.keysCleared.names.length > 0 || notice.keysCleared.more > 0) {
    lines.push(START_NOTICE.keysCleared(formatShortlist(notice.keysCleared)));
  }
  if (notice.foldersDropped > 0) lines.push(START_NOTICE.foldersDropped(notice.foldersDropped));
  if (notice.pathsCleared > 0) lines.push(START_NOTICE.pathsCleared(notice.pathsCleared));
  if (notice.keptExisting > 0) lines.push(START_NOTICE.keptExisting(notice.keptExisting));
  if (notice.notPlaced > 0) lines.push(START_NOTICE.notPlaced(notice.notPlaced));
  return lines;
}

interface BarItem {
  key: string;
  severity: "alert" | "status";
  title?: string;
  body: string;
  details?: string[];
  openLogs?: boolean;
}

/**
 * Notices for the whole main window: a bar at the top when the stop hotkey could not be
 * registered (ARCHITECTURE.md 4.2; stays until a later status says it works), start-up
 * crash/recovery/restore notices and live database-problem alerts (0.6.5 A1.7), and the
 * small floating box that says a new version is ready to install (`UpdateBox`).
 */
export function AppNotices(props: { onOpenSettings: (tab: string) => void; updatePlacement: UpdatePlacement }) {
  const [hotkey, setHotkey] = useState<HotkeyStatus | null>(null);
  const [crashed, setCrashed] = useState(false);
  const [dbProblem, setDbProblem] = useState(false);
  const [notices, setNotices] = useState<StartNotice[]>([]);
  const [dismissed, setDismissed] = useState<Record<string, true>>({});

  useEffect(() => {
    if (!ipc.isTauri()) return;
    let alive = true;
    const offs: (() => void)[] = [];
    const keep = (off: () => void) => {
      if (alive) offs.push(off);
      else off();
    };
    void ipc.onStopHotkeyStatus(setHotkey).then(keep);
    if (typeof ipc.onDbProblem === "function") {
      void ipc.onDbProblem(() => {
        if (alive) setDbProblem(true);
      }).then(keep);
    }
    // Events are not replayed, so also read what happened before this window listened.
    // Before the hotkey is first registered the status has no accelerator; skip that one.
    ipc
      .stopHotkeyStatus()
      .then((s) => {
        if (alive && s.accelerator) setHotkey((cur) => cur ?? s);
      })
      .catch(() => undefined);
    if (typeof ipc.takeStartNotices === "function") {
      ipc
        .takeStartNotices()
        .then((res) => {
          if (!alive || !res) return;
          if (res.crashed) setCrashed(true);
          if (res.dbProblem) setDbProblem(true);
          if (res.notices?.length) setNotices(res.notices);
        })
        .catch(() => undefined);
    }
    return () => {
      alive = false;
      offs.forEach((off) => off());
    };
  }, []);

  const dismiss = (key: string) => setDismissed((d) => ({ ...d, [key]: true }));
  const openLogs = () => {
    if (typeof ipc.openLogsFolder === "function") void ipc.openLogsFolder().catch(() => undefined);
  };

  const bars: BarItem[] = [];
  if (crashed && !dismissed["crash"]) {
    bars.push({
      key: "crash",
      severity: "alert",
      title: CRASH_NOTICE.title,
      body: CRASH_NOTICE.body,
      openLogs: true,
    });
  }
  if (dbProblem && !dismissed["db-problem"]) {
    bars.push({
      key: "db-problem",
      severity: "alert",
      body: START_NOTICE.dbProblem,
      openLogs: true,
    });
  }
  notices.forEach((n, idx) => {
    const key = `notice-${idx}-${n.kind}`;
    if (dismissed[key]) return;
    switch (n.kind) {
      case "fromCopy":
        bars.push({
          key,
          severity: "status",
          body: `${START_NOTICE.fromCopy(n.copyDate)} ${START_NOTICE.setAside}`,
        });
        break;
      case "fresh":
        bars.push({
          key,
          severity: "status",
          body: `${START_NOTICE.fresh} ${START_NOTICE.setAside}`,
        });
        break;
      case "fromBackup":
        bars.push({
          key,
          severity: "status",
          body: START_NOTICE.restored(n.backupDate),
          details: restoreDetails(n),
        });
        break;
      case "restoreFailed":
        bars.push({
          key,
          severity: "alert",
          body:
            n.why === "keychain"
              ? `${START_NOTICE.restoreFailed} ${START_NOTICE.restoreFailedKeychain}`
              : n.why === "partial"
                ? START_NOTICE.restorePartial
                : START_NOTICE.restoreFailed,
          openLogs: true,
        });
        break;
    }
  });

  const hotkeyFailed = hotkey !== null && hotkey.accelerator !== "" && !hotkey.registered;
  return (
    <>
      {hotkeyFailed && (
        <div className="shrink-0">
          <div
            role="alert"
            className="flex items-center gap-2 border-b border-warning/60 bg-warning/10 px-4 py-1.5 text-sm"
          >
            <AlertTriangle size={14} className="shrink-0 text-warning" aria-hidden />
            <span className="min-w-0 flex-1">
              The stop hotkey could not be registered. Choose another one in Settings → Permissions.
            </span>
            <button type="button" className="text-xs underline" onClick={() => props.onOpenSettings("permissions")}>
              Open Permissions
            </button>
          </div>
        </div>
      )}
      {bars.map((bar) => (
        <div key={bar.key} className="shrink-0">
          <div
            role={bar.severity}
            className={
              bar.severity === "alert"
                ? "flex flex-wrap items-start gap-2 border-b border-warning/60 bg-warning/10 px-4 py-2 text-sm"
                : "flex flex-wrap items-start gap-2 border-b border-border bg-bg-subtle px-4 py-2 text-sm"
            }
          >
            {bar.severity === "alert" ? (
              <AlertTriangle size={14} className="mt-0.5 shrink-0 text-warning" aria-hidden />
            ) : (
              <Info size={14} className="mt-0.5 shrink-0 text-accent" aria-hidden />
            )}
            <div className="min-w-0 flex-1 space-y-1">
              <p className="break-words">
                {bar.title && <span className="mr-1.5 font-medium">{bar.title}</span>}
                {bar.body}
              </p>
              {bar.details && bar.details.length > 0 && (
                <ul className="max-h-[33vh] list-disc space-y-0.5 overflow-y-auto pl-4 text-xs text-fg-muted">
                  {bar.details.map((line, i) => (
                    <li key={i} className="break-words">
                      {line}
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <div className="flex shrink-0 items-center gap-3 pt-0.5 text-xs">
              {bar.openLogs && (
                <button type="button" className="underline" onClick={openLogs}>
                  {CRASH_NOTICE.openLogs}
                </button>
              )}
              <button type="button" className="underline" onClick={() => dismiss(bar.key)}>
                {START_NOTICE.dismiss}
              </button>
            </div>
          </div>
        </div>
      ))}
      {/* Floats above the page (fixed), so it takes no room in the column. */}
      <UpdateBox placement={props.updatePlacement} />
    </>
  );
}
