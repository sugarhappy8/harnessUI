import { useEffect, useRef, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AlertTriangle, ArrowLeftRight, Check, Copy, Globe, Monitor, Plus, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import type {
  ConnectBlockedReason,
  ConnectRelayDto,
  ConnectRelayRegion,
  DeviceDto,
  ErrorInfo,
} from "../../lib/types";
import { formatBytes } from "../../lib/format";
import { CONNECT, isAppleComputer } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useConnect } from "../../store/connect";
import { ErrorBanner } from "../ErrorBanner";
import { CheckboxField } from "../ui/CheckboxField";
import { RadioField } from "../ui/RadioField";
import { SelectField } from "../ui/SelectField";
import { SwitchField } from "../ui/SwitchField";
import { PairDialog } from "../connect/PairDialog";
import { SplitAllocationBar, previewEvenSplit, splitPeerReadiness } from "../connect/SplitLoadControl";
import {
  RELAY_URL_MAX,
  currentRelayUrl,
  formatShortDeviceId,
  relayArgsFromUrl,
  relayUrlsMatch,
  validateOwnRelayUrl,
} from "../connect/relayHelpers";
import { Changing } from "../light/Changing";
import { IconTile } from "../light/IconTile";
import { DoneMark, useJustHappened } from "../light/Marks";
import { EmptyPanel } from "../light/Scene";
import { SECONDARY_BUTTON } from "../studio/styles";
import { PageNotice, StatusPill } from "./parts";
import { SettingsCard } from "./SettingsPage";
import { DANGER_BUTTON, LINE_BUTTON, MAIN_BUTTON } from "./styles";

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
  const clearRpcCache = useConnect((s) => s.clearRpcCache);
  const openPairDialog = useConnect((s) => s.openPairDialog);

  const [nameDraft, setNameDraft] = useState<string | null>(null);
  const [nameError, setNameError] = useState<string | null>(null);
  const [confirmRemoveId, setConfirmRemoveId] = useState<string | null>(null);
  const [showSystemNotice, setShowSystemNotice] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [checkingNetwork, setCheckingNetwork] = useState(false);
  const [cacheClearing, setCacheClearing] = useState(false);
  const [cacheCleared, setCacheCleared] = useState(false);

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
  const relaySyncKey = `${relayKindFromStatus}:${relayRegionFromStatus ?? ""}:${relayUrlFromStatus ?? ""}`;
  // Empty at first: the status is usually known before this page opens, and is copied then too.
  const [prevRelaySyncKey, setPrevRelaySyncKey] = useState("");
  if (relaySyncKey !== prevRelaySyncKey) {
    setPrevRelaySyncKey(relaySyncKey);
    if (relayKindFromStatus === "n0") {
      setAnywhereOpen(true);
      setRelayChoiceKind("n0");
      setN0RegionDraft(relayRegionFromStatus ?? "");
    } else if (relayKindFromStatus === "own") {
      setAnywhereOpen(true);
      setRelayChoiceKind("own");
      setOwnUrlDraft(relayUrlFromStatus ?? "");
    }
  }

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

  async function updateDevice(
    id: string,
    patch: {
      canUseMine?: boolean;
      iUseTheirs?: boolean;
      lendMemory?: boolean;
      borrowMemory?: boolean;
    },
  ) {
    setError(null);
    try {
      await setDeviceAllowed({ id, ...patch });
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function checkNetworkAgain() {
    setError(null);
    setCheckingNetwork(true);
    try {
      await refresh();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setCheckingNetwork(false);
    }
  }

  async function handleClearRpcCache() {
    setError(null);
    setCacheCleared(false);
    setCacheClearing(true);
    try {
      await clearRpcCache();
      setCacheCleared(true);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setCacheClearing(false);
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
  const readyNow = useJustHappened(status?.state === "ready");
  const statusPill =
    status?.state === "blocked"
      ? { label: CONNECT.stateNeedsNetworkFix, tone: "warning" as const }
      : status?.state === "ready"
        ? { label: CONNECT.stateReady, tone: "success" as const }
        : {
            label: status?.sharing ? CONNECT.stateNotRunning : CONNECT.stateOff,
            tone: "plain" as const,
          };

  return (
    <div className="space-y-5" data-settings-my-computers>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

      {/* 1. This computer — hero status card */}
      <SettingsCard
        title={CONNECT.thisComputer}
        action={
          <StatusPill tone={statusPill.tone} mark={{ "data-connect-status-pill": status?.state ?? "off" }}>
            <Changing value={statusPill.label} />
          </StatusPill>
        }
      >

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
              className="w-full min-w-0 flex-1 niche rounded-lg px-3 py-1.5 text-sm"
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
          <SwitchField
            label={<span className="font-medium">{CONNECT.sharingSwitch}</span>}
            description={CONNECT.sharingHelp}
            checked={status?.sharing ?? false}
            disabled={busy}
            onChange={(checked) => void toggleSharing(checked)}
          />

          {/* One-time OS firewall / Local Network notice before first switch-on */}
          {showSystemNotice && (
            <PageNotice
              icon={ShieldCheck}
              role="region"
              label={isMac ? CONNECT.noticeMacTitle : CONNECT.noticeWinTitle}
              title={isMac ? CONNECT.noticeMacTitle : CONNECT.noticeWinTitle}
              actions={
                <>
                  <button type="button" onClick={() => void toggleSharing(true)} className={MAIN_BUTTON}>
                    {CONNECT.noticeContinue}
                  </button>
                  <button type="button" onClick={() => setShowSystemNotice(false)} className={SECONDARY_BUTTON}>
                    {CONNECT.cancel}
                  </button>
                </>
              }
            >
              <p>{isMac ? CONNECT.noticeMacBody : CONNECT.noticeWinBody}</p>
            </PageNotice>
          )}

          {/* Live state line when sharing is on or blocked */}
          {status && (status.sharing || status.state === "blocked") && (
            <div className="space-y-1.5 text-xs" data-connect-state={status.state}>
              {status.state === "ready" && (
                <p className="flex items-center gap-1.5 font-medium text-success">
                  <DoneMark size={14} draw={readyNow} />
                  {CONNECT.stateReady}
                </p>
              )}
              {status.state === "blocked" && (
                <PageNotice
                  icon={AlertTriangle}
                  tone="warning"
                  title={CONNECT.stateBlocked}
                  actions={
                    <>
                    {status.blockedReason === "localNetwork" && (
                      <button
                        type="button"
                        onClick={() => void openUrl(MACOS_LOCAL_NETWORK_URL).catch(() => undefined)}
                        className={SECONDARY_BUTTON}
                      >
                        {CONNECT.openSystemSettings}
                      </button>
                    )}
                    {(status.blockedReason === "publicProfile" || status.blockedReason === "firewall") && (
                      <button
                        type="button"
                        disabled={checkingNetwork}
                        onClick={() => void checkNetworkAgain()}
                        className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
                      >
                        <RefreshCw
                          size={12}
                          className={checkingNetwork ? "animate-spin" : undefined}
                          aria-hidden
                        />
                        {checkingNetwork ? CONNECT.blockedChecking : CONNECT.blockedCheckAgain}
                      </button>
                    )}
                    </>
                  }
                >
                      <p>{blockedWords(status.blockedReason)}</p>
                      {status.blockedReason === "publicProfile" && (
                        <>
                          <ol className="list-decimal space-y-1 pl-4 leading-relaxed text-fg">
                            {CONNECT.blockedPublicSteps.map((step) => (
                              <li key={step}>{step}</li>
                            ))}
                          </ol>
                          <p className="text-fg-muted">{CONNECT.blockedRelayHint}</p>
                        </>
                      )}
                </PageNotice>
              )}
            </div>
          )}
        </div>
      </SettingsCard>

      {/* 2. Paired computers — elevated right under status so linking & splitting are effortless */}
      <SettingsCard
        title={CONNECT.pairedComputers}
        description={CONNECT.splitPickerAutoNote}
        action={
          <button type="button" onClick={openPairDialog} className={devices.length === 0 ? `${MAIN_BUTTON} inline-flex items-center gap-1.5` : LINE_BUTTON}>
            <Plus size={14} aria-hidden className={devices.length === 0 ? "" : "text-accent"} />
            {CONNECT.pairButton}
          </button>
        }
      >
        {devices.length === 0 ? (
          <EmptyPanel scene="computers" row title={CONNECT.pairGuideTitle} className="py-2">
            <ol className="list-decimal space-y-1 pl-4">
              <li>{CONNECT.pairGuideStep1}</li>
              <li>{CONNECT.pairGuideStep2}</li>
            </ol>
            <p className="pt-1.5 text-xs">{CONNECT.nonePaired}</p>
          </EmptyPanel>
        ) : (
          <div className="space-y-3">
            {devices.map((dev) => {
              const askingRemove = confirmRemoveId === dev.id;
              const offersDifferentRelay =
                Boolean(dev.relay) && !relayUrlsMatch(dev.relay, activeRelayUrl);
              const readiness = splitPeerReadiness(dev);
              return (
                <div
                  key={dev.id}
                  data-paired-device={dev.id}
                  className="slab enter space-y-3 rounded-xl p-3.5"
                >
                  {/* Row 1: Name + connection state */}
                  <div className="flex flex-col gap-0.5 sm:flex-row sm:items-center sm:justify-between">
                    <div className="flex min-w-0 items-center gap-2.5">
                      <IconTile icon={Monitor} size="sm" tone={dev.link.state === "connected" ? "success" : "plain"} />
                      <span className="truncate text-sm font-medium">{dev.name}</span>
                    </div>
                    <div className="flex flex-wrap items-center gap-2 text-xs">
                      {dev.link.state === "connected" && dev.link.freeMemoryBytes ? (
                        <span className="tint rounded-full px-2 py-0.5 text-fg-muted tabular-nums">
                          {formatBytes(dev.link.freeMemoryBytes)} free
                        </span>
                      ) : null}
                      <span
                        className={
                          dev.link.state === "connected" ? "font-medium text-success" : "text-fg-muted"
                        }
                      >
                        {connectionLine(dev)}
                      </span>
                    </div>
                  </div>

                  {/* Capability box A: Remote models */}
                  <div className="groove space-y-2 pt-3">
                    <p className="text-xs font-medium text-fg-muted">{CONNECT.remoteModelsGroup}</p>
                    <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:gap-5">
                      <CheckboxField
                        label={CONNECT.canUseMine}
                        checked={dev.canUseMine}
                        onChange={(checked) => void updateDevice(dev.id, { canUseMine: checked })}
                      />
                      <CheckboxField
                        label={CONNECT.iUseTheirs}
                        checked={dev.iUseTheirs}
                        onChange={(checked) => void updateDevice(dev.id, { iUseTheirs: checked })}
                      />
                    </div>
                  </div>

                  {/* Capability box B: Split big models across both computers (CN4) */}
                  <div className="groove space-y-2 pt-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="flex items-center gap-1.5 text-xs font-medium text-fg">
                        <ArrowLeftRight size={13} className="shrink-0 text-accent" aria-hidden />
                        {CONNECT.splitGroupTitle}
                      </span>
                      <span
                        className={`text-xs ${
                          readiness.tone === "ok"
                            ? "font-medium text-success"
                            : readiness.tone === "warn"
                              ? "text-warning"
                              : "text-fg-muted"
                        }`}
                      >
                        {readiness.text}
                      </span>
                    </div>
                    <div className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:gap-5">
                      <CheckboxField
                        label={CONNECT.lendMemory(dev.name)}
                        checked={Boolean(dev.lendMemory)}
                        disabled={!dev.canUseMine}
                        onChange={(checked) => void updateDevice(dev.id, { lendMemory: checked })}
                      />
                      <CheckboxField
                        label={CONNECT.borrowMemory(dev.name)}
                        checked={Boolean(dev.borrowMemory)}
                        onChange={(checked) => void updateDevice(dev.id, { borrowMemory: checked })}
                      />
                    </div>
                    {Boolean(dev.borrowMemory) &&
                      (() => {
                        const est = previewEvenSplit(
                          status?.localFreeMemoryBytes,
                          dev.link.freeMemoryBytes,
                        );
                        return est.known ? (
                          <SplitAllocationBar
                            peerName={dev.name}
                            localPercent={est.localPercent}
                            remotePercent={est.remotePercent}
                            localFreeBytes={status?.localFreeMemoryBytes}
                            remoteFreeBytes={dev.link.freeMemoryBytes}
                            estimated
                          />
                        ) : null;
                      })()}
                    <p className="text-xs text-fg-muted">{CONNECT.memoryHelp}</p>
                  </div>

                  {/* Different relay offer (never adopted silently — CN2.1, CN2.3) */}
                  {offersDifferentRelay && dev.relay && (
                    <div
                      data-same-relay-offer={dev.id}
                      className="niche flex flex-wrap items-center justify-between gap-2 rounded-lg px-3 py-2 text-xs"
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
                      <PageNotice
                        icon={Trash2}
                        tone="danger"
                        actions={
                          <>
                            <button type="button" onClick={() => void confirmRemove(dev.id)} className={DANGER_BUTTON}>
                              {CONNECT.removeConfirmButton}
                            </button>
                            <button type="button" onClick={() => setConfirmRemoveId(null)} className={SECONDARY_BUTTON}>
                              {CONNECT.cancel}
                            </button>
                          </>
                        }
                      >
                        <p className="text-fg">{CONNECT.removeConfirm(dev.name)}</p>
                      </PageNotice>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmRemoveId(dev.id)}
                        className={`${LINE_BUTTON} text-fg-muted hover:text-danger`}
                      >
                        <Trash2 size={12} aria-hidden />
                        {CONNECT.remove}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
            <div className="flex flex-wrap items-center gap-2 pt-1">
              <button
                type="button"
                disabled={cacheClearing}
                onClick={() => void handleClearRpcCache()}
                className={SECONDARY_BUTTON}
              >
                {CONNECT.clearSharedCache}
              </button>
              {cacheCleared && (
                <span role="status" className="text-xs text-fg-muted">
                  {CONNECT.clearedSharedCache}
                </span>
              )}
            </div>
          </div>
        )}
      </SettingsCard>

      {/* 3. Away from home (Relay) */}
      <section aria-label={CONNECT.relaySwitch} className="groove space-y-3 pt-5" data-connect-relay-section>
        <SwitchField
          label={
            <span className="flex items-center gap-1.5 font-medium">
              <Globe size={14} className="shrink-0 text-fg-muted" aria-hidden />
              {CONNECT.relaySwitch}
            </span>
          }
          description={CONNECT.relaySwitchHelp}
          checked={anywhereChecked}
          disabled={relayBusy}
          onChange={(checked) => void toggleAnywhere(checked)}
        />

        {/* One-time relay privacy notice (remembered as connectRelayNoticeSeen) */}
        {showRelayNotice && (
          <PageNotice
            icon={Globe}
            role="region"
            label={CONNECT.relayNoticeTitle}
            mark={{ "data-connect-relay-notice": "" }}
            title={CONNECT.relayNoticeTitle}
            actions={
              <>
                <button type="button" onClick={() => void continueAfterRelayNotice()} className={MAIN_BUTTON}>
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
              </>
            }
          >
            <p>{CONNECT.relayNoticeBody}</p>
          </PageNotice>
        )}

        {anywhereChecked && !showRelayNotice && (
          <div className="enter-fade space-y-3 text-xs">
            <RadioField
              label={CONNECT.relaySwitch}
              hideLabel
              value={relayChoiceKind}
              options={[
                { value: "n0", label: CONNECT.relayKindN0, description: CONNECT.n0Who },
                { value: "own", label: CONNECT.relayKindOwn },
              ]}
              onChange={(v) => {
                setRelayChoiceKind(v);
                setRelayFieldError(null);
              }}
            />

            {relayChoiceKind === "n0" ? (
              <SelectField
                id="connect-relay-region"
                label={CONNECT.relayRegionLabel}
                value={n0RegionDraft || null}
                placeholder={CONNECT.relayRegionPlaceholder}
                options={N0_REGIONS.map((r) => ({ value: r.value, label: r.label }))}
                onChange={(v) => {
                  setN0RegionDraft(v);
                  setRelayFieldError(null);
                }}
              />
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
                  className="w-full niche rounded-lg px-3 py-1.5 font-mono text-xs"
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
                className="btn-primary inline-flex items-center justify-center rounded-lg px-3 py-1.5 text-xs font-medium"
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
            <div className="flex flex-wrap items-start gap-2">
              <code className="hidden min-w-0 flex-1 niche rounded-lg px-2.5 py-1.5 font-mono text-xs leading-relaxed break-all sm:block">
                {status.thisId}
              </code>
              <code
                data-connect-this-id-short
                className="min-w-0 flex-1 niche rounded-lg px-2.5 py-1.5 font-mono text-xs leading-relaxed sm:hidden"
              >
                {formatShortDeviceId(status.thisId)}
              </code>
              <button
                type="button"
                onClick={() => void copyThisId()}
                className={`${SECONDARY_BUTTON} inline-flex items-center gap-1.5`}
              >
                {idCopied ? <Check size={12} aria-hidden /> : <Copy size={12} aria-hidden />}
                {idCopied ? CONNECT.copied : CONNECT.copy}
              </button>
            </div>
          </div>
        )}
      </section>

      {/* 4. Host options */}
      <SettingsCard title="Host options">
        <SwitchField
          label={CONNECT.allowRemoteLoad}
          description={CONNECT.allowRemoteLoadHelp}
          checked={status?.allowRemoteLoad ?? false}
          onChange={(checked) => void updateOptions({ allowRemoteLoad: checked })}
        />

        <SelectField
          id="connect-auto-stop"
          label={CONNECT.autoStopLabel}
          value={String(status?.autoStopMinutes ?? 1440)}
          options={[
            { value: "60", label: CONNECT.autoStopHour },
            { value: "1440", label: CONNECT.autoStopDay },
            { value: "0", label: CONNECT.autoStopNever },
          ]}
          onChange={(v) => void updateOptions({ autoStopMinutes: Number(v) })}
        />

        <SwitchField
          label={CONNECT.keepAwake}
          description={CONNECT.keepAwakeHelp}
          checked={status?.keepAwake ?? false}
          onChange={(checked) => void updateOptions({ keepAwake: checked })}
        />
      </SettingsCard>

      <PairDialog />
    </div>
  );
}
