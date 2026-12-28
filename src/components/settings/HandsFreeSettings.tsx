// [0.8.5] Settings -> Hands free: shortcut, default mode & speed, safety brakes, and readiness.
import { useEffect, useRef, useState } from "react";
import { CheckCircle2, Eye, Hand, ShieldCheck, Zap } from "lucide-react";
import * as ipc from "../../lib/ipc";
import {
  HANDSFREE_MIC_EVENT,
  HANDSFREE_MIC_STORAGE_KEY,
  listMicrophones,
  loadHandsFreeMicId,
  saveHandsFreeMicId,
  sortMicrophones,
  type MicrophoneDevice,
} from "../../lib/dictate/devices";
import type {
  ErrorInfo,
  HandsFreeMode,
  HandsFreeSettings as HandsFreeSettingsDto,
  HandsFreeSpeed,
} from "../../lib/types";
import { HANDS_FREE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useHandsFree } from "../../store/handsfree";
import { ErrorBanner } from "../ErrorBanner";
import { SelectField } from "../ui/SelectField";
import { SwitchField } from "../ui/SwitchField";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";
import { SettingsCard } from "./SettingsPage";
import { keyEventToAccelerator } from "./accelerator";

const AUTO_MIC_VALUE = "__auto__";

const DEFAULT_SETTINGS: HandsFreeSettingsDto = {
  shortcut: null,
  defaultMode: "act",
  speed: "balanced",
  pauseOnMouseMove: true,
  confirmSensitive: false,
  speakStatus: true,
  customInstructions: "",
};

const QUICK_PRESETS = ["Alt+Space", "Control+Shift+Space"] as const;

export function HandsFreeSettings(props: {
  onOpenModels?: () => void;
  onOpenPermissions?: () => void;
}) {
  const [settings, setSettings] = useState<HandsFreeSettingsDto>(DEFAULT_SETTINGS);
  const [microphones, setMicrophones] = useState<MicrophoneDevice[]>([]);
  const [selectedMicId, setSelectedMicId] = useState<string | null>(() => loadHandsFreeMicId());
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const seqRef = useRef(0);
  const settingsRef = useRef<HandsFreeSettingsDto>(DEFAULT_SETTINGS);
  const status = useHandsFree((s) => s.status);
  const refreshStatus = useHandsFree((s) => s.refresh);

  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);

  useEffect(() => {
    let alive = true;
    const refreshMics = () => {
      void listMicrophones().then((list) => {
        if (alive) setMicrophones(list);
      });
    };
    refreshMics();
    const onMicChanged = (e: Event) => {
      const detail = (e as CustomEvent<string | null>).detail;
      setSelectedMicId(detail ?? loadHandsFreeMicId());
    };
    const onStorage = (e: StorageEvent) => {
      if (e.key === HANDSFREE_MIC_STORAGE_KEY || e.key === null) {
        setSelectedMicId(loadHandsFreeMicId());
      }
    };
    window.addEventListener(HANDSFREE_MIC_EVENT, onMicChanged);
    window.addEventListener("storage", onStorage);
    const media = typeof navigator !== "undefined" ? navigator.mediaDevices : undefined;
    media?.addEventListener?.("devicechange", refreshMics);
    return () => {
      alive = false;
      window.removeEventListener(HANDSFREE_MIC_EVENT, onMicChanged);
      window.removeEventListener("storage", onStorage);
      media?.removeEventListener?.("devicechange", refreshMics);
    };
  }, []);

  useEffect(() => {
    let alive = true;
    const seq = seqRef.current;
    void refreshStatus();
    ipc
      .handsfreeSettings()
      .then((s) => {
        if (alive && seqRef.current === seq) {
          settingsRef.current = s;
          setSettings(s);
        }
      })
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, [refreshStatus]);

  // A voice or speech model on its way: asked again until it has ended, or its row would keep
  // saying it downloads. The pill does the same for its own window.
  const downloading = status.voiceDownloading || status.speechDownloading;
  useEffect(() => {
    if (!downloading) return;
    const timer = window.setInterval(() => void refreshStatus(), 2500);
    return () => window.clearInterval(timer);
  }, [downloading, refreshStatus]);

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecording(false);
        return;
      }
      const accel = keyEventToAccelerator(e);
      if (!accel) return;
      setRecording(false);
      void saveHotkey(accel);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording]);

  async function saveHotkey(combo: string | null) {
    const seq = ++seqRef.current;
    setBusy(true);
    setError(null);
    try {
      const next = await ipc.handsfreeSetHotkey(combo);
      if (seq === seqRef.current) {
        settingsRef.current = next;
        setSettings(next);
      }
    } catch (err) {
      if (seq === seqRef.current) setError(toErrorInfo(err));
    } finally {
      if (seq === seqRef.current) setBusy(false);
    }
  }

  async function patchSettings(patch: Partial<HandsFreeSettingsDto>) {
    const seq = ++seqRef.current;
    const prev = settingsRef.current;
    const draft: HandsFreeSettingsDto = { ...prev, ...patch };
    settingsRef.current = draft;
    setSettings(draft);
    setBusy(true);
    setError(null);
    try {
      const next = await ipc.handsfreeSetSettings(draft);
      if (seq === seqRef.current) {
        settingsRef.current = next;
        setSettings(next);
      }
    } catch (err) {
      if (seq === seqRef.current) {
        settingsRef.current = prev;
        setSettings(prev);
        setError(toErrorInfo(err));
      }
    } finally {
      if (seq === seqRef.current) setBusy(false);
    }
  }

  return (
    <div className="space-y-4 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

      <SettingsCard
        title={HANDS_FREE.settingsHeading}
        description={HANDS_FREE.settingsHelp}
        action={
          <button
            type="button"
            onClick={() => void ipc.handsfreeOpen().catch((err) => setError(toErrorInfo(err)))}
            className={`inline-flex items-center gap-1.5 ${PRIMARY_BUTTON}`}
          >
            <Eye size={14} aria-hidden />
            <span>{HANDS_FREE.tryIt}</span>
          </button>
        }
      >
        <div className="flex flex-wrap items-center gap-2">
          <span className="rounded-lg border border-border bg-surface px-3 py-1.5 font-mono text-xs">
            {recording
              ? HANDS_FREE.shortcutRecording
              : (settings.shortcut ?? HANDS_FREE.shortcutOff)}
          </span>
          <button
            type="button"
            disabled={busy}
            onClick={() => setRecording((r) => !r)}
            className={SECONDARY_BUTTON}
          >
            {recording ? "Cancel" : HANDS_FREE.shortcutRecord}
          </button>
          {settings.shortcut && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void saveHotkey(null)}
              className={SECONDARY_BUTTON}
            >
              {HANDS_FREE.shortcutClear}
            </button>
          )}
        </div>
        {settings.shortcut && settings.shortcutError && (
          <p role="alert" className="mt-2 text-xs text-warning">
            {HANDS_FREE.shortcutNotWorking}
          </p>
        )}
        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
          <span className="text-xs text-fg-muted">Quick presets:</span>
          {QUICK_PRESETS.map((preset) => (
            <button
              key={preset}
              type="button"
              disabled={busy}
              onClick={() => void saveHotkey(preset)}
              className={`rounded-full border border-border bg-bg-muted px-2.5 py-1 text-xs font-medium text-fg hover:bg-bg ${FOCUS_RING}`}
            >
              {preset}
            </button>
          ))}
        </div>
      </SettingsCard>

      <SettingsCard title={HANDS_FREE.behaviorHeading}>
        <div className="space-y-4">
          <div className="space-y-1.5">
            <p className="text-xs font-medium text-fg-muted">{HANDS_FREE.defaultModeLabel}</p>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2" role="group" aria-label={HANDS_FREE.defaultModeLabel}>
              {(["act", "guide"] as readonly HandsFreeMode[]).map((m) => (
                <button
                  key={m}
                  type="button"
                  aria-pressed={settings.defaultMode === m}
                  onClick={() => void patchSettings({ defaultMode: m })}
                  className={`flex items-start gap-2 rounded-xl border p-3 text-left transition-colors ${FOCUS_RING} ${
                    settings.defaultMode === m
                      ? "border-accent bg-accent/10"
                      : "border-border bg-surface hover:bg-bg-muted"
                  }`}
                >
                  {m === "act" ? (
                    <Hand size={15} aria-hidden className="mt-0.5 shrink-0 text-accent" />
                  ) : (
                    <Eye size={15} aria-hidden className="mt-0.5 shrink-0 text-accent" />
                  )}
                  <span className="min-w-0">
                    <span className="block text-sm font-medium text-fg">
                      {HANDS_FREE.modes[m]}
                    </span>
                    <span className="block text-xs text-fg-muted">
                      {HANDS_FREE.modeHelp[m]}
                    </span>
                  </span>
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-1.5">
            <p className="text-xs font-medium text-fg-muted">{HANDS_FREE.speedLabel}</p>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3" role="group" aria-label={HANDS_FREE.speedLabel}>
              {(["turbo", "balanced", "sharp"] as readonly HandsFreeSpeed[]).map((sp) => (
                <button
                  key={sp}
                  type="button"
                  aria-pressed={settings.speed === sp}
                  onClick={() => void patchSettings({ speed: sp })}
                  className={`flex items-start gap-2 rounded-xl border p-2.5 text-left transition-colors ${FOCUS_RING} ${
                    settings.speed === sp
                      ? "border-accent bg-accent/10"
                      : "border-border bg-surface hover:bg-bg-muted"
                  }`}
                >
                  <Zap
                    size={14}
                    aria-hidden
                    className={`mt-0.5 shrink-0 ${sp === "turbo" ? "text-warning" : "text-fg-muted"}`}
                  />
                  <span className="min-w-0">
                    <span className="block text-sm font-medium text-fg">
                      {HANDS_FREE.speeds[sp]}
                    </span>
                    <span className="block text-xs text-fg-muted">
                      {HANDS_FREE.speedHelp[sp]}
                    </span>
                  </span>
                </button>
              ))}
            </div>
          </div>

          {(() => {
            const sortedMics = sortMicrophones(microphones);
            const hasSelected =
              !selectedMicId || sortedMics.some((mic) => mic.deviceId === selectedMicId);
            const micOptions = [
              { value: AUTO_MIC_VALUE, label: HANDS_FREE.micAuto },
              ...(!hasSelected && selectedMicId
                ? [{ value: selectedMicId, label: "Saved microphone (disconnected)" }]
                : []),
              ...sortedMics.map((mic) => ({
                value: mic.deviceId,
                label: mic.label,
                ...(mic.isLoopback ? { hint: HANDS_FREE.micSystemAudio } : {}),
              })),
            ];
            return (
              <SelectField
                id="handsfree-microphone"
                label={HANDS_FREE.micLabel}
                value={selectedMicId ?? AUTO_MIC_VALUE}
                options={micOptions}
                onChange={(val) => {
                  const next = val === AUTO_MIC_VALUE ? null : val;
                  setSelectedMicId(next);
                  saveHandsFreeMicId(next);
                }}
              />
            );
          })()}

          <SwitchField
            checked={settings.speakStatus}
            onChange={(v) => void patchSettings({ speakStatus: v })}
            label={HANDS_FREE.speakStatusLabel}
            description={HANDS_FREE.speakStatusHelp}
          />

          <div className="space-y-1.5">
            <label
              htmlFor="handsfree-custom-instructions"
              className="block text-xs font-medium text-fg-muted"
            >
              {HANDS_FREE.customInstructionsLabel}
            </label>
            <input
              id="handsfree-custom-instructions"
              type="text"
              value={settings.customInstructions}
              maxLength={400}
              onChange={(e) =>
                setSettings((prev) => ({ ...prev, customInstructions: e.target.value }))
              }
              onBlur={() =>
                void patchSettings({ customInstructions: settings.customInstructions })
              }
              placeholder={HANDS_FREE.customInstructionsPlaceholder}
              className={`w-full rounded-lg border border-border bg-surface px-3 py-2 text-sm text-fg placeholder:text-fg-muted ${FOCUS_RING}`}
            />
          </div>
        </div>
      </SettingsCard>

      <SettingsCard title={HANDS_FREE.safetyHeading}>
        <div className="space-y-3">
          <SwitchField
            checked={settings.pauseOnMouseMove}
            onChange={(v) => void patchSettings({ pauseOnMouseMove: v })}
            label={HANDS_FREE.pauseOnMouseLabel}
            description={HANDS_FREE.pauseOnMouseHelp}
          />
          <SwitchField
            checked={settings.confirmSensitive}
            onChange={(v) => void patchSettings({ confirmSensitive: v })}
            label={HANDS_FREE.confirmSensitiveLabel}
            description={HANDS_FREE.confirmSensitiveHelp}
          />
          <div className="flex items-start gap-2 rounded-lg border border-border bg-bg-muted/70 px-3 py-2 text-xs text-fg-muted">
            <ShieldCheck size={15} aria-hidden className="mt-0.5 shrink-0 text-success" />
            <p>{HANDS_FREE.brakesCallout}</p>
          </div>
        </div>
      </SettingsCard>

      <SettingsCard title={HANDS_FREE.readinessHeading}>
        <div className="space-y-2.5 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <CheckCircle2
                size={15}
                aria-hidden
                className={status.supportsVision ? "text-success" : "text-fg-muted"}
              />
              <span className="font-medium text-fg">
                {status.supportsVision
                  ? `${HANDS_FREE.visionReady}${status.modelName ? ` · ${status.modelName}` : ""}`
                  : HANDS_FREE.visionMissing}
              </span>
            </div>
            <div className="flex items-center gap-2">
              {props.onOpenModels && (
                <button type="button" onClick={props.onOpenModels} className={SECONDARY_BUTTON}>
                  {HANDS_FREE.openModels}
                </button>
              )}
              {props.onOpenPermissions && (
                <button type="button" onClick={props.onOpenPermissions} className={SECONDARY_BUTTON}>
                  {HANDS_FREE.openPermissions}
                </button>
              )}
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <CheckCircle2
                size={15}
                aria-hidden
                className={status.voiceReady ? "text-success" : "text-fg-muted"}
              />
              <span className="font-medium text-fg">
                {HANDS_FREE.voiceLabel}:{" "}
                <span className="font-normal text-fg-muted">
                  {status.voiceLoading
                    ? HANDS_FREE.engineLoading
                    : status.voiceDownloading
                      ? HANDS_FREE.engineDownloading
                      : status.voiceReady
                        ? (status.voiceModelName ?? HANDS_FREE.engineReady)
                        : HANDS_FREE.engineMissing}
                </span>
              </span>
            </div>
            {!status.voiceReady && !status.voiceDownloading && (
              <button
                type="button"
                onClick={() =>
                  void ipc
                    .handsfreeInstallVoice("voice")
                    .then((next) => useHandsFree.getState().setStatus(next))
                    .catch((err) => setError(toErrorInfo(err)))
                }
                className={SECONDARY_BUTTON}
              >
                {HANDS_FREE.getVoice}
              </button>
            )}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <CheckCircle2
                size={15}
                aria-hidden
                className={status.speechReady ? "text-success" : "text-fg-muted"}
              />
              <span className="font-medium text-fg">
                {HANDS_FREE.speechLabel}:{" "}
                <span className="font-normal text-fg-muted">
                  {status.speechLoading
                    ? HANDS_FREE.engineLoading
                    : status.speechDownloading
                      ? HANDS_FREE.engineDownloading
                      : status.speechReady
                        ? (status.speechModelName ?? HANDS_FREE.engineReady)
                        : HANDS_FREE.engineMissing}
                </span>
              </span>
            </div>
            {!status.speechReady && !status.speechDownloading && (
              <button
                type="button"
                onClick={() =>
                  void ipc
                    .handsfreeInstallVoice("speech")
                    .then((next) => useHandsFree.getState().setStatus(next))
                    .catch((err) => setError(toErrorInfo(err)))
                }
                className={SECONDARY_BUTTON}
              >
                {HANDS_FREE.getSpeech}
              </button>
            )}
          </div>
        </div>
      </SettingsCard>
    </div>
  );
}
