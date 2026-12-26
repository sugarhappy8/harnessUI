// [0.8.5] Zustand store mirroring live Hands Free status across Sidebar, Settings, and Pill.
import { create } from "zustand";
import * as ipc from "../lib/ipc";
import type { HandsFreeMode, HandsFreeStatus } from "../lib/types";

export const DEFAULT_HANDSFREE_STATUS: HandsFreeStatus = {
  phase: "idle",
  mode: "act",
  speed: "balanced",
  goal: "",
  stepIndex: 0,
  maxSteps: 24,
  caption: "",
  lastLatencyMs: null,
  modelName: null,
  supportsVision: false,
  computerAvailable: true,
  screenRecordingGranted: true,
  accessibilityGranted: true,
  pendingConfirmation: null,
  pausedReason: null,
  error: null,
  errorCode: null,
  guideMessage: null,
  speakStatus: true,
  speechReady: false,
  speechModelName: null,
  speechLoaded: false,
  speechLoading: false,
  speechDownloading: false,
  speechOfferName: null,
  speechOfferBytes: null,
  voiceReady: false,
  voiceModelName: null,
  voiceLoaded: false,
  voiceLoading: false,
  voiceDownloading: false,
  voiceOfferName: null,
  voiceOfferBytes: null,
};

interface HandsFreeStore {
  status: HandsFreeStatus;
  setStatus: (status: HandsFreeStatus) => void;
  refresh: () => Promise<void>;
  open: (mode?: HandsFreeMode) => Promise<void>;
  stop: () => Promise<void>;
}

export function isHandsFreeActive(status: HandsFreeStatus): boolean {
  return (
    status.phase === "listening" ||
    status.phase === "thinking" ||
    status.phase === "acting" ||
    status.phase === "guiding" ||
    status.phase === "confirming" ||
    status.phase === "paused"
  );
}

export const useHandsFree = create<HandsFreeStore>((set) => ({
  status: DEFAULT_HANDSFREE_STATUS,
  setStatus: (status) => set({ status }),
  refresh: async () => {
    try {
      const status = await ipc.handsfreeStatus();
      set({ status });
    } catch {
      // Ignore if running in minimal test harness without Hands Free mock.
    }
  },
  open: async (mode) => {
    const status = await ipc.handsfreeOpen(mode);
    set({ status });
  },
  stop: async () => {
    const status = await ipc.handsfreeStop();
    set({ status });
  },
}));
