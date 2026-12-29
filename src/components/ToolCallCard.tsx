import { useEffect, useId, useState } from "react";
import { getToolOutput, isTauri, minimizeMainWindow, toolOutputForCall, type SavedToolOutput } from "../lib/ipc";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { useApp } from "../store/app";
import { TOOL_CARD_EXTRAS } from "./toolcards";
import { calledTool } from "./CalledTool";
import { CopyMark, useCopied } from "./light/Copied";
import { DoneMark, FailedMark, useJustHappened } from "./light/Marks";
import { Reveal } from "./light/Reveal";
import { TOOL_ICONS } from "./toolIcons";
import { useToolTitles } from "../lib/toolTitles";
import { COMMAND_WORDS, TOOL_CARD, toolLook } from "../lib/words";
import { CARD_BUTTON } from "./studio/styles";
import { stoppedByUser } from "./TerminalCard";
import { FOCUS_RING } from "./ui/styles";
import {
  Ban,
  ChevronRight,
  FileText,
  Hand,
  Loader2,
} from "lucide-react";

/** How much of a result is shown before "Show all". */
const RESULT_PREVIEW_CHARS = 4000;

/** [0.3.0 C3] A block of plain text on the card (arguments, a result, a saved output): Studio's
 *  inset frame, scrolled inside itself. */
const PRE = "overflow-auto rounded-lg border border-border bg-bg-subtle p-2.5 font-mono text-xs whitespace-pre-wrap break-all";

/** [WW2 R2-21] A block that scrolls is a named region the keyboard can reach (`tabIndex` 0):
 *  WebKit, which Tauri uses on macOS and Linux, does not let it reach a box that scrolls. */
const SCROLLS = `${PRE} ${FOCUS_RING}`;

/** A label above a block. */
const LABEL = "mb-1 text-meta";

export interface ToolCallView {
  callId: string;
  name: string;
  arguments: Record<string, unknown>;
  recovered: boolean;
  /** running, ok, error, denied, cancelled, refused, ... */
  status: string;
  text: string;
  decision?: string | null;
  durationMs?: number | null;
  progress?: string;
}

function argSummary(args: Record<string, unknown>): string {
  const first = ["path", "command", "query", "url", "name", "folder", "repo", "task"].find(
    (k) => typeof args[k] === "string",
  );
  if (first) return String(args[first]);
  const s = JSON.stringify(args);
  return s.length > 80 ? `${s.slice(0, 80)}…` : s;
}

/** What happens while the card is on screen draws itself once; an old card's mark is just there. */
function StatusIcon(props: { status: string }) {
  const done = useJustHappened(props.status === "ok");
  const failed = useJustHappened(props.status === "error");
  switch (props.status) {
    case "running":
      return <Loader2 size={14} className="shrink-0 animate-spin text-fg-muted" aria-label="Running" />;
    case "waiting":
      return <Hand size={14} className="shrink-0 text-warning" aria-label="Waiting for your answer" />;
    case "ok":
      return (
        <span role="img" aria-label="Done" className="inline-flex shrink-0">
          <DoneMark draw={done} />
        </span>
      );
    case "denied":
    case "cancelled":
    case "refused":
    case "stopped":
      return <Ban size={14} className="shrink-0 text-fg-muted" aria-label={props.status} />;
    default:
      return (
        <span role="img" aria-label="Failed" className="inline-flex shrink-0">
          <FailedMark draw={failed} />
        </span>
      );
  }
}

const STATUS_TEXT: Record<string, string> = {
  running: "Running",
  waiting: "Waiting for you",
  ok: "Done",
  error: "Failed",
  denied: "Denied",
  cancelled: "Cancelled",
  refused: "Not allowed",
  stopped: COMMAND_WORDS.stoppedByYou,
};

/** [0.6.5 B7.3] Status word colour matching StatusIcon (green ok, amber waiting, red error, muted otherwise). */
const STATUS_TONE: Record<string, string> = {
  running: "text-fg-muted",
  waiting: "text-warning",
  ok: "text-success",
  denied: "text-fg-muted",
  cancelled: "text-fg-muted",
  refused: "text-fg-muted",
  stopped: "text-fg-muted",
};

/**
 * Whether a result ends like one the app shortened (src-tauri/src/outputs.rs,
 * `shortened_line`). Anyone can write such a line (a file's last line, a server's
 * result), so this only decides whether to ask the app; which output, if any, comes from
 * the app's own record of the call.
 */
export function looksShortened(text: string): boolean {
  const lines = text.trimEnd().split("\n");
  return (lines[lines.length - 1] ?? "").startsWith("[Shortened: ");
}

/** The output the app saved for this call of the chat on screen, or null. */
function useSavedOutput(callId: string, text: string, finished: boolean): number | null {
  const chatId = useApp((s) => s.activeChatId);
  const ask = finished && chatId !== null && callId !== "" && looksShortened(text);
  const [found, setFound] = useState<{ key: string; id: number | null } | null>(null);
  const key = `${chatId}:${callId}`;
  useEffect(() => {
    if (!ask || chatId === null) return;
    let live = true;
    toolOutputForCall(chatId, callId).then(
      (id) => live && setFound({ key, id }),
      () => live && setFound({ key, id: null }),
    );
    return () => {
      live = false;
    };
  }, [ask, chatId, callId, key]);
  return ask && found?.key === key ? found.id : null;
}

type FullOutputState =
  | { kind: "closed" }
  | { kind: "loading" }
  | { kind: "shown"; output: SavedToolOutput }
  | { kind: "failed" };

/**
 * "Full output": the whole text of a shortened result, saved by the app, shown in the card
 * as plain text. Only the chat on screen's own outputs can be opened.
 */
function FullOutput(props: { id: number }) {
  const chatId = useApp((s) => s.activeChatId);
  const [state, setState] = useState<FullOutputState>({ kind: "closed" });
  const [copiedNow, flashCopied] = useCopied();
  const copied = copiedNow !== null;

  async function open() {
    if (chatId === null) return;
    setState({ kind: "loading" });
    try {
      setState({ kind: "shown", output: await getToolOutput(chatId, props.id) });
    } catch {
      setState({ kind: "failed" });
    }
  }

  async function copy(text: string) {
    try {
      if (isTauri()) await writeText(text);
      else await navigator.clipboard.writeText(text);
      flashCopied("output");
    } catch {
      flashCopied(null);
    }
  }

  const button = CARD_BUTTON;
  if (state.kind === "shown") {
    const o = state.output;
    return (
      <div className="space-y-1.5">
        <div className="flex items-center gap-2 text-meta">
          <span className="min-w-0 flex-1 truncate">
            Output #{o.id} · {o.lines.toLocaleString()} lines
          </span>
          <button type="button" className={`inline-flex items-center gap-1.5 ${button}`} onClick={() => void copy(o.text)}>
            <CopyMark copied={copied} size={13} />
            {copied ? "Copied" : "Copy output"}
          </button>
          <button type="button" className={button} onClick={() => setState({ kind: "closed" })}>
            Hide
          </button>
        </div>
        <pre
          role="region"
          tabIndex={0}
          aria-label={`Output #${o.id}`}
          className={`max-h-96 ${SCROLLS}`}
        >
          {o.text}
        </pre>
      </div>
    );
  }
  return (
    <div className="flex items-center gap-2">
      <button
        type="button"
        className={`flex items-center gap-1.5 ${button}`}
        disabled={chatId === null || state.kind === "loading"}
        onClick={() => void open()}
      >
        <FileText size={13} aria-hidden />
        {state.kind === "loading" ? "Opening…" : "Full output"}
      </button>
      {state.kind === "failed" && (
        <span className="text-meta">
          The full output could not be opened. A chat keeps only its 200 newest saved outputs.
        </span>
      )}
    </div>
  );
}

/** The tool that hands a task to a helper (src-tauri/src/subagent.rs). */
const SUBAGENT_TOOL = "run_subagent";

/** The last line of a helper's progress that says something. */
function lastLine(progress: string): string {
  const lines = progress.split("\n").filter((l) => l.trim() !== "");
  return lines[lines.length - 1] ?? "";
}

/**
 * One tool call with its result. Arguments and results come from the model and from
 * tools, so they are shown as plain text only.
 *
 * A helper's card shows what the helper is doing right now under its header while it
 * works, without being opened: its tool calls, one line each, and its answer as it is
 * written. Opened, it shows all of that; when the helper is done, its answer.
 */
export function ToolCallCard(props: { call: ToolCallView }) {
  const c = props.call;
  const chatId = useApp((s) => s.activeChatId);
  const [open, setOpen] = useState(false);
  const [all, setAll] = useState(false);
  // Only a call that begins while it is watched comes in; the same card, drawn again as the reply
  // is stored, or an old one, is just there.
  const [begins] = useState(c.status === "running" || c.status === "waiting");
  // The labels above the opened card's blocks name them (WW2 R2-21).
  const ids = useId();
  const result = c.text || c.progress || "";
  const shown = all ? result : result.slice(0, RESULT_PREVIEW_CHARS);
  // The name is the model's: only a card of its own, never something every object has.
  const extra = Object.hasOwn(TOOL_CARD_EXTRAS, c.name) ? (TOOL_CARD_EXTRAS[c.name]?.(c) ?? null) : null;
  const savedId = useSavedOutput(c.callId, c.text, c.status !== "running" && c.status !== "waiting");
  const helperNow =
    c.name === SUBAGENT_TOOL && (c.status === "running" || c.status === "waiting") ? lastLine(c.progress ?? "") : "";
  // [0.4.0 A2] The card's plain name and icon. A `call_tool` call stands for the tool it names.
  // The raw name stays as a detail: the tooltip, and a line in the opened card.
  const rawName = calledTool(c)?.name ?? c.name;
  const title = useToolTitles((s) => (Object.hasOwn(s.titles, rawName) ? s.titles[rawName] : undefined));
  const look = toolLook(rawName, title);
  // [0.4.0 A6] A command the person ended reads "Stopped by you", not "Failed".
  const status = stoppedByUser(c) ? "stopped" : c.status;
  const Icon = TOOL_ICONS[look.kind];
  // A failed card says why in one line without being opened. Denied and cancelled are the
  // person's own doing; opened, the card shows the whole result.
  const why = !stoppedByUser(c) && (c.status === "error" || c.status === "refused") && !open ? TOOL_CARD.failureReason(c.text) : null;
  // [0.3.0 C3] Whether anything shows under the header: the header's own corners follow.
  const below = (helperNow !== "" && !open) || why !== null || extra !== null || savedId !== null || open;
  return (
    // [0.6.5 B7.2] Lighter card: hairline border, no shadow, bare icon.
    <div className={`${begins ? "enter " : ""}overflow-hidden rounded-xl border border-border/70 bg-surface text-sm`}>
      <button
        type="button"
        className={`flex w-full items-center gap-2.5 px-4 py-2.5 text-left hover:bg-bg-muted/60 focus-visible:ring-inset ${below ? "rounded-t-xl" : "rounded-xl"} ${FOCUS_RING}`}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <ChevronRight size={14} className={`shrink-0 text-fg-muted transition-transform duration-200 ${open ? "rotate-90" : ""}`} aria-hidden />
        <Icon size={15} className="shrink-0 text-fg-muted" aria-hidden />
        {/* WW2 R2-25: a name of one long word is cut short, so the status always shows. */}
        <span
          className="min-w-0 truncate font-medium"
          title={look.name === rawName ? rawName : `${look.name} (${rawName})`} // title: shows the whole cut-off name
        >
          {look.name}
        </span>
        <span className="min-w-0 flex-1 truncate font-mono text-xs text-fg-muted">{argSummary(c.arguments)}</span>
        <StatusIcon status={status} />
        <span className={`shrink-0 text-xs whitespace-nowrap ${STATUS_TONE[status] ?? "text-danger"}`}>
          {STATUS_TEXT[status] ?? status}
        </span>
      </button>
      {helperNow && !open && (
        // Under the tool's name: past the chevron (14) + gap (10) + icon (15) + gap (10) + padding (16) = 4.0625rem.
        <p className="-mt-1 truncate pr-4 pb-2.5 pl-[4.0625rem] font-mono text-xs text-fg-muted" aria-live="off">
          {helperNow}
        </p>
      )}
      {why !== null && (
        <p
          className={`-mt-1 truncate pr-4 pb-2.5 pl-[4.0625rem] text-xs ${c.status === "error" ? "text-danger" : "text-fg-muted"}`}
        >
          {why}
        </p>
      )}
      {extra && <div className="border-t border-border px-4 py-3">{extra}</div>}
      {savedId !== null && (
        <div className="border-t border-border px-4 py-3">
          <FullOutput key={savedId} id={savedId} />
        </div>
      )}
      <Reveal open={open}>
        <div className="space-y-3 border-t border-border px-4 py-3">
          {c.recovered && (
            <p className="text-xs text-warning">This call was recovered from the model&apos;s text.</p>
          )}
          {look.name !== rawName && (
            <p className="text-meta">
              {TOOL_CARD.rawName}: <span className="font-mono">{rawName}</span>
            </p>
          )}
          <div>
            <div id={`${ids}-arguments`} className={LABEL}>
              Arguments
            </div>
            <pre role="region" tabIndex={0} aria-labelledby={`${ids}-arguments`} className={`max-h-60 ${SCROLLS}`}>
              {JSON.stringify(c.arguments, null, 2)}
            </pre>
          </div>
          {result && (
            <div>
              <div id={`${ids}-result`} className={LABEL}>
                {c.status === "running" ? "Output so far" : "Result"}
              </div>
              <pre role="region" tabIndex={0} aria-labelledby={`${ids}-result`} className={`max-h-96 ${SCROLLS}`}>
                {shown}
              </pre>
              {result.length > RESULT_PREVIEW_CHARS && !all && (
                <button type="button" className={`mt-2 ${CARD_BUTTON}`} onClick={() => setAll(true)}>
                  Show all ({result.length.toLocaleString()} characters)
                </button>
              )}
            </div>
          )}
          {/* harnessUI minimises itself before computer input (0.0.7); this is for a window
              the user brought back while the agent works. */}
          {c.name.startsWith("computer_") && result.includes("this app's own window") && (
            <button
              type="button"
              onClick={() => void minimizeMainWindow(chatId)}
              className={CARD_BUTTON}
            >
              Minimise this window while the agent works
            </button>
          )}
          <div className="flex gap-3 text-meta empty:hidden">
            {c.decision && <span>{c.decision}</span>}
            {c.durationMs != null && <span>{(c.durationMs / 1000).toFixed(1)} s</span>}
          </div>
        </div>
      </Reveal>
    </div>
  );
}
