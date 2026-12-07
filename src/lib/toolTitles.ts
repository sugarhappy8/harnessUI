import { create } from "zustand";
import * as ipc from "./ipc";

/**
 * [0.4.0 A2] The titles MCP servers gave their tools, by the tool's exposed name (`server__tool`),
 * for the tool cards. A title is the server's text: shown as plain text, never trusted for
 * anything else. Read it with `Object.hasOwn`: the names are the model's.
 */
interface ToolTitles {
  titles: Record<string, string>;
  /** Asks the app for the titles again. One request at a time; a failed one keeps what is known. */
  refresh: () => Promise<void>;
}

let inFlight: Promise<void> | null = null;

export const useToolTitles = create<ToolTitles>()((set) => ({
  titles: {},
  refresh: () => {
    if (inFlight) return inFlight;
    const run = async () => {
      try {
        const list = await ipc.listToolTitles();
        const titles: Record<string, string> = {};
        for (const t of list) titles[t.exposed] = t.title;
        set({ titles });
      } catch {
        // The card falls back to the raw name.
      }
    };
    // Cleared from a handler attached after the assignment, so a call that fails at once cannot
    // leave a settled promise stuck in `inFlight`.
    inFlight = run().finally(() => {
      inFlight = null;
    });
    return inFlight;
  },
}));

/** Fire and forget: refreshes the titles, never throws (even where `ipc` is mocked without it). */
export function refreshToolTitles(): void {
  void useToolTitles.getState().refresh();
}
