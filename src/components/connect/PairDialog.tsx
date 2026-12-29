import { useCallback, useEffect, useRef, useState } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { Dialog } from "radix-ui";
import { Camera, Check, ClipboardPaste, Copy, Hash, Monitor, QrCode, RefreshCw, X } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type {
  ConnectPairReason,
  NearbyPairComputerDto,
  PairResultDto,
  PairWindowDto,
} from "../../lib/types";
import { CONNECT } from "../../lib/words";
import { useConnect } from "../../store/connect";
import { QrPicture } from "./QrPicture";
import { ScanCamera } from "./ScanCamera";
import { formatShortDeviceId, relayArgsFromUrl } from "./relayHelpers";
import { FOCUS_RING } from "../ui/styles";

type Mode = "choose" | "show" | "join";
type JoinTab = "scan" | "type" | "paste";

const QR_TEXT_MAX = 311;

/** Refusals after which the backend has closed the window whose code is on screen. A `wrong` or
 *  `used` try leaves it open. */
const WINDOW_ENDED: readonly ConnectPairReason[] = [
  "expired",
  "declined",
  "tooManyTries",
  "keychain",
  "tooManyComputers",
];

/** These also reach the host when a computer drops off before it proved it knows the code, which
 *  leaves the window open: they end it only once this computer was asked to accept the pairing. */
const WINDOW_ENDED_ONCE_ASKED: readonly ConnectPairReason[] = ["timedOut", "unreachable"];

/** The host's own words where the usual ones would blame the other computer. */
function hostRefusalWords(
  reason: ConnectPairReason,
  name: string | null | undefined,
  hostAsked: boolean,
): string {
  if (reason === "declined") return CONNECT.hostDeclined;
  if (reason === "timedOut" && hostAsked) return CONNECT.hostTimedOut;
  return pairRefusalWords(reason, name);
}

export function pairRefusalWords(
  reason: ConnectPairReason | null | undefined,
  name?: string | null,
  fromPaste = false,
): string {
  switch (reason) {
    case "expired":
      return CONNECT.refusalExpired;
    case "wrong":
      return fromPaste ? CONNECT.pasteNotOurs : CONNECT.refusalWrong;
    case "used":
      return CONNECT.refusalUsed;
    case "declined":
      return CONNECT.refusalDeclined;
    case "timedOut":
      return CONNECT.refusalTimedOut;
    case "tooManyTries":
      return CONNECT.refusalTooManyTries;
    case "tooManyCodes":
      return CONNECT.refusalTooManyCodes;
    case "notGenuine":
      return CONNECT.refusalNotGenuine(name || "the other computer");
    case "unreachable":
      return CONNECT.refusalUnreachable;
    case "newerCode":
      return CONNECT.newerCode;
    case "tooManyComputers":
      return CONNECT.tooManyComputers;
    case "keychain":
      return CONNECT.pairKeychain;
    case "relay_needed":
      return CONNECT.relayNeededPrompt;
    default:
      return CONNECT.refusalUnreachable;
  }
}

function formatCountdown(secsLeft: number): string {
  const s = Math.max(0, secsLeft);
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, "0")}`;
}

/**
 * Guided pairing dialog opened from Settings → My computers (CN1.11a, CN2.11).
 * Responsive at 720×480: scrollable body keeping QR >= 280 px and buttons in footer.
 */
export function PairDialog() {
  const open = useConnect((s) => s.pairDialogOpen);
  const status = useConnect((s) => s.status);
  const setRelay = useConnect((s) => s.setRelay);
  const closeDialog = useConnect((s) => s.closePairDialog);
  const pushResult = useConnect((s) => s.pairResult);
  const clearPairResult = useConnect((s) => s.clearPairResult);
  const hostAsking = useConnect((s) => s.pairRequest !== null);

  const [mode, setMode] = useState<Mode>("choose");
  const [joinTab, setJoinTab] = useState<JoinTab>("scan");
  const [windowData, setWindowData] = useState<PairWindowDto | null>(null);
  const [windowError, setWindowError] = useState<string | null>(null);
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));
  const [codeCopied, setCodeCopied] = useState(false);
  const [idCopied, setIdCopied] = useState(false);

  // Type-the-numbers & Paste-the-code state
  const [nearby, setNearby] = useState<NearbyPairComputerDto[]>([]);
  const [loadingNearby, setLoadingNearby] = useState(false);
  const [selectedId, setSelectedId] = useState<string>("");
  const [codeInput, setCodeInput] = useState("");
  const [pasteInput, setPasteInput] = useState("");
  const [pasteError, setPasteError] = useState<string | null>(null);
  const [lastQrText, setLastQrText] = useState<string | null>(null);
  const [pairing, setPairing] = useState(false);
  const [localResult, setLocalResult] = useState<PairResultDto | null>(null);
  /** A code was read: the camera stays off until the user asks for it, or it would read the same
   *  code again at once and wipe the answer. */
  const [scanPaused, setScanPaused] = useState(false);
  /** The code on screen got as far as the question whether to pair. */
  const [hostAsked, setHostAsked] = useState(false);
  if (hostAsking && !hostAsked) setHostAsked(true);

  /** The pairing window and the pairing attempt this dialog waits for; null after it closed. */
  const showing = useRef<symbol | null>(null);
  const joining = useRef<symbol | null>(null);

  const copyCodeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const copyIdTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const activeResult = localResult ?? pushResult;
  const hostRefusal = activeResult && !activeResult.ok ? (activeResult.reason ?? null) : null;
  const windowEnded =
    hostRefusal !== null &&
    (WINDOW_ENDED.includes(hostRefusal) ||
      // Told outright that the question still waits, it was yet another computer that dropped off.
      (hostAsked && activeResult?.requestEnded !== false && WINDOW_ENDED_ONCE_ASKED.includes(hostRefusal)));
  const expired = windowData !== null && nowSec >= windowData.expiresAt;
  const showOwnRelayReminder = status?.relay?.kind === "own" && Boolean(status?.thisId);

  useEffect(() => {
    return () => {
      if (copyCodeTimer.current) clearTimeout(copyCodeTimer.current);
      if (copyIdTimer.current) clearTimeout(copyIdTimer.current);
    };
  }, []);

  // Countdown tick while showing a pairing code.
  useEffect(() => {
    if (!open || mode !== "show" || !windowData) return;
    const id = setInterval(() => setNowSec(Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(id);
  }, [open, mode, windowData]);

  const handleClose = useCallback(() => {
    // Also before the code arrived, and while the other computer decides about this one.
    if (mode === "show" || pairing) {
      void ipc.connectPairCancel().catch(() => undefined);
    }
    showing.current = null;
    joining.current = null;
    setMode("choose");
    setJoinTab("scan");
    setScanPaused(false);
    setHostAsked(false);
    setWindowData(null);
    setWindowError(null);
    setCodeCopied(false);
    setIdCopied(false);
    setNearby([]);
    setSelectedId("");
    setCodeInput("");
    setPasteInput("");
    setPasteError(null);
    setLastQrText(null);
    setPairing(false);
    setLocalResult(null);
    clearPairResult();
    closeDialog();
  }, [mode, pairing, clearPairResult, closeDialog]);

  const openShowWindow = useCallback(async () => {
    const mine = Symbol();
    showing.current = mine;
    setWindowData(null);
    setHostAsked(false);
    setWindowError(null);
    setLocalResult(null);
    setCodeCopied(false);
    clearPairResult();
    setMode("show");
    try {
      const dto = await ipc.connectPairOpen();
      if (showing.current !== mine) {
        // Closed meanwhile: nothing shows this code. (A newer window has already replaced it.)
        // Only the code: the dialog may be open again and joining another computer.
        if (showing.current === null) void ipc.connectPairCancel(true).catch(() => undefined);
        return;
      }
      setNowSec(Math.floor(Date.now() / 1000));
      setWindowData(dto);
    } catch (err) {
      if (showing.current !== mine) return;
      const code = (err as { code?: string })?.code as ConnectPairReason | undefined;
      setWindowError(pairRefusalWords(code ?? "tooManyCodes"));
    }
  }, [clearPairResult]);

  const refreshNearby = useCallback(async () => {
    setLoadingNearby(true);
    try {
      const raw = await ipc.connectPairListNearby();
      const list = Array.isArray(raw) ? raw : [];
      setNearby(list);
      setSelectedId((prev) => (prev && list.some((c) => c.id === prev) ? prev : (list[0]?.id ?? "")));
    } catch {
      setNearby([]);
    } finally {
      setLoadingNearby(false);
    }
  }, []);

  const enterJoin = useCallback(() => {
    setLocalResult(null);
    setPasteInput("");
    setPasteError(null);
    setLastQrText(null);
    clearPairResult();
    setMode("join");
    setJoinTab("scan");
    setScanPaused(false);
  }, [clearPairResult]);

  const switchJoinTab = useCallback(
    (tab: JoinTab) => {
      setJoinTab(tab);
      setScanPaused(false);
      setLocalResult(null);
      clearPairResult();
      setPasteInput("");
      setPasteError(null);
      setLastQrText(null);
      if (tab === "type") {
        void refreshNearby();
      }
    },
    [refreshNearby, clearPairResult],
  );

  const handleCopyWindowText = useCallback(async () => {
    if (!windowData?.text) return;
    try {
      await writeText(windowData.text);
      setCodeCopied(true);
      if (copyCodeTimer.current) clearTimeout(copyCodeTimer.current);
      copyCodeTimer.current = setTimeout(() => setCodeCopied(false), 2000);
    } catch {
      // Clipboard write unavailable in headless tests
    }
  }, [windowData]);

  const handleCopyThisId = useCallback(async () => {
    const id = status?.thisId;
    if (!id) return;
    try {
      await writeText(id);
      setIdCopied(true);
      if (copyIdTimer.current) clearTimeout(copyIdTimer.current);
      copyIdTimer.current = setTimeout(() => setIdCopied(false), 2000);
    } catch {
      // Clipboard write unavailable
    }
  }, [status?.thisId]);

  /** Runs one pairing attempt from a clean slate; its answer counts only while the dialog that
   *  started it is still open. */
  const runPairing = useCallback(
    async (attempt: () => Promise<PairResultDto>) => {
      const mine = Symbol();
      joining.current = mine;
      setPairing(true);
      setLocalResult(null);
      clearPairResult();
      let res: PairResultDto;
      try {
        res = await attempt();
      } catch {
        res = { ok: false, reason: "unreachable" };
      }
      if (joining.current !== mine) return;
      setLocalResult(res);
      setPairing(false);
    },
    [clearPairResult],
  );

  const handleQrDecoded = useCallback(
    async (text: string) => {
      const trimmed = text.trim();
      setLastQrText(trimmed);
      setPasteError(null);
      await runPairing(() => ipc.connectPairWithQr(trimmed));
    },
    [runPairing],
  );

  const handleSubmitPaste = useCallback(async () => {
    const trimmed = pasteInput.trim();
    if (!trimmed) return;
    if (!/^HUI\d+-/i.test(trimmed) || trimmed.length > QR_TEXT_MAX) {
      setPasteError(CONNECT.pasteNotOurs);
      return;
    }
    setPasteError(null);
    await handleQrDecoded(trimmed);
  }, [pasteInput, handleQrDecoded]);

  const handleAcceptCodeRelay = useCallback(async () => {
    const codeRelay = activeResult?.relay;
    const text = lastQrText;
    if (!codeRelay || !text) return;
    const args = relayArgsFromUrl(codeRelay);
    if (!args) return;
    await runPairing(async () => {
      await setRelay(args);
      // Closed while the relay was set: the pairing must not start any more (nobody reads this).
      if (joining.current === null) return { ok: false };
      return ipc.connectPairWithQr(text);
    });
  }, [activeResult?.relay, lastQrText, setRelay, runPairing]);

  const handleSubmitCode = useCallback(async () => {
    const digits = codeInput.replace(/[^0-9]/g, "");
    if (!selectedId || digits.length !== 6) return;
    await runPairing(() => ipc.connectPairWithCode(selectedId, codeInput));
  }, [selectedId, codeInput, runPairing]);

  const digitCount = codeInput.replace(/[^0-9]/g, "").length;
  const selectedName = nearby.find((c) => c.id === selectedId)?.name ?? "the other computer";

  const ownRelayReminderBlock = showOwnRelayReminder && status?.thisId ? (
    <div
      data-own-relay-reminder
      className="space-y-1.5 rounded-lg border border-border bg-bg-muted/40 p-3 text-xs"
    >
      <p className="leading-relaxed text-fg-muted">{CONNECT.ownRelayReminder}</p>
      <div className="flex flex-wrap items-center gap-2">
        <code className="hidden min-w-0 flex-1 rounded border border-border bg-bg px-2 py-1 font-mono text-xs break-all sm:block">
          {status.thisId}
        </code>
        <code className="min-w-0 flex-1 rounded border border-border bg-bg px-2 py-1 font-mono text-xs sm:hidden">
          {formatShortDeviceId(status.thisId)}
        </code>
        <button
          type="button"
          onClick={() => void handleCopyThisId()}
          className="inline-flex items-center gap-1 rounded-md border border-border px-2.5 py-1 text-xs hover:bg-bg-muted"
        >
          {idCopied ? <Check size={12} aria-hidden /> : <Copy size={12} aria-hidden />}
          {idCopied ? CONNECT.copied : CONNECT.copy}
        </button>
      </div>
    </div>
  ) : null;

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (!next) handleClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0 z-50" />
        <Dialog.Content
          data-connect-pair-dialog
          className="fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100vh-1.5rem)] w-[38rem] max-w-[94vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface shadow-pop"
        >
          <div className="flex shrink-0 items-center justify-between border-b border-border px-5 py-3">
            <Dialog.Title className="text-base font-semibold">{CONNECT.pairTitle}</Dialog.Title>
            <Dialog.Close
              aria-label={CONNECT.cancel}
              className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg"
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">{CONNECT.sameNetworkNote}</Dialog.Description>

          <div className="min-h-0 flex-1 overflow-y-auto p-5">
            {mode === "choose" && (
              <div className="space-y-4">
                {ownRelayReminderBlock}
                <div className="grid gap-3 sm:grid-cols-2">
                  <button
                    type="button"
                    onClick={() => void openShowWindow()}
                    className={`flex flex-col items-start gap-2.5 rounded-xl border border-border bg-bg-muted/35 p-4 text-left transition-colors hover:border-accent/40 hover:bg-bg-muted ${FOCUS_RING}`}
                  >
                    <span className="grid size-9 place-items-center rounded-lg bg-accent/10 text-accent">
                      <QrCode size={18} aria-hidden />
                    </span>
                    <span className="text-sm font-medium">{CONNECT.chooseShow}</span>
                    <span className="text-xs leading-relaxed text-fg-muted">{CONNECT.chooseShowHelp}</span>
                  </button>
                  <button
                    type="button"
                    onClick={enterJoin}
                    className={`flex flex-col items-start gap-2.5 rounded-xl border border-border bg-bg-muted/35 p-4 text-left transition-colors hover:border-accent/40 hover:bg-bg-muted ${FOCUS_RING}`}
                  >
                    <span className="grid size-9 place-items-center rounded-lg bg-accent/10 text-accent">
                      <Camera size={18} aria-hidden />
                    </span>
                    <span className="text-sm font-medium">{CONNECT.chooseJoin}</span>
                    <span className="text-xs leading-relaxed text-fg-muted">{CONNECT.chooseJoinHelp}</span>
                  </button>
                </div>
              </div>
            )}

            {mode === "show" && (
              <div className="space-y-4">
                {ownRelayReminderBlock}
                {activeResult?.ok ? (
                  <div className="space-y-3 text-center">
                    <p className="text-sm font-medium text-success">
                      {CONNECT.pairedSuccess(activeResult.name ?? "your other computer")}
                    </p>
                  </div>
                ) : windowError ? (
                  <p role="alert" className="text-sm text-danger">
                    {windowError}
                  </p>
                ) : windowEnded && hostRefusal ? (
                  <div className="space-y-3" data-pair-window-ended>
                    <p role="alert" className="text-sm text-danger">
                      {hostRefusalWords(hostRefusal, activeResult?.name, hostAsked)}
                    </p>
                    <button
                      type="button"
                      onClick={() => void openShowWindow()}
                      className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
                    >
                      {CONNECT.showNewCode}
                    </button>
                  </div>
                ) : windowData ? (
                  <div
                    data-pair-show-layout
                    className="flex flex-col items-center gap-4 [@media(max-height:600px)]:flex-row [@media(max-height:600px)]:items-start"
                  >
                    <div className="flex shrink-0 flex-col items-center gap-2">
                      <QrPicture matrix={windowData.qr} />
                      <button
                        type="button"
                        onClick={() => void handleCopyWindowText()}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-border px-3 py-1.5 text-xs font-medium hover:bg-bg-muted"
                      >
                        {codeCopied ? <Check size={13} aria-hidden /> : <Copy size={13} aria-hidden />}
                        {codeCopied ? CONNECT.copied : CONNECT.copyCode}
                      </button>
                    </div>
                    <div className="flex min-w-0 flex-1 flex-col gap-3">
                      <p className="text-xs text-fg-muted">{CONNECT.showSteps}</p>
                      <div
                        data-pair-code
                        className="rounded-lg border border-border bg-bg-muted/60 px-4 py-2 text-center font-mono text-2xl font-semibold tracking-widest tabular-nums"
                      >
                        {windowData.code}
                      </div>
                      {expired ? (
                        <div className="space-y-2">
                          <p className="text-xs font-medium text-warning">{CONNECT.codeExpired}</p>
                          <button
                            type="button"
                            onClick={() => void openShowWindow()}
                            className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
                          >
                            {CONNECT.showNewCode}
                          </button>
                        </div>
                      ) : (
                        <p className="text-xs text-fg-muted tabular-nums">
                          {CONNECT.worksOnceFor(formatCountdown(windowData.expiresAt - nowSec))}
                        </p>
                      )}
                      <p className="text-xs text-fg-muted">{CONNECT.sameNetworkNote}</p>
                      {activeResult && !activeResult.ok && activeResult.reason && (
                        <p role="alert" className="text-xs text-danger">
                          {pairRefusalWords(activeResult.reason, activeResult.name)}
                        </p>
                      )}
                    </div>
                  </div>
                ) : (
                  <p className="text-sm text-fg-muted">{CONNECT.connecting}</p>
                )}
              </div>
            )}

            {mode === "join" && (
              <div className="space-y-4">
                {ownRelayReminderBlock}
                {activeResult?.ok ? (
                  <div className="space-y-3 text-center">
                    <p className="text-sm font-medium text-success">
                      {CONNECT.pairedSuccess(activeResult.name ?? selectedName)}
                    </p>
                  </div>
                ) : pairing ? (
                  <div className="space-y-3 py-4 text-center">
                    {activeResult?.check && (
                      <div className="space-y-1">
                        <p className="text-xs text-fg-muted">{CONNECT.checkCodeLabel}</p>
                        <p
                          data-pair-check-code
                          className="font-mono text-3xl font-semibold tracking-widest tabular-nums"
                        >
                          {activeResult.check}
                        </p>
                      </div>
                    )}
                    <p className="text-sm text-fg-muted">{CONNECT.waitingForHost(selectedName)}</p>
                  </div>
                ) : (
                  <>
                    <div className="flex flex-wrap gap-2" role="tablist" aria-label={CONNECT.pairTitle}>
                      <button
                        type="button"
                        role="tab"
                        aria-selected={joinTab === "scan"}
                        onClick={() => switchJoinTab("scan")}
                        className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-sm ${
                          joinTab === "scan"
                            ? "border-accent bg-accent/10 font-medium text-accent"
                            : "border-border hover:bg-bg-muted"
                        } ${FOCUS_RING}`}
                      >
                        <Camera size={14} aria-hidden />
                        {CONNECT.scanTab}
                      </button>
                      <button
                        type="button"
                        role="tab"
                        aria-selected={joinTab === "type"}
                        onClick={() => switchJoinTab("type")}
                        className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-sm ${
                          joinTab === "type"
                            ? "border-accent bg-accent/10 font-medium text-accent"
                            : "border-border hover:bg-bg-muted"
                        } ${FOCUS_RING}`}
                      >
                        <Hash size={14} aria-hidden />
                        {CONNECT.typeTab}
                      </button>
                      <button
                        type="button"
                        role="tab"
                        aria-selected={joinTab === "paste"}
                        onClick={() => switchJoinTab("paste")}
                        className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-sm ${
                          joinTab === "paste"
                            ? "border-accent bg-accent/10 font-medium text-accent"
                            : "border-border hover:bg-bg-muted"
                        } ${FOCUS_RING}`}
                      >
                        <ClipboardPaste size={14} aria-hidden />
                        {CONNECT.pasteTab}
                      </button>
                    </div>

                    {joinTab === "scan" && scanPaused ? (
                      <button
                        type="button"
                        onClick={() => {
                          setLocalResult(null);
                          clearPairResult();
                          setScanPaused(false);
                        }}
                        className={`inline-flex items-center gap-1.5 rounded-lg border border-border px-3 py-1.5 text-sm hover:bg-bg-muted ${FOCUS_RING}`}
                      >
                        <Camera size={14} aria-hidden />
                        {CONNECT.scanAgain}
                      </button>
                    ) : joinTab === "scan" ? (
                      <ScanCamera
                        onDecoded={(text) => {
                          setScanPaused(true);
                          void handleQrDecoded(text);
                        }}
                      />
                    ) : joinTab === "type" ? (
                      <div className="space-y-3">
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-xs font-medium text-fg-muted">{CONNECT.nearbyLabel}</span>
                          <button
                            type="button"
                            disabled={loadingNearby}
                            onClick={() => void refreshNearby()}
                            className="inline-flex items-center gap-1 text-xs text-fg-muted underline hover:text-fg"
                          >
                            <RefreshCw size={12} className={loadingNearby ? "animate-spin" : ""} aria-hidden />
                            {CONNECT.nearbyRefresh}
                          </button>
                        </div>
                        {nearby.length === 0 ? (
                          <div className="space-y-1.5 rounded-lg border border-border bg-bg-muted/50 px-3 py-2.5 text-xs text-fg-muted">
                            <p>{CONNECT.nearbyEmpty}</p>
                            <p>{CONNECT.typedSameNetworkLine}</p>
                          </div>
                        ) : (
                          <div className="space-y-1.5" role="radiogroup" aria-label={CONNECT.nearbyLabel}>
                            {nearby.map((c) => (
                              <button
                                key={c.id}
                                type="button"
                                role="radio"
                                aria-checked={selectedId === c.id}
                                onClick={() => setSelectedId(c.id)}
                                className={`flex w-full items-center gap-2 rounded-lg border px-3 py-2 text-left text-sm ${
                                  selectedId === c.id
                                    ? "border-accent bg-accent/10 font-medium"
                                    : "border-border hover:bg-bg-muted"
                                }`}
                              >
                                <Monitor size={14} className="shrink-0 text-fg-muted" aria-hidden />
                                <span className="truncate">{c.name}</span>
                              </button>
                            ))}
                          </div>
                        )}

                        <label className="block space-y-1">
                          <span className="text-xs font-medium text-fg-muted">{CONNECT.codeInputLabel}</span>
                          <input
                            type="text"
                            inputMode="numeric"
                            maxLength={16}
                            value={codeInput}
                            onChange={(e) => setCodeInput(e.target.value)}
                            placeholder={CONNECT.codeInputPlaceholder}
                            className="w-full rounded-lg border border-border bg-bg px-3 py-2 font-mono text-base tracking-widest"
                          />
                        </label>
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            disabled={!selectedId || digitCount !== 6}
                            onClick={() => void handleSubmitCode()}
                            className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
                          >
                            {CONNECT.pairAction}
                          </button>
                        </div>
                      </div>
                    ) : (
                      <div className="space-y-3" data-pair-paste-tab>
                        <label className="block space-y-1">
                          <span className="text-xs font-medium text-fg-muted">
                            {CONNECT.pasteInputLabel}
                          </span>
                          <textarea
                            rows={3}
                            maxLength={QR_TEXT_MAX + 32}
                            value={pasteInput}
                            onChange={(e) => {
                              setPasteInput(e.target.value);
                              if (pasteError) setPasteError(null);
                            }}
                            placeholder={CONNECT.pasteInputPlaceholder}
                            className="w-full rounded-lg border border-border bg-bg px-3 py-2 font-mono text-xs break-all"
                          />
                        </label>
                        {pasteError && (
                          <p role="alert" className="text-xs text-danger">
                            {pasteError}
                          </p>
                        )}
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            disabled={!pasteInput.trim()}
                            onClick={() => void handleSubmitPaste()}
                            className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
                          >
                            {CONNECT.pairAction}
                          </button>
                        </div>
                      </div>
                    )}

                    {/* Relay confirmation prompt when code uses a different relay (CN2.2, CN2.11) */}
                    {activeResult && !activeResult.ok && activeResult.reason === "relay_needed" && activeResult.relay ? (
                      <div
                        role="region"
                        aria-label={CONNECT.relayNeededPrompt}
                        data-pair-relay-needed
                        className="space-y-2 rounded-lg border border-accent/40 bg-accent/10 p-3 text-xs"
                      >
                        <p className="font-medium text-fg">{CONNECT.relayNeededPrompt}</p>
                        <p className="font-mono text-xs text-fg-muted break-all">
                          {activeResult.relay}
                        </p>
                        {!status?.relayNoticeSeen && (
                          <p className="leading-relaxed text-fg-muted">{CONNECT.relayNoticeBody}</p>
                        )}
                        <div className="flex flex-wrap gap-2 pt-0.5">
                          <button
                            type="button"
                            onClick={() => void handleAcceptCodeRelay()}
                            className="btn-primary inline-flex items-center justify-center rounded-lg px-3 py-1.5 text-xs font-medium"
                          >
                            {CONNECT.useSameRelay}
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              setLocalResult(null);
                              clearPairResult();
                            }}
                            className="inline-flex items-center justify-center rounded-lg border border-border px-3 py-1.5 text-xs text-fg hover:bg-bg-muted"
                          >
                            {CONNECT.cancel}
                          </button>
                        </div>
                      </div>
                    ) : activeResult && !activeResult.ok && activeResult.reason ? (
                      <p role="alert" className="text-xs text-danger">
                        {pairRefusalWords(activeResult.reason, activeResult.name, joinTab === "paste")}
                      </p>
                    ) : null}
                  </>
                )}
              </div>
            )}
          </div>

          {/* Sticky footer keeping Done / Cancel visible at 720×480 */}
          <div className="flex shrink-0 justify-end gap-2 border-t border-border px-5 py-3">
            {activeResult?.ok ? (
              <button
                type="button"
                onClick={handleClose}
                className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium"
              >
                {CONNECT.done}
              </button>
            ) : (
              <button
                type="button"
                onClick={handleClose}
                className="inline-flex items-center justify-center rounded-lg border border-border px-3.5 py-1.5 text-sm text-fg hover:bg-bg-muted"
              >
                {CONNECT.cancel}
              </button>
            )}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/**
 * App-level host confirmation modal when another computer asks to pair (CN1.11a).
 * Mounted in `App.tsx` so it appears even if Settings was closed.
 */
export function HostPairRequestDialog() {
  const req = useConnect((s) => s.pairRequest);
  const answer = useConnect((s) => s.answerPairRequest);

  return (
    <Dialog.Root
      open={req !== null}
      onOpenChange={(next) => {
        if (!next && req) void answer(false);
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0 z-50" />
        <Dialog.Content
          data-connect-host-question
          className="fixed top-1/2 left-1/2 z-50 w-[26rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 space-y-4 rounded-2xl border border-border bg-surface p-5 shadow-pop"
        >
          <Dialog.Title className="text-base font-semibold">
            {req ? CONNECT.hostQuestion(req.name) : ""}
          </Dialog.Title>
          <Dialog.Description className="text-xs text-fg-muted">
            {CONNECT.checkCodeLabel}
          </Dialog.Description>
          {req && (
            <div
              data-host-check-code
              className="rounded-lg border border-border bg-bg-muted/60 px-4 py-3 text-center font-mono text-3xl font-semibold tracking-widest tabular-nums"
            >
              {req.check}
            </div>
          )}
          <div className="flex justify-end gap-2 pt-1">
            <button
              type="button"
              onClick={() => void answer(false)}
              className="inline-flex items-center justify-center rounded-lg border border-border px-3.5 py-1.5 text-sm text-fg hover:bg-bg-muted"
            >
              {CONNECT.dontPairAction}
            </button>
            <button
              type="button"
              onClick={() => void answer(true)}
              className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
            >
              {CONNECT.pairAction}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
