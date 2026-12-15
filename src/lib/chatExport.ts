import { create } from "zustand";
import * as ipc from "./ipc";
import { useToolTitles } from "./toolTitles";
import type { ExportAllReport, ExportFormat, ExportOptions, ExportProgress, ExportWords, FailedChat } from "./types";
import { EXPORT_WORDS, TOOL_NAMES, toolLook } from "./words";
import { toErrorInfo } from "../store/app";
import type { ErrorInfo } from "./types";

/**
 * [0.5.0 C2.2] Builds the `ExportWords` payload sent to Rust with every export: the plain file
 * labels from `EXPORT_WORDS.file` plus plain tool names from `TOOL_NAMES` and MCP server titles.
 */
export function exportWords(): ExportWords {
  const toolNames: Record<string, string> = {};
  for (const name of Object.keys(TOOL_NAMES)) {
    toolNames[name] = toolLook(name).name;
  }
  const mcpTitles = useToolTitles.getState().titles;
  for (const [exposed, title] of Object.entries(mcpTitles)) {
    toolNames[exposed] = toolLook(exposed, title).name;
  }
  return {
    ...EXPORT_WORDS.file,
    toolNames,
  };
}

/** Joins up to five failed chat titles with ", ", appending ", and N more" past five. */
export function failedTitles(failed: readonly FailedChat[]): string {
  const shown = failed.slice(0, 5).map((f) => f.title);
  if (failed.length > 5) {
    shown.push(EXPORT_WORDS.andMore(failed.length - 5));
  }
  return shown.join(", ");
}

interface ExportAllState {
  running: boolean;
  progress: ExportProgress | null;
  report: ExportAllReport | null;
  error: ErrorInfo | null;
  start: (format: ExportFormat, options: ExportOptions, folder: string) => Promise<void>;
  clearError: () => void;
}

/**
 * [0.5.0 C2.2] Module-level store for Export all chats so closing and reopening Settings keeps
 * showing live progress ("Saving chats: 30 of 40") or the finished report.
 */
export const useExportAll = create<ExportAllState>()((set, get) => ({
  running: false,
  progress: null,
  report: null,
  error: null,
  async start(format, options, folder) {
    if (get().running) return;
    set({ running: true, progress: null, report: null, error: null });
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await ipc.onExportProgress((progress) => {
        set({ progress });
      });
    } catch {
      // Event subscription optional in mocked/non-Tauri environments.
    }
    try {
      const report = await ipc.exportAllChats(format, options, exportWords(), folder);
      set({ running: false, progress: null, report, error: null });
    } catch (err) {
      set({ running: false, progress: null, error: toErrorInfo(err) });
    } finally {
      unlisten?.();
    }
  },
  clearError() {
    set({ error: null });
  },
}));
