import { create } from "zustand";
import * as ipc from "../lib/ipc";
import { listenInEffect } from "../lib/listen";
import type {
  ConnectRelayArgs,
  ConnectStatus,
  LoadOnResult,
  PairRequestEvent,
  PairResultDto,
} from "../lib/types";
import { useApp } from "./app";

interface ConnectStoreState {
  status: ConnectStatus | null;
  loading: boolean;
  pairDialogOpen: boolean;
  pairRequest: PairRequestEvent | null;
  pairResult: PairResultDto | null;
  /** Shown right after clicking *Stop* on the host Using bar so *Switch on again* appears. */
  stoppedBanner: boolean;
  /** Latest non-blocking host notice (e.g. remote load or auto-stop). */
  notice: string | null;

  refresh: () => Promise<ConnectStatus | null>;
  setSharing: (on: boolean) => Promise<ConnectStatus>;
  setName: (name: string) => Promise<ConnectStatus>;
  setOptions: (opts: {
    allowRemoteLoad?: boolean;
    autoStopMinutes?: number;
    keepAwake?: boolean;
  }) => Promise<ConnectStatus>;
  setRelay: (args: ConnectRelayArgs) => Promise<ConnectStatus>;
  stopNow: () => Promise<ConnectStatus>;
  removeDevice: (id: string) => Promise<ConnectStatus>;
  setDeviceAllowed: (args: {
    id: string;
    canUseMine?: boolean;
    iUseTheirs?: boolean;
    lendMemory?: boolean;
    borrowMemory?: boolean;
  }) => Promise<ConnectStatus>;
  loadOn: (id: string, key: string) => Promise<LoadOnResult>;
  clearRpcCache: () => Promise<number>;

  openPairDialog: () => void;
  closePairDialog: () => void;
  answerPairRequest: (accept: boolean) => Promise<void>;
  clearPairResult: () => void;
  clearNotice: () => void;
  dismissStoppedBanner: () => void;
}

export const useConnect = create<ConnectStoreState>((set) => ({
  status: null,
  loading: false,
  pairDialogOpen: false,
  pairRequest: null,
  pairResult: null,
  stoppedBanner: false,
  notice: null,

  refresh: async () => {
    if (!ipc.isTauri()) return null;
    set({ loading: true });
    try {
      const status = await ipc.connectStatus();
      set({ status, loading: false });
      return status;
    } catch {
      set({ loading: false });
      return null;
    }
  },

  setSharing: async (on) => {
    const status = await ipc.setConnectSharing(on);
    set({ status, stoppedBanner: false });
    return status;
  },

  setName: async (name) => {
    const status = await ipc.setConnectName(name);
    set({ status });
    return status;
  },

  setOptions: async (opts) => {
    const status = await ipc.setConnectOptions(opts);
    set({ status });
    return status;
  },

  setRelay: async (args) => {
    const status = await ipc.setConnectRelay(args);
    set({ status });
    return status;
  },

  stopNow: async () => {
    const status = await ipc.connectStopNow();
    set({ status, stoppedBanner: true });
    return status;
  },

  removeDevice: async (id) => {
    const status = await ipc.connectRemove(id);
    set({ status });
    void useApp.getState().refreshModelOptions().catch(() => undefined);
    return status;
  },

  setDeviceAllowed: async (args) => {
    const status = await ipc.connectSetDeviceAllowed(args);
    set({ status });
    void useApp.getState().refreshModelOptions().catch(() => undefined);
    return status;
  },

  loadOn: async (id, key) => {
    const res = await ipc.connectLoadOn(id, key);
    void useApp.getState().refreshModelOptions().catch(() => undefined);
    return res;
  },

  clearRpcCache: () => ipc.connectClearRpcCache(),

  openPairDialog: () => set({ pairDialogOpen: true, pairResult: null }),
  closePairDialog: () => set({ pairDialogOpen: false }),

  answerPairRequest: async (accept) => {
    set({ pairRequest: null });
    await ipc.connectPairAnswer(accept);
  },

  clearPairResult: () => set({ pairResult: null }),
  clearNotice: () => set({ notice: null }),
  dismissStoppedBanner: () => set({ stoppedBanner: false }),
}));

/** Whether a pushed result ends the question on screen: a finished pairing on this (host) side. The
 *  host's own results carry no check code, a result of this computer pairing as a guest does. A wrong,
 *  used or expired try by yet another computer leaves the first one's question open. Told outright,
 *  there is nothing to work out. */
function endsPairRequest(res: PairResultDto): boolean {
  if (res.requestEnded != null) return res.requestEnded;
  if (res.check) return false;
  if (res.ok) return true;
  switch (res.reason) {
    case "declined":
    case "timedOut":
    case "unreachable":
    case "keychain":
      return true;
    default:
      return false;
  }
}

/** Subscribes to Connect backend push events once at app startup (called from `App.tsx`). */
export function followConnect(): () => void {
  if (!ipc.isTauri()) return () => undefined;
  void useConnect.getState().refresh();
  const stops = [
    listenInEffect(() =>
      ipc.onConnectStatus((status) => {
        useConnect.setState((prev) => ({
          status,
          stoppedBanner: status.sharing ? false : prev.stoppedBanner,
        }));
        void useApp.getState().refreshModelOptions().catch(() => undefined);
      }),
    ),
    listenInEffect(() =>
      ipc.onConnectPairRequest((req) => {
        useConnect.setState({ pairRequest: req });
      }),
    ),
    listenInEffect(() =>
      ipc.onConnectPairResult((res) => {
        useConnect.setState(
          endsPairRequest(res) ? { pairResult: res, pairRequest: null } : { pairResult: res },
        );
        if (res.ok) {
          void useApp.getState().refreshModelOptions().catch(() => undefined);
        }
      }),
    ),
    listenInEffect(() =>
      ipc.onConnectNotice((message) => {
        useConnect.setState({ notice: message });
      }),
    ),
  ];
  return () => {
    for (const stop of stops) stop();
  };
}
