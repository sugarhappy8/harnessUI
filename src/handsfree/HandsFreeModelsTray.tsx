// [0.8.7] Compact expandable models, voice/speech readiness, mode & speed tray for Hands Free.
import {
  CheckCircle2,
  Download,
  Eye,
  Hand,
  Loader2,
  Mic,
  Play,
  Sparkles,
  Volume2,
  Zap,
} from "lucide-react";
import { sortMicrophones, type MicrophoneDevice } from "../lib/dictate/devices";
import type {
  HandsFreeMode,
  HandsFreeSpeed,
  HandsFreeStatus,
  HandsFreeVisionModel,
} from "../lib/types";
import { formatBytes } from "../lib/format";
import { HANDS_FREE } from "../lib/words";
import { FOCUS_RING } from "../components/ui/styles";

const SPEEDS: readonly HandsFreeSpeed[] = ["turbo", "balanced", "sharp"];

function StatusChip(props: {
  icon: typeof Eye;
  label: string;
  ready: boolean;
  loading?: boolean;
  downloading?: boolean;
  name?: string | null;
  offerName?: string | null;
  offerBytes?: number | null;
  actionLabel?: string;
  onAction?: () => void;
}) {
  const Icon = props.icon;
  return (
    <div className="hf-chip flex items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-xs">
      <div className="flex min-w-0 items-center gap-2">
        <span
          className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-lg ${
            props.ready
              ? "bg-success/15 text-success"
              : props.loading || props.downloading
                ? "bg-accent/15 text-accent"
                : "bg-bg-muted text-fg-muted"
          }`}
        >
          {props.loading || props.downloading ? (
            <Loader2 size={13} className="animate-spin" aria-hidden />
          ) : props.ready ? (
            <CheckCircle2 size={13} aria-hidden />
          ) : (
            <Icon size={13} aria-hidden />
          )}
        </span>
        <div className="min-w-0">
          <p className="truncate font-medium text-fg">{props.label}</p>
          <p className="truncate text-xs text-fg-muted">
            {props.loading
              ? HANDS_FREE.engineLoading
              : props.downloading
                ? HANDS_FREE.engineDownloading
                : props.ready
                  ? props.name || HANDS_FREE.engineReady
                  : props.offerName
                    ? `${props.offerName}${props.offerBytes ? ` · ${formatBytes(props.offerBytes)}` : ""}`
                    : HANDS_FREE.engineMissing}
          </p>
        </div>
      </div>
      {!props.ready && !props.loading && !props.downloading && props.onAction && props.actionLabel && (
        <button
          type="button"
          onClick={props.onAction}
          className={`inline-flex shrink-0 items-center gap-1 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg transition-opacity hover:opacity-90 ${FOCUS_RING}`}
        >
          <Download size={11} aria-hidden />
          <span>{props.actionLabel}</span>
        </button>
      )}
    </div>
  );
}

export function HandsFreeModelsTray(props: {
  status: HandsFreeStatus;
  mode: HandsFreeMode;
  speed: HandsFreeSpeed;
  visionModels: HandsFreeVisionModel[];
  loadingModelPath: string | null;
  installingKind: "speech" | "voice" | null;
  microphones?: MicrophoneDevice[];
  selectedMicId?: string | null;
  activeMicLabel?: string | null;
  skippedLoopback?: string | null;
  recentGoals?: string[];
  onRunGoal?: (goal: string) => void;
  onClearRecentGoals?: () => void;
  onSelectMic?: (deviceId: string | null) => void;
  onModeChange: (mode: HandsFreeMode) => void;
  onSpeedChange: (speed: HandsFreeSpeed) => void;
  onLoadVision: (path: string) => void;
  onBrowseModels: () => void;
  onInstallVoice: (kind: "speech" | "voice") => void;
  onOpenVoiceSettings: () => void;
}) {
  const {
    status,
    mode,
    speed,
    visionModels,
    loadingModelPath,
    installingKind,
    microphones = [],
    selectedMicId = null,
    activeMicLabel = null,
    skippedLoopback = null,
    recentGoals = [],
    onRunGoal,
    onClearRecentGoals,
    onSelectMic,
    onModeChange,
    onSpeedChange,
    onLoadVision,
    onBrowseModels,
    onInstallVoice,
    onOpenVoiceSettings,
  } = props;

  return (
    <div className="hf-drawer space-y-2.5 border-t px-3.5 py-3 text-xs">
      {/* Mode + Speed compact controls */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div
          className="flex items-center rounded-full bg-bg-muted/80 p-0.5"
          role="group"
          aria-label={HANDS_FREE.defaultModeLabel}
        >
          <button
            type="button"
            onClick={() => onModeChange("act")}
            aria-pressed={mode === "act"}
            className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-xs font-medium transition-all ${FOCUS_RING} ${
              mode === "act"
                ? "bg-surface text-fg shadow-sm"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            <Hand size={11} aria-hidden />
            <span>{HANDS_FREE.modes.act}</span>
          </button>
          <button
            type="button"
            onClick={() => onModeChange("guide")}
            aria-pressed={mode === "guide"}
            className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-xs font-medium transition-all ${FOCUS_RING} ${
              mode === "guide"
                ? "bg-surface text-fg shadow-sm"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            <Eye size={11} aria-hidden />
            <span>{HANDS_FREE.modes.guide}</span>
          </button>
        </div>

        <div
          className="flex items-center rounded-full bg-bg-muted/80 p-0.5"
          role="group"
          aria-label={HANDS_FREE.speedLabel}
        >
          {SPEEDS.map((sp) => (
            <button
              key={sp}
              type="button"
              onClick={() => onSpeedChange(sp)}
              aria-pressed={speed === sp}
              className={`inline-flex items-center gap-1 rounded-full px-2 py-1 text-xs font-medium transition-all ${FOCUS_RING} ${
                speed === sp
                  ? "bg-surface text-fg shadow-sm"
                  : "text-fg-muted hover:text-fg"
              }`}
            >
              {sp === "turbo" && <Zap size={10} className="text-warning" aria-hidden />}
              <span>{HANDS_FREE.speeds[sp]}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Vision model status + 1-click switcher when missing */}
      {!status.supportsVision ? (
        <div className="hf-chip space-y-2 rounded-xl px-3 py-2.5">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <p className="font-semibold text-fg">{HANDS_FREE.noVisionTitle}</p>
              <p className="text-xs text-fg-muted">{HANDS_FREE.noVisionBody}</p>
            </div>
            <button
              type="button"
              onClick={onBrowseModels}
              className={`inline-flex shrink-0 items-center gap-1 rounded-full bg-bg-muted px-2.5 py-1 text-xs font-medium text-fg hover:bg-surface ${FOCUS_RING}`}
            >
              <Sparkles size={11} aria-hidden />
              <span>{HANDS_FREE.noVisionBrowse}</span>
            </button>
          </div>
          {visionModels.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {visionModels.slice(0, 3).map((m) => (
                <button
                  key={m.path}
                  type="button"
                  disabled={loadingModelPath !== null}
                  onClick={() => onLoadVision(m.path)}
                  className={`inline-flex items-center gap-1.5 rounded-full bg-accent px-2.5 py-1 text-xs font-medium text-accent-fg transition-opacity hover:opacity-90 disabled:opacity-60 ${FOCUS_RING}`}
                >
                  {loadingModelPath === m.path ? (
                    <Loader2 size={11} className="animate-spin" aria-hidden />
                  ) : (
                    <Play size={10} aria-hidden />
                  )}
                  <span>
                    Load {m.name} ({formatBytes(m.sizeBytes)})
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
          <StatusChip
            icon={Volume2}
            label={HANDS_FREE.voiceLabel}
            ready={Boolean(status.voiceReady)}
            loading={Boolean(status.voiceLoading)}
            downloading={Boolean(status.voiceDownloading) || installingKind === "voice"}
            name={status.voiceModelName}
            offerName={status.voiceOfferName}
            offerBytes={status.voiceOfferBytes}
            actionLabel={status.voiceOfferName ? HANDS_FREE.getVoice : HANDS_FREE.openVoiceSettings}
            onAction={() =>
              status.voiceOfferName ? onInstallVoice("voice") : onOpenVoiceSettings()
            }
          />
          <StatusChip
            icon={Mic}
            label={HANDS_FREE.speechLabel}
            ready={Boolean(status.speechReady)}
            loading={Boolean(status.speechLoading)}
            downloading={Boolean(status.speechDownloading) || installingKind === "speech"}
            name={status.speechModelName}
            offerName={status.speechOfferName}
            offerBytes={status.speechOfferBytes}
            actionLabel={status.speechOfferName ? HANDS_FREE.getSpeech : HANDS_FREE.openVoiceSettings}
            onAction={() =>
              status.speechOfferName ? onInstallVoice("speech") : onOpenVoiceSettings()
            }
          />
        </div>
      )}

      {/* Compact microphone selector row */}
      {(() => {
        const sortedMics = sortMicrophones(microphones);
        const selectedMic = selectedMicId
          ? (sortedMics.find((m) => m.deviceId === selectedMicId) ?? null)
          : null;
        const physicalMics = sortedMics.filter((m) => !m.isLoopback);
        const loopbackMics = sortedMics.filter((m) => m.isLoopback);
        const shownLoopbacks = loopbackMics.filter(
          (m, idx) => idx < 2 || m.deviceId === selectedMicId,
        );
        const visibleMics = [...physicalMics, ...shownLoopbacks];
        return (
          <div className="hf-chip space-y-1.5 rounded-xl px-2.5 py-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex min-w-0 items-center gap-1.5">
                <Mic size={12} className="shrink-0 text-fg-muted" aria-hidden />
                <span className="font-medium text-fg">{HANDS_FREE.micLabel}</span>
                <span className="truncate text-xs text-fg-muted">
                  {activeMicLabel ?? selectedMic?.label ?? HANDS_FREE.micAuto}
                </span>
              </div>
              {skippedLoopback && (
                <span className="truncate text-xs text-warning">
                  Skipped {skippedLoopback}
                </span>
              )}
            </div>
            {visibleMics.length > 0 && onSelectMic && (
              <div
                className="flex max-h-24 flex-wrap gap-1 overflow-y-auto"
                role="group"
                aria-label={HANDS_FREE.micLabel}
              >
                <button
                  type="button"
                  onClick={() => onSelectMic(null)}
                  aria-pressed={!selectedMicId}
                  className={`rounded-full px-2 py-0.5 text-xs font-medium transition-colors ${FOCUS_RING} ${
                    !selectedMicId
                      ? "bg-surface text-fg shadow-sm"
                      : "bg-bg-muted/70 text-fg-muted hover:text-fg"
                  }`}
                >
                  {HANDS_FREE.micAuto}
                </button>
                {visibleMics.map((mic) => (
                  <button
                    key={mic.deviceId}
                    type="button"
                    onClick={() => onSelectMic(mic.deviceId)}
                    aria-pressed={selectedMicId === mic.deviceId}
                    className={`max-w-[200px] truncate rounded-full px-2 py-0.5 text-xs font-medium transition-colors ${FOCUS_RING} ${
                      selectedMicId === mic.deviceId
                        ? "bg-surface text-fg shadow-sm"
                        : "bg-bg-muted/70 text-fg-muted hover:text-fg"
                    }`}
                  >
                    {mic.label}
                    {mic.isLoopback ? ` (${HANDS_FREE.micSystemAudio})` : ""}
                  </button>
                ))}
              </div>
            )}
          </div>
        );
      })()}

      {/* Quick re-run chips for recent goals while idle */}
      {recentGoals.length > 0 && onRunGoal && (
        <div className="hf-chip space-y-1.5 rounded-xl px-2.5 py-2">
          <div className="flex items-center justify-between gap-2">
            <span className="font-medium text-fg">{HANDS_FREE.recentLabel}</span>
            {onClearRecentGoals && (
              <button
                type="button"
                onClick={onClearRecentGoals}
                className={`rounded px-1.5 py-0.5 text-xs text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
              >
                {HANDS_FREE.recentClear}
              </button>
            )}
          </div>
          <div className="flex flex-wrap gap-1.5" role="group" aria-label={HANDS_FREE.recentLabel}>
            {recentGoals.map((goal) => (
              <button
                key={goal}
                type="button"
                onClick={() => onRunGoal(goal)}
                className={`max-w-full truncate rounded-full border border-border/70 bg-bg-muted/70 px-2.5 py-1 text-xs font-medium text-fg transition-colors hover:bg-surface ${FOCUS_RING}`}
              >
                {goal}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
