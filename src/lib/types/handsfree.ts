// [0.8.5] Hands Free floating pill, overlay annotation, and settings DTO shapes.

export type HandsFreeMode = "act" | "guide";
export type HandsFreeSpeed = "turbo" | "balanced" | "sharp";
export type HandsFreePhase =
  | "idle"
  | "listening"
  | "thinking"
  | "acting"
  | "guiding"
  | "confirming"
  | "paused"
  | "done"
  | "error";
export type HandsFreeConfirmDecision = "allow" | "skip" | "stop";

export interface HandsFreeConfirm {
  id: string;
  summary: string;
  reason: string;
  targetApp: string;
  actionKind: string;
}

export interface HandsFreeSettings {
  shortcut: string | null;
  /** Why the shortcut does nothing, when it could not be registered. */
  shortcutError?: string | null;
  defaultMode: HandsFreeMode;
  speed: HandsFreeSpeed;
  pauseOnMouseMove: boolean;
  confirmSensitive: boolean;
  speakStatus: boolean;
  customInstructions: string;
}

export interface HandsFreeStatus {
  phase: HandsFreePhase;
  mode: HandsFreeMode;
  speed: HandsFreeSpeed;
  goal: string;
  stepIndex: number;
  maxSteps: number;
  caption: string;
  lastLatencyMs: number | null;
  modelName: string | null;
  supportsVision: boolean;
  computerAvailable: boolean;
  screenRecordingGranted?: boolean;
  accessibilityGranted?: boolean;
  pendingConfirmation: HandsFreeConfirm | null;
  pausedReason: string | null;
  error: string | null;
  errorCode: string | null;
  guideMessage: string | null;
  speakStatus: boolean;
  speechReady?: boolean;
  speechModelName?: string | null;
  speechLoaded?: boolean;
  speechLoading?: boolean;
  speechDownloading?: boolean;
  speechOfferName?: string | null;
  speechOfferBytes?: number | null;
  voiceReady?: boolean;
  voiceModelName?: string | null;
  voiceLoaded?: boolean;
  voiceLoading?: boolean;
  voiceDownloading?: boolean;
  voiceOfferName?: string | null;
  voiceOfferBytes?: number | null;
}

export interface HandsFreeVisionModel {
  path: string;
  name: string;
  sizeBytes: number;
  loaded: boolean;
}

export interface OverlayAnnotation {
  id: string;
  kind: string;
  x: number;
  y: number;
  width?: number;
  height?: number;
  label?: string;
  step?: number;
}

export interface OverlayStatePayload {
  mode: "idle" | "computer" | "handsfree-act" | "handsfree-guide" | string;
  annotations: OverlayAnnotation[];
}
