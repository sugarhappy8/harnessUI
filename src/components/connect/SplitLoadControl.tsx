import { useState } from "react";
import { ArrowLeftRight, Settings2 } from "lucide-react";
import type { DeviceDto, SplitStatus } from "../../lib/types";
import { formatBytes } from "../../lib/format";
import { CONNECT } from "../../lib/words";
import { useApp } from "../../store/app";
import { useConnect } from "../../store/connect";
import { SwitchField } from "../ui/SwitchField";
import { SelectField } from "../ui/SelectField";

const SPLIT_HEADROOM_BYTES = 1024 * 1024 * 1024;

function usableForSplit(bytes: number): number {
  if (bytes > SPLIT_HEADROOM_BYTES + SPLIT_HEADROOM_BYTES / 2) {
    return bytes - SPLIT_HEADROOM_BYTES;
  }
  return Math.floor((bytes * 3) / 4);
}

/**
 * Mirrors Rust `connect::memory::compute_even_split` for live pre-load previews.
 * Clamps to 15..=85 when both readings are known, and falls back to 50/50 (`known: false`).
 */
export function previewEvenSplit(
  localFreeBytes?: number | null,
  remoteFreeBytes?: number | null,
): { localPercent: number; remotePercent: number; known: boolean } {
  if (
    localFreeBytes != null &&
    remoteFreeBytes != null &&
    localFreeBytes > 0 &&
    remoteFreeBytes > 0
  ) {
    const ul = usableForSplit(localFreeBytes);
    const ur = usableForSplit(remoteFreeBytes);
    if (ul > 0 && ur > 0) {
      const total = ul + ur;
      const raw = Math.round((ul * 100) / total);
      const localPercent = Math.min(85, Math.max(15, raw));
      return { localPercent, remotePercent: 100 - localPercent, known: true };
    }
  }
  return { localPercent: 50, remotePercent: 50, known: false };
}

/** Shared dual-color split allocation bar used for both live active splits and pre-load previews. */
export function SplitAllocationBar(props: {
  peerName: string;
  localPercent: number;
  remotePercent: number;
  localFreeBytes?: number | null;
  remoteFreeBytes?: number | null;
  estimated?: boolean;
}) {
  return (
    <div
      data-split-allocation-bar={props.estimated ? "estimated" : "active"}
      className="space-y-1.5 rounded-lg border border-border/70 bg-surface p-2.5 text-xs"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 font-medium text-fg">
        <span>
          {props.estimated ? "Estimated split · " : ""}
          This computer {props.localPercent}%
          {props.localFreeBytes ? ` (${formatBytes(props.localFreeBytes)} free)` : ""}
        </span>
        <span>
          {props.peerName} {props.remotePercent}%
          {props.remoteFreeBytes ? ` (${formatBytes(props.remoteFreeBytes)} free)` : ""}
        </span>
      </div>
      <div className="flex h-2 w-full overflow-hidden rounded-full bg-bg-muted" aria-hidden>
        <div
          className="h-full bg-accent transition-[width] duration-300"
          style={{ width: `${props.localPercent}%` }}
        />
        <div
          className="h-full bg-success/80 transition-[width] duration-300"
          style={{ width: `${props.remotePercent}%` }}
        />
      </div>
    </div>
  );
}

/** Plain-English readiness hint for splitting a local model with `dev`. */
export function splitPeerReadiness(dev: DeviceDto): { text: string; tone: "ok" | "warn" | "muted" } {
  if (dev.link.state === "connected") {
    if (dev.link.route !== "lan") {
      return { text: CONNECT.splitNotLanHint, tone: "warn" };
    }
    if (dev.link.model || dev.link.loading) {
      return { text: CONNECT.splitBusyHint(dev.name), tone: "warn" };
    }
    return { text: CONNECT.splitReadyHint, tone: "ok" };
  }
  if (dev.link.state === "notSharing") {
    return { text: CONNECT.splitOffHint, tone: "warn" };
  }
  if (dev.link.state === "unreachable") {
    return { text: CONNECT.unreachableShort, tone: "muted" };
  }
  return { text: CONNECT.splitNotLanHint, tone: "muted" };
}

/** Switches `borrowMemory` on for `peerId` and off for all other paired peers so the active split pair is unambiguous. */
export async function setActiveSplitPeer(
  devices: readonly DeviceDto[],
  peerId: string,
  enabled: boolean,
): Promise<void> {
  const { setDeviceAllowed } = useConnect.getState();
  const disabledIds: string[] = [];
  if (enabled) {
    for (const d of devices) {
      if (d.id !== peerId && d.borrowMemory) {
        await setDeviceAllowed({ id: d.id, borrowMemory: false });
        disabledIds.push(d.id);
      }
    }
  }
  try {
    await setDeviceAllowed({ id: peerId, borrowMemory: enabled });
  } catch (err) {
    for (const prevId of disabledIds) {
      await setDeviceAllowed({ id: prevId, borrowMemory: true }).catch(() => undefined);
    }
    throw err;
  }
}

function openMyComputers() {
  window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "myComputers" }));
}

/** Compact one-click split-load bar shown inside ModelPicker when paired computers exist. */
export function SplitLoadPickerBar(props: {
  filterQuery: string;
  onBeforeNavigate?: () => void;
}) {
  const connectStatus = useConnect((s) => s.status);
  const devices = connectStatus?.devices ?? [];
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (devices.length === 0) return null;

  const q = props.filterQuery.trim().toLowerCase();
  if (
    q &&
    !["split", "share", "memory", "computer", "two", "2"].some((k) => k.includes(q) || q.includes(k)) &&
    !devices.some((d) => d.name.toLowerCase().includes(q))
  ) {
    return null;
  }

  const active = devices.find((d) => d.borrowMemory) ?? devices[0]!;
  const on = Boolean(active.borrowMemory);
  const readiness = splitPeerReadiness(active);
  const localFree = connectStatus?.localFreeMemoryBytes;
  const remoteFree = active.link.freeMemoryBytes;
  const est = previewEvenSplit(localFree, remoteFree);

  async function toggle() {
    setBusy(true);
    setError(null);
    try {
      await setActiveSplitPeer(devices, active.id, !on);
    } catch (err) {
      setError(
        err && typeof err === "object" && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err),
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      data-split-picker-bar
      className="mx-1.5 my-1.5 space-y-1.5 rounded-lg border border-border/80 bg-bg-muted/40 px-2.5 py-2 text-xs"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5 font-medium text-fg">
          <ArrowLeftRight size={13} className="shrink-0 text-accent" aria-hidden />
          <span className="truncate">{CONNECT.splitPickerToggle(active.name)}</span>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            disabled={busy}
            aria-pressed={on}
            onClick={() => void toggle()}
            className={
              "rounded-md border px-2 py-0.5 text-xs font-medium transition-colors disabled:opacity-50 " +
              (on
                ? "border-accent/50 bg-accent/15 text-accent"
                : "border-border bg-surface text-fg-muted hover:text-fg")
            }
          >
            {on ? "On" : "Off"}
          </button>
          <button
            type="button"
            onClick={() => {
              props.onBeforeNavigate?.();
              openMyComputers();
            }}
            aria-label={CONNECT.splitOpenMyComputers}
            className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-xs text-fg-muted hover:bg-bg-muted hover:text-fg"
          >
            <Settings2 size={12} aria-hidden />
            {CONNECT.splitPickerSetup}
          </button>
        </div>
      </div>
      <p
        className={
          readiness.tone === "ok"
            ? "text-success"
            : readiness.tone === "warn"
              ? "text-warning"
              : "text-fg-muted"
        }
      >
        {est.known
          ? `Est. ${est.localPercent}/${est.remotePercent}% (${formatBytes(localFree!)} / ${formatBytes(remoteFree!)} free)`
          : CONNECT.splitAutoBadge}{" "}
        · {readiness.text}
      </p>
      {error && (
        <p role="alert" className="text-danger">
          {error}
        </p>
      )}
    </div>
  );
}

/** Full split-load card shown in ModelSettings right beside memory placement controls. */
export function SplitLoadSettingsCard(props: {
  loaded: boolean;
  split: SplitStatus | null | undefined;
  onRestart?: () => void;
}) {
  const connectStatus = useConnect((s) => s.status);
  const devices = connectStatus?.devices ?? [];
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** The computer whose memory the loaded model was started with (null: none), kept from the first
   *  change made here; undefined while nothing was changed since the load. */
  const [peerAtLoad, setPeerAtLoad] = useState<string | null | undefined>(undefined);
  const runtimeState = useApp((s) => s.runtime?.state);
  const running = props.loaded && (runtimeState === undefined || runtimeState === "ready");
  // Any restart, from whichever control, starts the model with the choice made here.
  if (peerAtLoad !== undefined && !running) setPeerAtLoad(undefined);

  if (devices.length === 0) {
    return (
      <div
        data-split-settings-empty
        className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border/80 bg-bg-muted/30 px-3 py-2.5 text-xs text-fg-muted"
      >
        <span className="flex items-center gap-1.5">
          <ArrowLeftRight size={13} className="shrink-0" aria-hidden />
          {CONNECT.splitNeedPairHint}
        </span>
        <button
          type="button"
          onClick={openMyComputers}
          className="shrink-0 font-medium text-fg underline hover:text-accent"
        >
          {CONNECT.splitOpenMyComputers}
        </button>
      </div>
    );
  }

  const active = devices.find((d) => d.borrowMemory) ?? devices[0]!;
  const enabled = Boolean(active.borrowMemory);
  const peerNow = enabled ? active.id : null;
  const needsRestart = running && peerAtLoad !== undefined && peerAtLoad !== peerNow;
  const readiness = splitPeerReadiness(active);
  const split = props.split ?? null;
  const showActiveBar =
    props.loaded &&
    split?.state === "active" &&
    split.localPercent != null &&
    split.remotePercent != null;

  async function applyPeer(peerId: string, nextOn: boolean) {
    setBusy(true);
    setError(null);
    try {
      await setActiveSplitPeer(devices, peerId, nextOn);
      if (running) setPeerAtLoad((was) => (was === undefined ? peerNow : was));
    } catch (err) {
      setError(
        err && typeof err === "object" && "message" in err
          ? String((err as { message: unknown }).message)
          : String(err),
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <section
      data-split-settings-card
      aria-label={CONNECT.splitPickerTitle}
      className="space-y-3 rounded-xl border border-border/80 bg-bg-muted/25 p-3.5"
    >
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="space-y-0.5">
          <p className="flex items-center gap-1.5 text-sm font-medium text-fg">
            <ArrowLeftRight size={14} className="shrink-0 text-accent" aria-hidden />
            {CONNECT.splitPickerTitle}
          </p>
          <p className="text-xs text-fg-muted">{CONNECT.splitPickerAutoNote}</p>
        </div>
        <button
          type="button"
          onClick={openMyComputers}
          className="text-xs text-fg-muted underline hover:text-fg"
        >
          {CONNECT.splitOpenMyComputers}
        </button>
      </div>

      <SwitchField
        label={CONNECT.splitPickerToggle(active.name)}
        description={readiness.text}
        checked={enabled}
        disabled={busy}
        onChange={(checked) => void applyPeer(active.id, checked)}
      />

      {devices.length > 1 && (
        <SelectField
          id="model-split-peer"
          label="Paired computer"
          value={active.id}
          disabled={busy}
          options={devices.map((d) => ({ value: d.id, label: d.name }))}
          onChange={(id) => void applyPeer(id, true)}
        />
      )}

      {error && (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}

      {showActiveBar && split ? (
        <SplitAllocationBar
          peerName={split.peerName}
          localPercent={split.localPercent!}
          remotePercent={split.remotePercent!}
          localFreeBytes={split.localFreeBytes}
          remoteFreeBytes={split.remoteFreeBytes}
        />
      ) : props.loaded && split?.state === "active" ? (
        <p className="text-xs text-fg-muted">{CONNECT.splitActiveFitted(split.peerName)}</p>
      ) : enabled ? (
        (() => {
          const localFree = connectStatus?.localFreeMemoryBytes;
          const remoteFree = active.link.freeMemoryBytes;
          const est = previewEvenSplit(localFree, remoteFree);
          return est.known ? (
            <SplitAllocationBar
              peerName={active.name}
              localPercent={est.localPercent}
              remotePercent={est.remotePercent}
              localFreeBytes={localFree}
              remoteFreeBytes={remoteFree}
              estimated
            />
          ) : (
            <p className="text-xs text-fg-muted">
              Balances automatically from free memory when you load a model.
            </p>
          );
        })()
      ) : null}

      {props.loaded && split?.state === "fallback" && (
        <p role="status" className="text-xs text-warning">
          {CONNECT.splitFallback(split.peerName, split.fallbackReason)}
        </p>
      )}

      {needsRestart && props.onRestart && (
        <div className="flex items-center justify-between gap-2 rounded-lg border border-warning/40 bg-warning/10 px-2.5 py-1.5 text-xs">
          <span className="text-warning">{CONNECT.splitPickerReloadHint}</span>
          <button
            type="button"
            onClick={() => {
              setPeerAtLoad(undefined);
              props.onRestart?.();
            }}
            className="font-medium text-fg underline hover:text-accent"
          >
            Apply and restart
          </button>
        </div>
      )}
    </section>
  );
}
