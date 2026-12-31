// Self-contained presentation subcomponents extracted from ChatView.tsx.
import { memo, useDeferredValue, useState } from "react";
import { ChevronRight } from "lucide-react";
import { formatCount } from "../../lib/format";
import { modelRefName } from "../../lib/modelName";
import type { MessageDto, ModelOption } from "../../lib/types";
import { aboutWords, CHAT_WORDS } from "../../lib/words";
import { useApp } from "../../store/app";
import { BrandMark } from "../Brand";
import { visiblePath } from "../FolderChip";
import { Reveal } from "../light/Reveal";
import { Markdown } from "../Markdown";
import { ReplyChangesRow } from "../ReplyChanges";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";

/** [0.3.0 C2] The name of the model that wrote a reply: as the chat's list names it, else (a
 *  model the list no longer holds) its file's name, or its id on an endpoint. Null when the reply
 *  does not say which model wrote it, and [0.3.0 P1] when its reference has a shape the app does
 *  not know or is broken: the line then shows the mark alone, never the raw reference. */
export function replyModelName(modelRef: string | null, options: ModelOption[]): string | null {
  if (!modelRef) return null;
  const listed = options.find((o) => o.ref === modelRef);
  if (listed) return modelRefName(modelRef, options)?.text ?? listed.label;
  if (modelRef.startsWith("local:")) return modelRef.slice(6).split(/[\\/]/).pop() || null;
  // "remote:<endpoint>:<the model's id there>".
  return /^remote:\d+:(.+)$/.exec(modelRef)?.[1] ?? null;
}

/** [0.3.0 C2] The small line above a reply: the app's mark (and its name, out of sight, for a
 *  screen reader) and, when the stored reply says which model wrote it, that model's name. */
export const ReplyAuthor = memo(function ReplyAuthor(props: { modelRef: string | null; live?: boolean }) {
  const options = useApp((s) => s.modelOptions);
  const name = replyModelName(props.modelRef, options);
  // The file name, as the tooltip, when a catalog name is shown instead.
  const fileTitle = modelRefName(props.modelRef, options)?.title ?? null;
  return (
    <div data-reply-author role="heading" aria-level={2} className="flex min-w-0 items-center gap-2">
      <BrandMark size={20} live={props.live} />
      {/* [WW2 R2-23] Who wrote it, for a screen reader: the mark above is not read. */}
      <span className="sr-only">{name !== null ? `${CHAT_WORDS.app}, ` : CHAT_WORDS.app}</span>
      {name !== null && (
        <bdi
          dir="ltr"
          className="truncate text-meta"
          title={visiblePath(fileTitle ?? name)} // title: shows the whole cut-off name
        >
          {visiblePath(name)}
        </bdi>
      )}
    </div>
  );
});

/** [0.4.0 B1] The row under the last step of a reply that changed files: the reply is the run of
 *  assistant messages `steps` ends with, and its first message holds what it changed. */
export function ReplyChangesUnder(props: { chatId: number; steps: MessageDto[]; busy: boolean }) {
  let first = props.steps.length - 1;
  while (first > 0 && props.steps[first - 1]?.role === "assistant") first -= 1;
  const reply = props.steps.slice(first);
  const head = reply[0];
  if (!head?.changes || (head.changes.files.length === 0 && head.changes.others.length === 0)) return null;
  return (
    <ReplyChangesRow
      chatId={props.chatId}
      firstMessageId={head.id}
      changes={head.changes}
      ranCommands={reply.some((m) => m.toolCalls.some((c) => c.name === "run_command"))}
      busy={props.busy}
    />
  );
}

/** The reply being written. Text arrives many times a second; when rendering it cannot
 *  keep up (a long answer with code), React shows the latest it has finished instead of
 *  holding up typing and scrolling. */
export function LiveReply(props: { text: string }) {
  const text = useDeferredValue(props.text);
  return (
    // The caret stands after the last word (`.chat-live` in styles.css): it takes no line and no
    // width of its own, so nothing moves when it goes.
    <div data-live-caret={text ? "" : undefined} className={text ? "chat-text chat-live" : "chat-text"}>
      <Markdown text={text} />
    </div>
  );
}

/** [1.1.0 V7] The model's reasoning, folded: a quiet card that opens. A stored reply's thinking
 *  (MessageItem.tsx) and a Compare answer's (CompareAnswers.tsx) are this, so they look alike. The
 *  label is all the card adds to the reasoning's own words. */
export function ThinkingFold(props: { label: string; text: string }) {
  return (
    <details className="niche group/thinking mb-2 rounded-lg text-sm">
      <summary
        className={`flex cursor-pointer list-none items-center gap-1.5 rounded-xl px-3 py-1.5 text-fg-muted select-none hover:text-fg [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}
      >
        <ChevronRight size={14} className="shrink-0 transition-transform group-open/thinking:rotate-90" aria-hidden />
        {props.label}
      </summary>
      <div className="border-t border-border px-3 py-2 wrap-anywhere whitespace-pre-wrap text-fg-muted">{props.text}</div>
    </details>
  );
}

/** [0.0.5 memory] The meter's title: how much of what the model can remember the last
 *  request used, in tokens and in words. */
export function contextMeterTitle(used: number, nCtx: number | null): string {
  const n = (x: number) => x.toLocaleString("en-US");
  if (!nCtx) {
    const words = aboutWords(used);
    return `How much it can remember: ${n(used)} tokens used` + (words > 0 ? ` (about ${n(words)} words)` : "");
  }
  // [0.0.6] Under about 130 tokens the words round down to 0: say "fewer than 100" instead.
  const usedWords = aboutWords(used);
  const words = usedWords > 0 ? `about ${n(usedWords)} of ${n(aboutWords(nCtx))}` : `fewer than 100 of about ${n(aboutWords(nCtx))}`;
  return `How much it can remember: ${n(used)} of ${n(nCtx)} tokens used (${words} words)`;
}

/** How much of the context window the last request filled. */
export function ContextMeter(props: { used: number; nCtx: number | null }) {
  if (!props.nCtx) {
    const tip = contextMeterTitle(props.used, null);
    return (
      <Tip content={tip}>
        <span
          data-context-meter
          tabIndex={0}
          aria-label={tip}
          className={`shrink-0 rounded-sm text-xs whitespace-nowrap text-fg-muted tabular-nums ${FOCUS_RING}`}
        >
          {props.used.toLocaleString()} tokens
        </span>
      </Tip>
    );
  }
  const pct = Math.min(100, Math.round((props.used / props.nCtx) * 100));
  const tone = pct >= 90 ? "bg-danger" : pct >= 75 ? "bg-warning" : "bg-(--wave)";
  const tip = contextMeterTitle(props.used, props.nCtx);
  return (
    <Tip content={tip}>
      <span
        data-context-meter
        tabIndex={0}
        aria-label={tip}
        className={`flex shrink-0 items-center gap-2 rounded-sm text-xs whitespace-nowrap text-fg-muted tabular-nums ${FOCUS_RING}`}
      >
        <span className="block h-1.5 w-12 overflow-hidden rounded-full bg-bg-muted @max-[62rem]/header:w-8" aria-hidden>
          <span
            className={"block h-full origin-left rounded-full transition-transform duration-500 " + tone}
            style={{ transform: `scaleX(${pct / 100})` }}
          />
        </span>
        {/* [0.0.6 header-layout] By the header's width: every number from 92rem (a window from
            about 1,730 pixels), the share in a middle header, the bar alone in the narrowest. The
            tooltip always has them all, in tokens and words. */}
        <span className="hidden @min-[92rem]:inline" data-meter="full">
          {formatCount(props.used)} / {formatCount(props.nCtx)} tokens ({pct}%)
        </span>
        <span className="hidden @md:inline @min-[92rem]:hidden" data-meter="short">
          {pct}%
        </span>
      </span>
    </Tip>
  );
}

/** [0.0.5 memory] Where the summary's line goes: under the last shown message it stands
 *  for (ids grow along a branch, so every message up to `lastMessageId` is covered; a tool
 *  result's card is drawn in the row of the message that called it). */
export function summaryDividerAfter(messages: MessageDto[], lastMessageId: number): number | null {
  let after: number | null = null;
  for (const m of messages) if (m.id <= lastMessageId) after = m.id;
  return after;
}

/** [0.0.5 memory] The lasting line under the last message the summary stands for. The
 *  summary is model output: it is shown as plain text, never as markup. */
export function SummaryDivider(props: { text: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="space-y-2 pt-2" data-summary-divider>
      <div className="flex items-center gap-2 text-meta">
        <span className="h-px flex-1 bg-border" aria-hidden />
        <span>
          Above this line, the model sees a summary instead of the messages.{" "}
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            className="underline underline-offset-2 hover:text-fg"
          >
            {open ? "Hide summary" : "Show summary"}
          </button>
        </span>
        <span className="h-px flex-1 bg-border" aria-hidden />
      </div>
      <Reveal open={open}>
        <div
          className="slab rounded-xl px-3 py-2 text-sm whitespace-pre-wrap break-words text-fg-muted"
          aria-label="Summary of earlier messages"
          data-summary-text
        >
          {props.text}
        </div>
      </Reveal>
    </div>
  );
}
