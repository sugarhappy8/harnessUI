// [0.5.0 B1.1] In-memory state shared by the chat header's Tools panel and More menu.
import { create } from "zustand";

export interface HeaderState {
  /** The Tools panel of the shown chat is open. */
  toolsOpen: boolean;
  setToolsOpen(open: boolean): void;
  /** Tools switched on in the shown chat, as ToolsPanel last counted them; null until read. */
  toolCount: number | null;
  setToolCount(n: number | null): void;
  /** A ToolsPanel is mounted (a chat is shown). */
  panelMounted: boolean;
  setPanelMounted(mounted: boolean): void;
}

export const useHeader = create<HeaderState>()((set) => ({
  toolsOpen: false,
  setToolsOpen: (toolsOpen) => set({ toolsOpen }),
  toolCount: null,
  setToolCount: (toolCount) => set({ toolCount }),
  panelMounted: false,
  setPanelMounted: (panelMounted) => set({ panelMounted }),
}));

/** Opens the shown chat's Tools panel; does nothing while no panel is mounted. */
export function openToolsPanel(): void {
  const s = useHeader.getState();
  if (s.panelMounted) s.setToolsOpen(true);
}
