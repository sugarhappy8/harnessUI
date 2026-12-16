// [0.6.5 C5.3c] Preview panel above the message box for an MCP prompt or resource before attaching.
import { AlertTriangle, Plug, X } from "lucide-react";
import { SAVED_PROMPT_WORDS } from "../lib/words";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";

export interface McpPreviewItem {
  previewId: string;
  server: string;
  kind: "prompt" | "resource";
  name: string;
  text: string;
  truncated: boolean;
}

/** Shows the exact outside text fetched from an MCP server so the user can inspect before attaching. */
export function McpPreviewPanel(props: {
  item: McpPreviewItem;
  onAttach: () => void;
  onCancel: () => void;
}) {
  return (
    <section
      aria-label={SAVED_PROMPT_WORDS.mcpFromOutside(props.item.server)}
      data-mcp-preview
      className="mb-2 rounded-xl border border-warning/40 bg-surface p-3 shadow-soft"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-1.5 text-xs font-medium text-warning">
            <Plug size={12} className="shrink-0" aria-hidden />
            <span>{SAVED_PROMPT_WORDS.mcpFromOutside(props.item.server)}</span>
          </div>
          <p className="truncate text-sm font-medium text-fg">{props.item.name}</p>
        </div>
        <button
          type="button"
          aria-label={SAVED_PROMPT_WORDS.cancel}
          onClick={props.onCancel}
          className={`rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
        >
          <X size={14} aria-hidden />
        </button>
      </div>
      <pre className="mt-2 max-h-48 overflow-auto rounded-lg border border-border bg-bg p-2.5 font-mono text-xs whitespace-pre-wrap break-words text-fg">
        {props.item.text}
      </pre>
      <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0 space-y-0.5 text-xs text-fg-muted">
          <p>{SAVED_PROMPT_WORDS.mcpPreviewNote}</p>
          {props.item.truncated && (
            <p className="flex items-center gap-1 text-warning">
              <AlertTriangle size={12} className="shrink-0" aria-hidden />
              <span>{SAVED_PROMPT_WORDS.mcpTruncated}</span>
            </p>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <button type="button" onClick={props.onCancel} className={SECONDARY_BUTTON}>
            {SAVED_PROMPT_WORDS.cancel}
          </button>
          <button type="button" onClick={props.onAttach} className={PRIMARY_BUTTON}>
            {SAVED_PROMPT_WORDS.mcpAttach}
          </button>
        </div>
      </div>
    </section>
  );
}
