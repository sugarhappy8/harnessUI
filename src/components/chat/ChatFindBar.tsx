import type { RefObject } from "react";
import { ChevronDown, ChevronUp, Search, X } from "lucide-react";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";

const BAR_BUTTON = `inline-flex size-7 shrink-0 items-center justify-center rounded-lg text-fg-muted transition-colors hover:bg-bg-muted hover:text-fg disabled:opacity-35 disabled:pointer-events-none ${FOCUS_RING}`;

export function ChatFindBar({
  open,
  query,
  matchCount,
  activeIndex,
  inputRef,
  onQueryChange,
  onStep,
  onClose,
}: {
  open: boolean;
  query: string;
  matchCount: number;
  activeIndex: number;
  inputRef: RefObject<HTMLInputElement | null>;
  onQueryChange: (q: string) => void;
  onStep: (delta: 1 | -1) => void;
  onClose: () => void;
}) {
  if (!open) return null;
  const hasQuery = query.trim().length > 0;
  const countText = hasQuery
    ? matchCount > 0
      ? `${activeIndex + 1} of ${matchCount}`
      : "No matches"
    : "";

  return (
    <div
      role="search"
      aria-label="Find in this chat"
      data-chat-find-bar
      className="enter absolute top-2.5 right-4 z-20 flex max-w-[calc(100%-2rem)] items-center gap-1 rounded-xl border border-border bg-surface/95 px-2.5 py-1.5 shadow-pop backdrop-blur-sm"
    >
      <Search size={14} aria-hidden className="shrink-0 text-fg-muted" />
      <input
        ref={inputRef}
        type="search"
        value={query}
        onChange={(e) => onQueryChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            onStep(e.shiftKey ? -1 : 1);
          } else if (e.key === "Escape") {
            // Prevent window-level Escape from stopping an active chat reply.
            e.preventDefault();
            e.stopPropagation();
            onClose();
          }
        }}
        placeholder="Find in this chat…"
        aria-label="Find in this chat"
        className="w-44 min-w-0 bg-transparent text-sm text-fg placeholder:text-fg-muted focus:outline-none sm:w-56"
      />
      <span
        data-find-count
        aria-live="polite"
        className="min-w-14 shrink-0 text-right text-xs text-fg-muted tabular-nums"
      >
        {countText}
      </span>
      <Tip content="Previous match (Shift+Enter)">
        <button
          type="button"
          aria-label="Previous match"
          disabled={matchCount === 0}
          onClick={() => onStep(-1)}
          className={BAR_BUTTON}
        >
          <ChevronUp size={14} aria-hidden />
        </button>
      </Tip>
      <Tip content="Next match (Enter)">
        <button
          type="button"
          aria-label="Next match"
          disabled={matchCount === 0}
          onClick={() => onStep(1)}
          className={BAR_BUTTON}
        >
          <ChevronDown size={14} aria-hidden />
        </button>
      </Tip>
      <Tip content="Close find (Esc)">
        <button
          type="button"
          aria-label="Close find"
          onClick={onClose}
          className={BAR_BUTTON}
        >
          <X size={14} aria-hidden />
        </button>
      </Tip>
    </div>
  );
}
