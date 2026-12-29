// [0.7.0 C14] Settings -> Scheduled tasks: list, run now, pause/resume, edit, delete, and run history.
import { useCallback, useEffect, useRef, useState } from "react";
import { CalendarClock, TriangleAlert, ChevronRight, ExternalLink, Pause, Pencil, Play, Trash2 } from "lucide-react";
import * as ipc from "../../lib/ipc";
import { listenInEffect } from "../../lib/listen";
import type { ErrorInfo, ScheduleRule, ScheduleRun, ScheduleSummary } from "../../lib/types";
import { SCHEDULES, scheduleRunWords } from "../../lib/words";
import { toErrorInfo, useApp } from "../../store/app";
import { useStudio } from "../../store/studio";
import { ConfirmDialog } from "../studio/ConfirmDialog";
import { ErrorBanner } from "../ErrorBanner";
import { RepeatDialog } from "../RepeatDialog";
import { SECONDARY_BUTTON } from "../studio/styles";
import { SettingsCard } from "./SettingsPage";
import { IconTile } from "../light/IconTile";
import { Reveal } from "../light/Reveal";
import { EmptyPanel } from "../light/Scene";
import { SkeletonLines } from "../light/Skeleton";
import { FOCUS_RING } from "../ui/styles";
import { StatusPill } from "./parts";
import { LINE_BUTTON } from "./styles";

function describeRule(rule: ScheduleRule): string {
  const time = rule.time;
  if (rule.kind === "daily") return `${SCHEDULES.kinds.daily} at ${time}`;
  if (rule.kind === "weekdays") return `${SCHEDULES.kinds.weekdays} at ${time}`;
  const day = SCHEDULES.weekdays[rule.weekday ?? 0] ?? SCHEDULES.weekdays[0];
  return `Every ${day} at ${time}`;
}

function describeRun(run: ScheduleRun): string {
  const { state, why } = scheduleRunWords(run);
  return `${run.dueAt.replace("T", " ")} · ${state}${why ? ` (${why})` : ""}`;
}

export function ScheduleSettings() {
  const [items, setItems] = useState<ScheduleSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // Apart from `error`: a list read again clears only its own failure, not why a task did not run.
  const [loadError, setLoadError] = useState<ErrorInfo | null>(null);
  const [editing, setEditing] = useState<ScheduleSummary | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<ScheduleSummary | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [openHistoryId, setOpenHistoryId] = useState<number | null>(null);
  const [runsById, setRunsById] = useState<Record<number, ScheduleRun[]>>({});
  const historySeqRef = useRef(0);
  /** `openHistoryId`, for the refresh a changed schedule starts. */
  const openHistoryRef = useRef<number | null>(null);
  const aliveRef = useRef(true);

  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
    };
  }, []);

  const loadRuns = useCallback(async (id: number) => {
    const seq = ++historySeqRef.current;
    try {
      const runs = await ipc.scheduleRuns(id, 20);
      if (aliveRef.current && seq === historySeqRef.current) {
        setRunsById((prev) => ({ ...prev, [id]: runs }));
      }
    } catch (err) {
      if (aliveRef.current && seq === historySeqRef.current) {
        setLoadError(toErrorInfo(err));
      }
    }
  }, []);

  const refresh = useCallback(async () => {
    try {
      const list = await ipc.schedulesList();
      setItems(list);
      setLoadError(null);
      const open = openHistoryRef.current;
      if (open !== null && list.some((s) => s.id === open)) void loadRuns(open);
    } catch (err) {
      setLoadError(toErrorInfo(err));
    } finally {
      setLoading(false);
    }
  }, [loadRuns]);

  useEffect(() => {
    let active = true;
    ipc
      .schedulesList()
      .then((list) => {
        if (!active) return;
        setItems(list);
        setLoadError(null);
      })
      .catch((err) => {
        if (active) setLoadError(toErrorInfo(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    if (!ipc.isTauri()) {
      return () => {
        active = false;
      };
    }
    const stopListen = listenInEffect(() =>
      ipc.onSchedulesChanged(() => {
        void refresh();
      }),
    );
    return () => {
      active = false;
      stopListen();
    };
  }, [refresh]);

  async function toggleHistory(id: number) {
    if (openHistoryId === id) {
      historySeqRef.current += 1;
      openHistoryRef.current = null;
      setOpenHistoryId(null);
      return;
    }
    openHistoryRef.current = id;
    setOpenHistoryId(id);
    await loadRuns(id);
  }

  async function runNow(id: number) {
    setBusyId(id);
    setError(null);
    try {
      await ipc.scheduleRunNow(id);
      await refresh();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusyId(null);
    }
  }

  async function togglePaused(s: ScheduleSummary) {
    setBusyId(s.id);
    setError(null);
    try {
      await ipc.scheduleSetPaused(s.id, !s.paused);
      await refresh();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusyId(null);
    }
  }

  async function remove(s: ScheduleSummary) {
    setBusyId(s.id);
    setError(null);
    try {
      await ipc.scheduleDelete(s.id);
      setConfirmDelete(null);
      await refresh();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusyId(null);
    }
  }

  function openChat(chatId: number) {
    useStudio.getState().showChat();
    void useApp
      .getState()
      .openChat(chatId)
      .then(() => {
        window.dispatchEvent(new Event("app:open-chat"));
      })
      .catch((err) => {
        if (aliveRef.current) setError(toErrorInfo(err));
      });
  }

  return (
    <div className="space-y-4 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      {loadError && <ErrorBanner error={loadError} onDismiss={() => setLoadError(null)} />}

      <SettingsCard
        title="Scheduled tasks"
        description={`${SCHEDULES.onlyWhileOpen} ${SCHEDULES.readOnlyNote}`}
      >
        {loading ? (
          <div className="space-y-4">
            <p className="text-xs text-fg-muted">Loading scheduled tasks…</p>
            <SkeletonLines />
          </div>
        ) : items.length === 0 ? (
          <EmptyPanel scene="schedule">{SCHEDULES.empty}</EmptyPanel>
        ) : (
          <ul className="space-y-3">
            {items.map((s) => {
              const busy = busyId === s.id;
              const expanded = openHistoryId === s.id;
              const runs = runsById[s.id];
              return (
                <li key={s.id} className="slab space-y-2.5 rounded-xl p-3.5">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <IconTile icon={CalendarClock} size="sm" tone={s.paused ? "plain" : "accent"} />
                  <div className="min-w-48 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="truncate font-medium">{s.name}</span>
                      {s.paused && (
                        <StatusPill>{SCHEDULES.paused}</StatusPill>
                      )}
                    </div>
                    <p className="mt-0.5 text-xs text-fg-muted">{describeRule(s.rule)}</p>
                    <p className="mt-1 line-clamp-2 text-xs text-fg-muted">{s.prompt}</p>
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void runNow(s.id)}
                      className={`${SECONDARY_BUTTON} flex items-center gap-1 text-xs`}
                    >
                      <Play size={12} aria-hidden />
                      {SCHEDULES.runNow}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void togglePaused(s)}
                      className={`${SECONDARY_BUTTON} flex items-center gap-1 text-xs`}
                    >
                      {s.paused ? <Play size={12} aria-hidden /> : <Pause size={12} aria-hidden />}
                      {s.paused ? SCHEDULES.resume : SCHEDULES.pause}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setEditing(s)}
                      aria-label={`${SCHEDULES.edit} ${s.name}`}
                      className={SECONDARY_BUTTON}
                    >
                      <Pencil size={12} aria-hidden />
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setConfirmDelete(s)}
                      aria-label={`${SCHEDULES.delete} ${s.name}`}
                      className={`${SECONDARY_BUTTON} text-danger`}
                    >
                      <Trash2 size={12} aria-hidden />
                    </button>
                  </div>
                </div>

                {s.missedRun && (
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg bg-warning/10 px-3 py-2 text-xs">
                    <TriangleAlert size={14} className="shrink-0 text-warning" aria-hidden />
                    <span className="min-w-0 flex-1">{SCHEDULES.missed(s.missedRun.dueAt)}</span>
                    <button type="button" disabled={busy} onClick={() => void runNow(s.id)} className={LINE_BUTTON}>
                      {SCHEDULES.runMissedNow}
                    </button>
                  </div>
                )}

                <div className="flex flex-wrap items-center justify-between gap-2 pt-1 text-xs text-fg-muted">
                  <div className="flex items-center gap-2">
                    {s.lastRun && (
                      <span>
                        {SCHEDULES.lastRun}: {scheduleRunWords(s.lastRun).state} ({s.lastRun.dueAt.replace("T", " ")})
                      </span>
                    )}
                    {s.lastRun?.chatId != null && (
                      <button
                        type="button"
                        onClick={() => openChat(s.lastRun!.chatId!)}
                        className="inline-flex items-center gap-1 text-accent underline"
                      >
                        <ExternalLink size={11} aria-hidden />
                        {SCHEDULES.openChat}
                      </button>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={() => void toggleHistory(s.id)}
                    aria-expanded={expanded}
                    className={`inline-flex items-center gap-1 rounded-md px-1 hover:text-fg ${FOCUS_RING}`}
                  >
                    <ChevronRight
                      size={12}
                      className={`transition-transform ${expanded ? "rotate-90" : ""}`}
                      aria-hidden
                    />
                    {SCHEDULES.historyTitle}
                  </button>
                </div>

                <Reveal open={expanded}>
                  <div className="border-t border-border/70 pt-2 text-xs">
                    {runs === undefined ? null : runs.length === 0 ? (
                      <p className="text-fg-muted">{SCHEDULES.noRuns}</p>
                    ) : (
                      <ul className="space-y-1">
                        {runs.map((r) => (
                          <li key={r.id} className="flex items-center justify-between gap-2 text-fg-muted">
                            <span>{describeRun(r)}</span>
                            {r.chatId != null && (
                              <button
                                type="button"
                                onClick={() => openChat(r.chatId!)}
                                className="text-accent underline"
                              >
                                {SCHEDULES.openChat}
                              </button>
                            )}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                </Reveal>
              </li>
            );
          })}
          </ul>
        )}
      </SettingsCard>

      <RepeatDialog
        open={editing !== null}
        onOpenChange={(next) => {
          if (!next) setEditing(null);
        }}
        existing={editing}
        onSaved={() => void refresh()}
      />

      <ConfirmDialog
        open={confirmDelete !== null}
        onOpenChange={(next) => {
          if (!next) setConfirmDelete(null);
        }}
        title={SCHEDULES.deleteTitle}
        body={SCHEDULES.deleteBody}
        cancelLabel={SCHEDULES.cancel}
        actionLabel={SCHEDULES.deleteConfirm}
        destructive
        onConfirm={() => {
          if (confirmDelete) void remove(confirmDelete);
        }}
      />
    </div>
  );
}
