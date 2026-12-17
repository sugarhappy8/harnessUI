import { create } from "zustand";
import * as ipc from "../lib/ipc";
import type { TerminalConfinementStatus } from "../lib/types";

interface TerminalConfinementState {
  available: boolean;
  unconfined: boolean;
  loaded: boolean;
  load: () => Promise<void>;
  setUnconfined: (on: boolean) => Promise<TerminalConfinementStatus>;
  apply: (status: TerminalConfinementStatus) => void;
}

/**
 * [0.6.5 E3.6] Global terminal confinement state shared between Settings → Permissions and
 * every chat header's Unconfined badge. Read once at start and updated when toggled.
 */
export const useTerminalConfinement = create<TerminalConfinementState>((set) => ({
  available: false,
  unconfined: false,
  loaded: false,

  async load() {
    try {
      const fn = ipc.getTerminalConfinement;
      if (typeof fn !== "function") return;
      const status = await fn();
      set({ available: status.available, unconfined: status.unconfined, loaded: true });
    } catch {
      // Partial test mocks or unavailable backend leave default safe state.
    }
  },

  async setUnconfined(on) {
    const status = await ipc.setTerminalUnconfined(on);
    set({ available: status.available, unconfined: status.unconfined, loaded: true });
    return status;
  },

  apply(status) {
    set({ available: status.available, unconfined: status.unconfined, loaded: true });
  },
}));
