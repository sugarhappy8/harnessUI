import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, Monitor, Plus, Trash2 } from "lucide-react";
import type { ConnectBlockedReason, DeviceDto, ErrorInfo } from "../../lib/types";
import { CONNECT, isAppleComputer } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useConnect } from "../../store/connect";
import { ErrorBanner } from "../ErrorBanner";
import { PairDialog } from "../connect/PairDialog";
import { SECONDARY_BUTTON } from "../studio/styles";

const MACOS_LOCAL_NETWORK_URL =
  "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork";

function connectionLine(dev: DeviceDto): string {
  const { state, route } = dev.link;
  if (state === "connected") {
    if (route === "direct") return CONNECT.connectedDirect;
    if (route === "relay") return CONNECT.connectedRelay;
    return CONNECT.connectedLan;
  }
  switch (state) {
    case "connecting":
      return CONNECT.connecting;
    case "unreachable":
      return CONNECT.unreachableShort;
    case "notSharing":
      return CONNECT.notSharingShort;
    case "notAllowed":
      return CONNECT.notAllowedShort;
    case "removed":
      return CONNECT.removedShort;
    case "newer":
      return CONNECT.newerShort;
    case "older":
      return CONNECT.olderShort;
    default:
      return CONNECT.notConnected;
  }
}

function blockedWords(reason: ConnectBlockedReason | null | undefined): string {
  switch (reason) {
    case "localNetwork":
      return CONNECT.blockedLocalNetwork;
    case "publicProfile":
      return CONNECT.blockedPublicProfile;
    case "firewall":
      return CONNECT.blockedFirewall;
    default:
      return CONNECT.blockedFirewall;
  }
}

/**
 * Settings → My computers (0.6.0 CN1.10, CN1.14).
 * Responsive down to 720×480: full-width fields, wrapping help lines, and stacked paired rows.
 */
export function MyComputers() {
  const status = useConnect((s) => s.status);
  const refresh = useConnect((s) => s.refresh);
  const setSharing = useConnect((s) => s.setSharing);
  const setName = useConnect((s) => s.setName);
  const setOptions = useConnect((s) => s.setOptions);
  const removeDevice = useConnect((s) => s.removeDevice);
  const setDeviceAllowed = useConnect((s) => s.setDeviceAllowed);
  const openPairDialog = useConnect((s) => s.openPairDialog);

  const [nameDraft, setNameDraft] = useState<string | null>(null);
  const [nameError, setNameError] = useState<string | null>(null);
  const [confirmRemoveId, setConfirmRemoveId] = useState<string | null>(null);
  const [showSystemNotice, setShowSystemNotice] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const currentName = nameDraft ?? status?.name ?? "";
  const isMac = isAppleComputer();

  async function saveName() {
    const trimmed = currentName.trim();
    if (!trimmed) {
      setNameError(CONNECT.nameEmpty);
      return;
    }
    setNameError(null);
    if (status && trimmed === status.name) {
      setNameDraft(null);
      return;
    }
    setError(null);
    try {
      await setName(trimmed);
      setNameDraft(null);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function toggleSharing(next: boolean) {
    if (next && status && !status.firstNoticeSeen && !showSystemNotice) {
      setShowSystemNotice(true);
      return;
    }
    setShowSystemNotice(false);
    setBusy(true);
    setError(null);
    try {
      await setSharing(next);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function updateOptions(patch: {
    allowRemoteLoad?: boolean;
    autoStopMinutes?: number;
    keepAwake?: boolean;
  }) {
    setError(null);
    try {
      await setOptions(patch);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function updateDevice(id: string, patch: { canUseMine?: boolean; iUseTheirs?: boolean }) {
    setError(null);
    try {
      await setDeviceAllowed({ id, ...patch });
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function confirmRemove(id: string) {
    setError(null);
    try {
      await removeDevice(id);
      setConfirmRemoveId(null);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  const devices = status?.devices ?? [];

  return (
    <div className="space-y-6" data-settings-my-computers>
      <div className="space-y-1">
        <h3 className="text-sm font-semibold">{CONNECT.title}</h3>
        <p className="text-xs leading-relaxed text-fg-muted">{CONNECT.intro}</p>
      </div>

      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

      {/* This computer */}
      <section aria-label={CONNECT.thisComputer} className="space-y-4 rounded-xl border border-border p-4">
        <h4 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">
          {CONNECT.thisComputer}
        </h4>

        {/* Name field */}
        <div className="space-y-1">
          <label htmlFor="connect-computer-name" className="block text-xs font-medium">
            {CONNECT.nameLabel}
          </label>
          <div className="flex flex-wrap gap-2">
            <input
              id="connect-computer-name"
              type="text"
              maxLength={40}
              value={currentName}
              onChange={(e) => {
                setNameDraft(e.target.value);
                if (nameError && e.target.value.trim()) setNameError(null);
              }}
              onBlur={() => void saveName()}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void saveName();
                }
              }}
              className="w-full min-w-0 flex-1 rounded-lg border border-border bg-bg px-3 py-1.5 text-sm"
            />
          </div>
          {nameError && (
            <p role="alert" className="text-xs text-danger">
              {nameError}
            </p>
          )}
        </div>

        {/* Sharing switch */}
        <div className="space-y-2">
          <label className="flex cursor-pointer items-start gap-2.5 text-sm">
            <input
              type="checkbox"
              checked={status?.sharing ?? false}
              disabled={busy}
              onChange={(e) => void toggleSharing(e.target.checked)}
              className="mt-0.5 size-4 shrink-0 rounded accent-accent"
            />
            <span className="min-w-0 flex-1">
              <span className="block font-medium">{CONNECT.sharingSwitch}</span>
              <span className="block text-xs leading-relaxed text-fg-muted">{CONNECT.sharingHelp}</span>
            </span>
          </label>

          {/* One-time OS firewall / Local Network notice before first switch-on */}
          {showSystemNotice && (
            <div
              role="region"
              aria-label={isMac ? CONNECT.noticeMacTitle : CONNECT.noticeWinTitle}
              className="space-y-2 rounded-lg border border-accent/40 bg-accent/10 p-3 text-xs"
            >
              <p className="font-medium text-fg">
                {isMac ? CONNECT.noticeMacTitle : CONNECT.noticeWinTitle}
              </p>
              <p className="leading-relaxed text-fg-muted">
                {isMac ? CONNECT.noticeMacBody : CONNECT.noticeWinBody}
              </p>
              <div className="flex flex-wrap gap-2 pt-0.5">
                <button
                  type="button"
                  onClick={() => void toggleSharing(true)}
                  className="btn-primary inline-flex items-center justify-center rounded-lg px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  {CONNECT.noticeContinue}
                </button>
                <button
                  type="button"
                  onClick={() => setShowSystemNotice(false)}
                  className={SECONDARY_BUTTON}
                >
                  {CONNECT.cancel}
                </button>
              </div>
            </div>
          )}

          {/* Live state line when sharing is on or blocked */}
          {status && (status.sharing || status.state === "blocked") && (
            <div className="space-y-1.5 pl-6 text-xs" data-connect-state={status.state}>
              {status.state === "ready" && (
                <p className="font-medium text-success">{CONNECT.stateReady}</p>
              )}
              {status.state === "blocked" && (
                <div className="space-y-2 rounded-lg border border-warning/40 bg-warning/10 p-3">
                  <div className="flex items-start gap-2 text-warning">
                    <AlertTriangle size={14} className="mt-0.5 shrink-0" aria-hidden />
                    <div className="min-w-0 space-y-1">
                      <p className="font-medium">{CONNECT.stateBlocked}</p>
                      <p className="leading-relaxed text-fg-muted">
                        {blockedWords(status.blockedReason)}
                      </p>
                    </div>
                  </div>
                  {status.blockedReason === "localNetwork" && (
                    <button
                      type="button"
                      onClick={() => void openUrl(MACOS_LOCAL_NETWORK_URL).catch(() => undefined)}
                      className={SECONDARY_BUTTON}
                    >
                      {CONNECT.openSystemSettings}
                    </button>
                  )}
                </div>
              )}
            </div>
          )}
        </div>

        {/* Three host options */}
        <div className="space-y-3 border-t border-border pt-3">
          <label className="flex cursor-pointer items-start gap-2.5 text-sm">
            <input
              type="checkbox"
              checked={status?.allowRemoteLoad ?? false}
              onChange={(e) => void updateOptions({ allowRemoteLoad: e.target.checked })}
              className="mt-0.5 size-4 shrink-0 rounded accent-accent"
            />
            <span className="min-w-0 flex-1">
              <span className="block text-xs font-medium">{CONNECT.allowRemoteLoad}</span>
              <span className="block text-xs leading-relaxed text-fg-muted">
                {CONNECT.allowRemoteLoadHelp}
              </span>
            </span>
          </label>

          <div className="space-y-1">
            <label htmlFor="connect-auto-stop" className="block text-xs font-medium">
              {CONNECT.autoStopLabel}
            </label>
            <select
              id="connect-auto-stop"
              value={status?.autoStopMinutes ?? 1440}
              onChange={(e) => void updateOptions({ autoStopMinutes: Number(e.target.value) })}
              className="w-full rounded-lg border border-border bg-bg px-3 py-1.5 text-xs"
            >
              <option value={60}>{CONNECT.autoStopHour}</option>
              <option value={1440}>{CONNECT.autoStopDay}</option>
              <option value={0}>{CONNECT.autoStopNever}</option>
            </select>
          </div>

          <label className="flex cursor-pointer items-start gap-2.5 text-sm">
            <input
              type="checkbox"
              checked={status?.keepAwake ?? false}
              onChange={(e) => void updateOptions({ keepAwake: e.target.checked })}
              className="mt-0.5 size-4 shrink-0 rounded accent-accent"
            />
            <span className="min-w-0 flex-1">
              <span className="block text-xs font-medium">{CONNECT.keepAwake}</span>
              <span className="block text-xs leading-relaxed text-fg-muted">
                {CONNECT.keepAwakeHelp}
              </span>
            </span>
          </label>
        </div>
      </section>

      {/* Paired computers */}
      <section aria-label={CONNECT.pairedComputers} className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h4 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">
            {CONNECT.pairedComputers}
          </h4>
          <button
            type="button"
            onClick={openPairDialog}
            className="btn-primary inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium disabled:opacity-50"
          >
            <Plus size={14} aria-hidden />
            {CONNECT.pairButton}
          </button>
        </div>

        {devices.length === 0 ? (
          <p className="rounded-xl border border-border bg-bg-muted/40 px-4 py-4 text-xs text-fg-muted">
            {CONNECT.nonePaired}
          </p>
        ) : (
          <div className="space-y-2.5">
            {devices.map((dev) => {
              const askingRemove = confirmRemoveId === dev.id;
              return (
                <div
                  key={dev.id}
                  data-paired-device={dev.id}
                  className="space-y-2.5 rounded-xl border border-border p-3.5"
                >
                  {/* Row 1: Name + connection state */}
                  <div className="flex flex-col gap-0.5 sm:flex-row sm:items-center sm:justify-between">
                    <div className="flex min-w-0 items-center gap-2">
                      <Monitor size={15} className="shrink-0 text-fg-muted" aria-hidden />
                      <span className="truncate text-sm font-medium">{dev.name}</span>
                    </div>
                    <span
                      className={`text-xs ${
                        dev.link.state === "connected" ? "text-success" : "text-fg-muted"
                      }`}
                    >
                      {connectionLine(dev)}
                    </span>
                  </div>

                  {/* Row 2: Two direction switches (stacked at narrow width) */}
                  <div className="flex flex-col gap-2 pt-0.5 sm:flex-row sm:flex-wrap sm:gap-5">
                    <label className="flex cursor-pointer items-center gap-2 text-xs">
                      <input
                        type="checkbox"
                        checked={dev.canUseMine}
                        onChange={(e) => void updateDevice(dev.id, { canUseMine: e.target.checked })}
                        className="size-3.5 shrink-0 rounded accent-accent"
                      />
                      <span>{CONNECT.canUseMine}</span>
                    </label>
                    <label className="flex cursor-pointer items-center gap-2 text-xs">
                      <input
                        type="checkbox"
                        checked={dev.iUseTheirs}
                        onChange={(e) => void updateDevice(dev.id, { iUseTheirs: e.target.checked })}
                        className="size-3.5 shrink-0 rounded accent-accent"
                      />
                      <span>{CONNECT.iUseTheirs}</span>
                    </label>
                  </div>

                  {/* Row 3: Remove on its own line (with inline confirmation naming the computer) */}
                  <div className="pt-0.5">
                    {askingRemove ? (
                      <div className="space-y-2 rounded-lg border border-danger/30 bg-danger/5 p-2.5 text-xs">
                        <p className="leading-relaxed text-fg">{CONNECT.removeConfirm(dev.name)}</p>
                        <div className="flex flex-wrap gap-2">
                          <button
                            type="button"
                            onClick={() => void confirmRemove(dev.id)}
                            className="rounded-md bg-danger px-2.5 py-1 text-xs font-medium text-danger-fg hover:bg-danger-hover"
                          >
                            {CONNECT.removeConfirmButton}
                          </button>
                          <button
                            type="button"
                            onClick={() => setConfirmRemoveId(null)}
                            className={SECONDARY_BUTTON}
                          >
                            {CONNECT.cancel}
                          </button>
                        </div>
                      </div>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmRemoveId(dev.id)}
                        className="inline-flex items-center gap-1 rounded-md border border-border px-2.5 py-1 text-xs text-fg-muted hover:bg-bg-muted hover:text-danger"
                      >
                        <Trash2 size={12} aria-hidden />
                        {CONNECT.remove}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <PairDialog />
    </div>
  );
}
