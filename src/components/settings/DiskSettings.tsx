// [0.7.0 B19] Settings -> Models and disk: one deduplicated overview of local models and disk space.
import { useCallback, useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import * as ipc from "../../lib/ipc";
import { formatBytes } from "../../lib/format";
import type { DiskItem, DiskKind, DiskOverview, ErrorInfo } from "../../lib/types";
import { DISK_WORDS, lastUsedWords } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useVoice } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { visiblePath } from "../FolderChip";
import { askAndRemoveChatModel } from "../models/Installed";
import * as studioApi from "../studio/api";
import { ConfirmDialog } from "../studio/ConfirmDialog";
import { dictateRemove } from "../../lib/dictate/api";
import { Tip } from "../ui/Tip";
import { SettingsCard } from "./SettingsPage";
import { Meter } from "../light/Meter";
import { EmptyPanel } from "../light/Scene";
import { SkeletonLines } from "../light/Skeleton";
import { StatusPill } from "./parts";
import { LINE_BUTTON } from "./styles";

interface PendingRemove {
  kind: DiskKind;
  item: DiskItem;
}

function itemLabel(item: DiskItem): string {
  if (item.lora) return DISK_WORDS.lora(item.name);
  if (item.upscaler) return DISK_WORDS.upscaler(item.name);
  return item.name;
}

function confirmCopy(pending: PendingRemove): { title: string; body: string } {
  const name = visiblePath(pending.item.name);
  if (pending.kind === "speech") {
    return {
      title: `Remove ${name}?`,
      body: "Its speech-to-text model files will be removed from the models folder. You can download it again any time.",
    };
  }
  if (pending.kind === "voice") {
    return {
      title: `Remove ${name}?`,
      body: "This removes the voice model files nothing else uses. Clips you already made stay.",
    };
  }
  if (pending.item.lora) {
    return {
      title: `Remove ${name}?`,
      body: "This removes the LoRA file from this computer. Pictures you already made stay.",
    };
  }
  if (pending.item.upscaler) {
    return {
      title: `Remove ${name}?`,
      body: "This removes the upscaler file from this computer. Pictures you already made stay.",
    };
  }
  return {
    title: `Remove ${name}?`,
    body: "This removes its files that no other model uses. Pictures and videos you already made stay.",
  };
}

/** Settings -> Models and disk (0.7.0 B19). */
export function DiskSettings() {
  const [overview, setOverview] = useState<DiskOverview | null>(null);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [pending, setPending] = useState<PendingRemove | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      setOverview(await ipc.diskOverview());
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let active = true;
    ipc
      .diskOverview()
      .then((res) => {
        if (active) setOverview(res);
      })
      .catch((err) => {
        if (active) setError(toErrorInfo(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, []);

  async function onRemoveClick(kind: DiskKind, item: DiskItem) {
    setNote(null);
    setError(null);
    if (kind === "chat") {
      setBusyId(`chat:${item.id}`);
      try {
        const installed = await ipc.listInstalledModels();
        const match = installed.find((m) => m.id === Number(item.id));
        if (!match) {
          await load();
          return;
        }
        const result = await askAndRemoveChatModel(match);
        if (result.removed) {
          setNote(result.note);
          await load();
        }
      } catch (err) {
        setError(toErrorInfo(err));
      } finally {
        setBusyId(null);
      }
      return;
    }
    setPending({ kind, item });
  }

  async function confirmRemove() {
    if (!pending) return;
    const { kind, item } = pending;
    setPending(null);
    setBusyId(`${kind}:${item.id}`);
    setError(null);
    try {
      if (kind === "pictures") {
        if (item.lora) {
          await studioApi.studioLoraDelete(item.id);
        } else if (item.upscaler) {
          await studioApi.studioUpscalerDelete(item.id);
        } else {
          await studioApi.studioLocalDelete(item.id);
        }
      } else if (kind === "voice") {
        await useVoice.getState().deleteModel(item.id);
      } else if (kind === "speech") {
        await dictateRemove();
      }
      await load();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusyId(null);
    }
  }

  const totalItems = overview?.groups.reduce((sum, g) => sum + g.items.length, 0) ?? 0;
  const dialog = pending ? confirmCopy(pending) : null;

  return (
    <div className="space-y-5 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      {note && (
        <p role="status" className="text-xs text-fg-muted">
          {note}
        </p>
      )}
      {loading && !overview && (
        <div className="space-y-4">
          <p className="text-xs text-fg-muted">{DISK_WORDS.loading}</p>
          <SkeletonLines lines={4} />
        </div>
      )}
      {overview && (
        <>
          <div className="slab enter space-y-3 rounded-xl px-4 py-3.5">
            <p className="font-medium break-words">
              {DISK_WORDS.total(
                formatBytes(overview.totalBytes),
                visiblePath(overview.modelsDir),
                overview.freeBytes === null ? null : formatBytes(overview.freeBytes),
              )}
            </p>
            {/* What the models take of the room they could have. */}
            {overview.freeBytes !== null && overview.totalBytes + overview.freeBytes > 0 && (
              <Meter value={overview.totalBytes / (overview.totalBytes + overview.freeBytes)} className="meter-wide" />
            )}
          </div>

          {totalItems === 0 && overview.otherBytes === 0 ? (
            <EmptyPanel scene="downloads">{DISK_WORDS.empty}</EmptyPanel>
          ) : (
            <div className="space-y-4">
              {overview.groups.map((group) => (
                <SettingsCard
                  key={group.kind}
                  title={DISK_WORDS.groups[group.kind]}
                  action={
                    <span className="flex items-center gap-2 text-xs text-fg-muted tabular-nums">
                      <Meter value={overview.totalBytes > 0 ? group.bytes / overview.totalBytes : 0} />
                      {formatBytes(group.bytes)}
                    </span>
                  }
                >
                  {group.items.length === 0 ? (
                    <p className="text-xs text-fg-muted">{DISK_WORDS.groupEmpty}</p>
                  ) : (
                    <ul className="space-y-1.5">
                      {group.items.map((item) => {
                        const rowKey = `${group.kind}:${item.id}`;
                        const busy = busyId === rowKey;
                        return (
                          <li
                            key={rowKey}
                            className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 slab rounded-lg px-3 py-2"
                          >
                            <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
                              <bdi dir="ltr" className="min-w-0 truncate font-medium">
                                {visiblePath(itemLabel(item))}
                              </bdi>
                              {item.inUse && (
                                <StatusPill tone="accent">{DISK_WORDS.inUse}</StatusPill>
                              )}
                              {item.shared && (
                                <Tip content={DISK_WORDS.sharedTip}>
                                  <span className="tint rounded-full px-2 py-0.5 text-xs text-fg-muted">
                                    {DISK_WORDS.shared}
                                  </span>
                                </Tip>
                              )}
                              {item.outside && (
                                <Tip content={DISK_WORDS.elsewhereTip}>
                                  <span className="tint rounded-full px-2 py-0.5 text-xs text-fg-muted">
                                    {DISK_WORDS.elsewhere}
                                  </span>
                                </Tip>
                              )}
                            </div>
                            <div className="flex shrink-0 flex-wrap items-center gap-3 text-xs text-fg-muted">
                              <span className="tabular-nums">{formatBytes(item.sizeBytes)}</span>
                              <span>
                                {DISK_WORDS.lastUsedLabel}: {lastUsedWords(item.lastUsedAt, item.lastUseRecorded)}
                              </span>
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => void onRemoveClick(group.kind, item)}
                                className={`${LINE_BUTTON} text-fg hover:text-danger`}
                              >
                                <Trash2 size={12} aria-hidden />
                                {DISK_WORDS.remove}
                              </button>
                            </div>
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </SettingsCard>
              ))}

              {overview.otherBytes > 0 && (
                <div className="groove flex items-baseline justify-between gap-2 pt-4 text-xs text-fg-muted">
                  <span>{DISK_WORDS.other}</span>
                  <span className="tabular-nums">{formatBytes(overview.otherBytes)}</span>
                </div>
              )}
            </div>
          )}
        </>
      )}

      {dialog && (
        <ConfirmDialog
          open={pending !== null}
          onOpenChange={(open) => {
            if (!open) setPending(null);
          }}
          title={dialog.title}
          body={dialog.body}
          cancelLabel="Cancel"
          actionLabel={DISK_WORDS.remove}
          destructive
          onConfirm={() => void confirmRemove()}
        />
      )}
    </div>
  );
}
