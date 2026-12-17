import { useEffect, useRef, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, Check, Copy, Globe, Monitor, Plus, Trash2 } from "lucide-react";
import type {
  ConnectBlockedReason,
  ConnectRelayDto,
  ConnectRelayRegion,
  DeviceDto,
  ErrorInfo,
} from "../../lib/types";
import { CONNECT, isAppleComputer } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useConnect } from "../../store/connect";
import { ErrorBanner } from "../ErrorBanner";
import { PairDialog } from "../connect/PairDialog";
import {
  RELAY_URL_MAX,
  currentRelayUrl,
  formatShortDeviceId,
  relayArgsFromUrl,
  relayUrlsMatch,
  validateOwnRelayUrl,
} from "../connect/relayHelpers";
import { SECONDARY_BUTTON } from "../studio/styles";

const MACOS_LOCAL_NETWORK_URL =
  "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork";

const N0_REGIONS: { value: ConnectRelayRegion; label: string }[] = [
  { value: "use1", label: CONNECT.relayRegionUse1 },
  { value: "usw1", label: CONNECT.relayRegionUsw1 },
  { value: "euc1", label: CONNECT.relayRegionEuc1 },
  { value: "aps1", label: CONNECT.relayRegionAps1 },
];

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

function relayStateLine(relay: ConnectRelayDto | undefined): { text: string; tone: "ok" | "muted" | "warn" } | null {
  if (!relay || relay.kind === "off") return null;
  if (relay.state === "ready") return { text: CONNECT.relayStateReady, tone: "ok" };
  if (relay.state === "connecting") return { text: CONNECT.relayStateConnecting, tone: "muted" };
  if (relay.state === "failed") {
    switch (relay.failure) {
      case "relay_refused":
        return { text: CONNECT.relayStateRefused, tone: "warn" };
      case "relay_certificate":
        return { text: CONNECT.relayStateCertificate, tone: "warn" };
      case "relay_bad_address":
        return { text: CONNECT.relayBadAddress, tone: "warn" };
      default:
        return { text: CONNECT.relayStateUnreachable, tone: "warn" };
    }
  }
  return null;
}

/**
 * Settings → My computers (0.6.0 CN1.10, CN1.14; 0.6.5 CN2.3).
 * Responsive down to 720×480: full-width fields, wrapping help lines, middle-cut id, and stacked rows.
 */
export function MyComputers() {
  const status = useConnect((s) => s.status);
  const refresh = useConnect((s) => s.refresh);
  const setSharing = useConnect((s) => s.setSharing);
  const setName = useConnect((s) => s.setName);
  const setOptions = useConnect((s) => s.setOptions);
  const setRelay = useConnect((s) => s.setRelay);
  const removeDevice = useConnect((s) => s.removeDevice);
  const setDeviceAllowed = useConnect((s) => s.setDeviceAllowed);
  const openPairDialog = useConnect((s) => s.openPairDialog);

  const [nameDraft, setNameDraft] = useState<string | null>(null);
  const [nameError, setNameError] = useState<string | null>(null);
  const [confirmRemoveId, setConfirmRemoveId] = useState<string | null>(null);
  const [showSystemNotice, setShowSystemNotice] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [busy, setBusy] = useState(false);

  // CN2.3 Use from anywhere state
  const [anywhereOpen, setAnywhereOpen] = useState(false);
  const [showRelayNotice, setShowRelayNotice] = useState(false);
  const [relayNoticeAcked, setRelayNoticeAcked] = useState(false);
  const [pendingOfferUrl, setPendingOfferUrl] = useState<string | null>(null);
  const [relayChoiceKind, setRelayChoiceKind] = useState<"n0" | "own">("n0");
  const [n0RegionDraft, setN0RegionDraft] = useState<ConnectRelayRegion | "">("");
  const [ownUrlDraft, setOwnUrlDraft] = useState("");
  const [relayFieldError, setRelayFieldError] = useState<string | null>(null);
  const [relayBusy, setRelayBusy] = useState(false);
  const [idCopied, setIdCopied] = useState(false);
  const copyTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    void refresh();
    return () => {
      if (copyTimer.current) clearTimeout(copyTimer.current);
    };
  }, [refresh]);

  // Sync draft controls when status loads from backend.
  const relayKindFromStatus = status?.relay?.kind ?? "off";
  const relayRegionFromStatus = status?.relay?.region ?? null;
  const relayUrlFromStatus = status?.relay?.url ?? null;
  useEffect(() => {
    if (relayKindFromStatus === "n0") {
      setAnywhereOpen(true);
      setRelayChoiceKind("n0");
      setN0RegionDraft(relayRegionFromStatus ?? "");
    } else if (relayKindFromStatus === "own") {
      setAnywhereOpen(true);
      setRelayChoiceKind("own");
      setOwnUrlDraft(relayUrlFromStatus ?? "");
    }
  }, [relayKindFromStatus, relayRegionFromStatus, relayUrlFromStatus]);

  const currentName = nameDraft ?? status?.name ?? "";
  const isMac = isAppleComputer();
  const relayNoticeAlreadySeen = Boolean(status?.relayNoticeSeen) || relayNoticeAcked;
  const anywhereChecked = relayKindFromStatus !== "off" || anywhereOpen;
  const activeRelayUrl = currentRelayUrl(status?.relay);
  const relayLine = relayStateLine(status?.relay);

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

  async function toggleAnywhere(next: boolean) {
    setRelayFieldError(null);
    setPendingOfferUrl(null);
    if (next) {
      if (!relayNoticeAlreadySeen) {
        setShowRelayNotice(true);
        return;
      }
      setAnywhereOpen(true);
      return;
    }
    setShowRelayNotice(false);
    setAnywhereOpen(false);
    if (relayKindFromStatus !== "off") {
      setRelayBusy(true);
      setError(null);
      try {
        await setRelay({ kind: "off" });
      } catch (err) {
        setError(toErrorInfo(err));
      } finally {
        setRelayBusy(false);
      }
    }
  }

  async function continueAfterRelayNotice() {
    setRelayNoticeAcked(true);
    setShowRelayNotice(false);
    const offered = pendingOfferUrl;
    setPendingOfferUrl(null);
    if (offered) {
      await applyRelayFromUrl(offered);
      return;
    }
    setAnywhereOpen(true);
  }

  async function saveRelayChoice() {
    setRelayFieldError(null);
    setError(null);
    if (relayChoiceKind === "n0") {
      if (!n0RegionDraft) {
        setRelayFieldError(CONNECT.relayChooseRegionFirst);
        return;
      }
      setRelayBusy(true);
      try {
        await setRelay({ kind: "n0", region: n0RegionDraft });
      } catch (err) {
        setError(toErrorInfo(err));
      } finally {
        setRelayBusy(false);
      }
      return;
    }
    const clean = validateOwnRelayUrl(ownUrlDraft);
    if (!clean) {
      setRelayFieldError(CONNECT.relayBadAddress);
      return;
    }
    setRelayBusy(true);
    try {
      await setRelay({ kind: "own", url: clean });
      setOwnUrlDraft(clean);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setRelayBusy(false);
    }
  }

  async function applyRelayFromUrl(url: string) {
    const args = relayArgsFromUrl(url);
    if (!args) {
      setRelayFieldError(CONNECT.relayBadAddress);
      return;
    }
    setRelayBusy(true);
    setError(null);
    try {
      await setRelay(args);
      setAnywhereOpen(true);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setRelayBusy(false);
    }
  }

  async function acceptPeerRelayOffer(url: string) {
    if (!relayNoticeAlreadySeen) {
      setPendingOfferUrl(url);
      setShowRelayNotice(true);
      return;
    }
    await applyRelayFromUrl(url);
  }

  async function copyThisId() {
    const full = status?.thisId;
    if (!full) return;
    try {
      await writeText(full);
      setIdCopied(true);
      if (copyTimer.current) clearTimeout(copyTimer.current);
      copyTimer.current = setTimeout(() => setIdCopied(false), 2000);
    } catch {
      // Clipboard write unavailable in headless tests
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

        {/* Use from anywhere (CN2.3) */}
        <div className="space-y-3 border-t border-border pt-3" data-connect-relay-section>
          <label className="flex cursor-pointer items-start gap-2.5 text-sm">
            <input
              type="checkbox"
              checked={anywhereChecked}
              disabled={relayBusy}
              onChange={(e) => void toggleAnywhere(e.target.checked)}
              className="mt-0.5 size-4 shrink-0 rounded accent-accent"
            />
            <span className="min-w-0 flex-1">
              <span className="flex items-center gap-1.5 font-medium">
                <Globe size={14} className="shrink-0 text-fg-muted" aria-hidden />
                {CONNECT.relaySwitch}
              </span>
              <span className="block text-xs leading-relaxed text-fg-muted">
                {CONNECT.relaySwitchHelp}
              </span>
            </span>
          </label>

          {/* One-time relay privacy notice (remembered as connectRelayNoticeSeen) */}
          {showRelayNotice && (
            <div
              role="region"
              aria-label={CONNECT.relayNoticeTitle}
              data-connect-relay-notice
              className="space-y-2 rounded-lg border border-accent/40 bg-accent/10 p-3 text-xs"
            >
              <p className="font-medium text-fg">{CONNECT.relayNoticeTitle}</p>
              <p className="leading-relaxed text-fg-muted">{CONNECT.relayNoticeBody}</p>
              <div className="flex flex-wrap gap-2 pt-0.5">
                <button
                  type="button"
                  onClick={() => void continueAfterRelayNotice()}
                  className="btn-primary inline-flex items-center justify-center rounded-lg px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  {CONNECT.noticeContinue}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setShowRelayNotice(false);
                    setPendingOfferUrl(null);
                  }}
                  className={SECONDARY_BUTTON}
                >
                  {CONNECT.cancel}
                </button>
              </div>
            </div>
          )}

          {anywhereChecked && !showRelayNotice && (
            <div className="space-y-3 rounded-lg border border-border bg-bg-muted/30 p-3 text-xs">
              <div className="flex flex-col gap-2" role="radiogroup" aria-label={CONNECT.relaySwitch}>
                <label className="flex cursor-pointer items-start gap-2">
                  <input
                    type="radio"
                    name="connect-relay-kind"
                    value="n0"
                    checked={relayChoiceKind === "n0"}
                    onChange={() => {
                      setRelayChoiceKind("n0");
                      setRelayFieldError(null);
                    }}
                    className="mt-0.5 size-3.5 shrink-0 accent-accent"
                  />
                  <span className="min-w-0 flex-1 space-y-0.5">
                    <span className="block font-medium text-fg">{CONNECT.relayKindN0}</span>
                    <span className="block leading-relaxed text-fg-muted">{CONNECT.n0Who}</span>
                  </span>
                </label>

                <label className="flex cursor-pointer items-center gap-2">
                  <input
                    type="radio"
                    name="connect-relay-kind"
                    value="own"
                    checked={relayChoiceKind === "own"}
                    onChange={() => {
                      setRelayChoiceKind("own");
                      setRelayFieldError(null);
                    }}
                    className="size-3.5 shrink-0 accent-accent"
                  />
                  <span className="font-medium text-fg">{CONNECT.relayKindOwn}</span>
                </label>
              </div>

              {relayChoiceKind === "n0" ? (
                <div className="space-y-1.5">
                  <label htmlFor="connect-relay-region" className="block font-medium">
                    {CONNECT.relayRegionLabel}
                  </label>
                  <select
                    id="connect-relay-region"
                    value={n0RegionDraft}
                    onChange={(e) => {
                      setN0RegionDraft(e.target.value as ConnectRelayRegion | "");
                      setRelayFieldError(null);
                    }}
                    className="w-full rounded-lg border border-border bg-bg px-3 py-1.5 text-xs"
                  >
                    <option value="">{CONNECT.relayRegionPlaceholder}</option>
                    {N0_REGIONS.map((r) => (
                      <option key={r.value} value={r.value}>
                        {r.label}
                      </option>
                    ))}
                  </select>
                </div>
              ) : (
                <div className="space-y-1.5">
                  <label htmlFor="connect-relay-url" className="block font-medium">
                    {CONNECT.relayUrlLabel}
                  </label>
                  <input
                    id="connect-relay-url"
                    type="url"
                    maxLength={RELAY_URL_MAX}
                    value={ownUrlDraft}
                    placeholder={CONNECT.relayUrlPlaceholder}
                    onChange={(e) => {
                      const next = e.target.value;
                      setOwnUrlDraft(next);
                      if (!next.trim()) {
                        setRelayFieldError(null);
                      } else if (!validateOwnRelayUrl(next)) {
                        setRelayFieldError(CONNECT.relayBadAddress);
                      } else {
                        setRelayFieldError(null);
                      }
                    }}
                    className="w-full rounded-lg border border-border bg-bg px-3 py-1.5 font-mono text-xs"
                  />
                </div>
              )}

              {relayFieldError && (
                <p role="alert" className="text-xs text-danger">
                  {relayFieldError}
                </p>
              )}

              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  disabled={relayBusy}
                  onClick={() => void saveRelayChoice()}
                  className="btn-primary inline-flex items-center justify-center rounded-lg px-3 py-1.5 text-xs font-medium disabled:opacity-50"
                >
                  {CONNECT.relaySave}
                </button>
              </div>

              {relayLine && (
                <p
                  data-connect-relay-state={status?.relay.state}
                  className={
                    relayLine.tone === "ok"
                      ? "font-medium text-success"
                      : relayLine.tone === "warn"
                        ? "font-medium text-warning"
                        : "text-fg-muted"
                  }
                >
                  {relayLine.text}
                </p>
              )}
            </div>
          )}

          {/* This computer's id (with responsive middle-cut and full-64-char Copy) */}
          {status?.thisId && (
            <div className="space-y-1 pt-1 text-xs" data-connect-this-id>
              <span className="block font-medium text-fg-muted">{CONNECT.thisComputerId}</span>
              <div className="flex flex-wrap items-center gap-2">
                <code className="hidden min-w-0 flex-1 rounded-md border border-border bg-bg-muted/50 px-2.5 py-1 font-mono text-[11px] break-all sm:block">
                  {status.thisId}
                </code>
                <code
                  data-connect-this-id-short
                  className="min-w-0 flex-1 rounded-md border border-border bg-bg-muted/50 px-2.5 py-1 font-mono text-[11px] sm:hidden"
                >
                  {formatShortDeviceId(status.thisId)}
                </code>
                <button
                  type="button"
                  onClick={() => void copyThisId()}
                  className={SECONDARY_BUTTON}
                >
                  {idCopied ? <Check size={12} aria-hidden /> : <Copy size={12} aria-hidden />}
                  {idCopied ? CONNECT.copied : CONNECT.copy}
                </button>
              </div>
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
              const offersDifferentRelay =
                Boolean(dev.relay) && !relayUrlsMatch(dev.relay, activeRelayUrl);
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

                  {/* Different relay offer (never adopted silently — CN2.1, CN2.3) */}
                  {offersDifferentRelay && dev.relay && (
                    <div
                      data-same-relay-offer={dev.id}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border bg-bg-muted/40 px-3 py-2 text-xs"
                    >
                      <span className="text-fg-muted">{CONNECT.sameRelayOffer(dev.name)}</span>
                      <button
                        type="button"
                        disabled={relayBusy}
                        onClick={() => void acceptPeerRelayOffer(dev.relay!)}
                        className={SECONDARY_BUTTON}
                      >
                        {CONNECT.useSameRelay}
                      </button>
                    </div>
                  )}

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
