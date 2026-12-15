import { useCallback, useEffect, useState } from "react";
import { Dialog } from "radix-ui";
import { Camera, Hash, Monitor, QrCode, RefreshCw, X } from "lucide-react";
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
import { FOCUS_RING } from "../ui/styles";

type Mode = "choose" | "show" | "join";
type JoinTab = "scan" | "type";

export function pairRefusalWords(reason: ConnectPairReason | null | undefined, name?: string | null): string {
  switch (reason) {
    case "expired":
      return CONNECT.refusalExpired;
    case "wrong":
      return CONNECT.refusalWrong;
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
 * Guided pairing dialog opened from Settings → My computers (CN1.11a).
 * Fits 720×480 without scrolling by laying out the QR picture beside its text below 600 px height.
 */
export function PairDialog() {
  const open = useConnect((s) => s.pairDialogOpen);
  const closeDialog = useConnect((s) => s.closePairDialog);
  const pushResult = useConnect((s) => s.pairResult);
  const clearPairResult = useConnect((s) => s.clearPairResult);

  const [mode, setMode] = useState<Mode>("choose");
  const [joinTab, setJoinTab] = useState<JoinTab>("scan");
  const [windowData, setWindowData] = useState<PairWindowDto | null>(null);
  const [windowError, setWindowError] = useState<string | null>(null);
  const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));

  // Type-the-numbers state
  const [nearby, setNearby] = useState<NearbyPairComputerDto[]>([]);
  const [loadingNearby, setLoadingNearby] = useState(false);
  const [selectedId, setSelectedId] = useState<string>("");
  const [codeInput, setCodeInput] = useState("");
  const [pairing, setPairing] = useState(false);
  const [localResult, setLocalResult] = useState<PairResultDto | null>(null);

  const activeResult = localResult ?? pushResult;
  const expired = windowData !== null && nowSec >= windowData.expiresAt;

  // Countdown tick while showing a pairing code.
  useEffect(() => {
    if (!open || mode !== "show" || !windowData) return;
    const id = setInterval(() => setNowSec(Math.floor(Date.now() / 1000)), 1000);
    return () => clearInterval(id);
  }, [open, mode, windowData]);

  const handleClose = useCallback(() => {
    if (mode === "show" && windowData) {
      void ipc.connectPairCancel().catch(() => undefined);
    }
    setMode("choose");
    setJoinTab("scan");
    setWindowData(null);
    setWindowError(null);
    setNearby([]);
    setSelectedId("");
    setCodeInput("");
    setPairing(false);
    setLocalResult(null);
    clearPairResult();
    closeDialog();
  }, [mode, windowData, clearPairResult, closeDialog]);

  const openShowWindow = useCallback(async () => {
    setWindowError(null);
    setLocalResult(null);
    clearPairResult();
    setMode("show");
    try {
      const dto = await ipc.connectPairOpen();
      setNowSec(Math.floor(Date.now() / 1000));
      setWindowData(dto);
    } catch (err) {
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
    clearPairResult();
    setMode("join");
    setJoinTab("scan");
  }, [clearPairResult]);

  const switchJoinTab = useCallback(
    (tab: JoinTab) => {
      setJoinTab(tab);
      setLocalResult(null);
      if (tab === "type") {
        void refreshNearby();
      }
    },
    [refreshNearby],
  );

  const handleQrDecoded = useCallback(async (text: string) => {
    setPairing(true);
    setLocalResult(null);
    try {
      const res = await ipc.connectPairWithQr(text);
      setLocalResult(res);
    } catch {
      setLocalResult({ ok: false, reason: "unreachable" });
    } finally {
      setPairing(false);
    }
  }, []);

  const handleSubmitCode = useCallback(async () => {
    const digits = codeInput.replace(/[^0-9]/g, "");
    if (!selectedId || digits.length !== 6) return;
    setPairing(true);
    setLocalResult(null);
    try {
      const res = await ipc.connectPairWithCode(selectedId, codeInput);
      setLocalResult(res);
    } catch {
      setLocalResult({ ok: false, reason: "unreachable" });
    } finally {
      setPairing(false);
    }
  }, [selectedId, codeInput]);

  const digitCount = codeInput.replace(/[^0-9]/g, "").length;
  const selectedName = nearby.find((c) => c.id === selectedId)?.name ?? "the other computer";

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
          className="fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100vh-1.5rem)] w-[38rem] max-w-[94vw] -translate-x-1/2 -translate-y-1/2 flex-col overflow-y-auto rounded-2xl border border-border bg-surface shadow-pop"
        >
          <div className="flex items-center justify-between border-b border-border px-5 py-3">
            <Dialog.Title className="text-base font-semibold">{CONNECT.pairTitle}</Dialog.Title>
            <Dialog.Close
              aria-label={CONNECT.cancel}
              className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg"
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">{CONNECT.sameNetworkNote}</Dialog.Description>

          <div className="p-5">
            {mode === "choose" && (
              <div className="grid gap-3 sm:grid-cols-2">
                <button
                  type="button"
                  onClick={() => void openShowWindow()}
                  className={`flex flex-col items-start gap-2 rounded-xl border border-border bg-bg-muted/40 p-4 text-left hover:bg-bg-muted ${FOCUS_RING}`}
                >
                  <QrCode size={20} className="text-accent" aria-hidden />
                  <span className="text-sm font-medium">{CONNECT.chooseShow}</span>
                  <span className="text-xs text-fg-muted">{CONNECT.chooseShowHelp}</span>
                </button>
                <button
                  type="button"
                  onClick={enterJoin}
                  className={`flex flex-col items-start gap-2 rounded-xl border border-border bg-bg-muted/40 p-4 text-left hover:bg-bg-muted ${FOCUS_RING}`}
                >
                  <Camera size={20} className="text-accent" aria-hidden />
                  <span className="text-sm font-medium">{CONNECT.chooseJoin}</span>
                  <span className="text-xs text-fg-muted">{CONNECT.chooseJoinHelp}</span>
                </button>
              </div>
            )}

            {mode === "show" && (
              <div className="space-y-4">
                {activeResult?.ok ? (
                  <div className="space-y-3 text-center">
                    <p className="text-sm font-medium text-success">
                      {CONNECT.pairedSuccess(activeResult.name ?? "your other computer")}
                    </p>
                    <button
                      type="button"
                      onClick={handleClose}
                      className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
                    >
                      {CONNECT.done}
                    </button>
                  </div>
                ) : windowError ? (
                  <div className="space-y-3">
                    <p role="alert" className="text-sm text-danger">
                      {windowError}
                    </p>
                    <button
                      type="button"
                      onClick={handleClose}
                      className="inline-flex items-center justify-center rounded-lg border border-border px-3.5 py-1.5 text-sm text-fg hover:bg-bg-muted"
                    >
                      {CONNECT.cancel}
                    </button>
                  </div>
                ) : windowData ? (
                  <div
                    data-pair-show-layout
                    className="flex flex-col items-center gap-4 [@media(max-height:600px)]:flex-row [@media(max-height:600px)]:items-start"
                  >
                    <QrPicture matrix={windowData.qr} />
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
                      <div className="pt-1">
                        <button
                          type="button"
                          onClick={handleClose}
                          className="inline-flex items-center justify-center rounded-lg border border-border px-3.5 py-1.5 text-sm text-fg hover:bg-bg-muted"
                        >
                          {CONNECT.cancel}
                        </button>
                      </div>
                    </div>
                  </div>
                ) : (
                  <p className="text-sm text-fg-muted">{CONNECT.connecting}</p>
                )}
              </div>
            )}

            {mode === "join" && (
              <div className="space-y-4">
                {activeResult?.ok ? (
                  <div className="space-y-3 text-center">
                    <p className="text-sm font-medium text-success">
                      {CONNECT.pairedSuccess(activeResult.name ?? selectedName)}
                    </p>
                    <button
                      type="button"
                      onClick={handleClose}
                      className="btn-primary inline-flex items-center justify-center rounded-lg px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
                    >
                      {CONNECT.done}
                    </button>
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
                    <div className="flex gap-2" role="tablist" aria-label={CONNECT.pairTitle}>
                      <button
                        type="button"
                        role="tab"
                        aria-selected={joinTab === "scan"}
                        onClick={() => switchJoinTab("scan")}
                        className={`inline-flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-sm ${
                          joinTab === "scan"
                            ? "border-accent bg-accent text-accent-fg"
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
                            ? "border-accent bg-accent text-accent-fg"
                            : "border-border hover:bg-bg-muted"
                        } ${FOCUS_RING}`}
                      >
                        <Hash size={14} aria-hidden />
                        {CONNECT.typeTab}
                      </button>
                    </div>

                    {joinTab === "scan" ? (
                      <ScanCamera onDecoded={(text) => void handleQrDecoded(text)} />
                    ) : (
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
                          <p className="rounded-lg border border-border bg-bg-muted/50 px-3 py-2.5 text-xs text-fg-muted">
                            {CONNECT.nearbyEmpty}
                          </p>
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
                          <button
                            type="button"
                            onClick={handleClose}
                            className="inline-flex items-center justify-center rounded-lg border border-border px-3.5 py-1.5 text-sm text-fg hover:bg-bg-muted"
                          >
                            {CONNECT.cancel}
                          </button>
                        </div>
                      </div>
                    )}

                    {activeResult && !activeResult.ok && activeResult.reason && (
                      <p role="alert" className="text-xs text-danger">
                        {pairRefusalWords(activeResult.reason, activeResult.name)}
                      </p>
                    )}
                  </>
                )}
              </div>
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
