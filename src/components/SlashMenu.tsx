// [0.6.5 B14/C5] The "/" listbox shown above the message box.
import { useEffect, useRef } from "react";
import { Binary, FolderPlus, GraduationCap, MessageSquareText, Paperclip, Plug, Terminal, Wrench } from "lucide-react";
import type { ComposerActionRow } from "./composerActions";
import { COMPOSER_ACTION_WORDS } from "../lib/words";

export const slashOptionId = (listId: string, index: number) => `${listId}-slash-option-${index}`;
const slashDescId = (listId: string, index: number) => `${listId}-slash-desc-${index}`;

function iconFor(row: ComposerActionRow) {
  switch (row.action.kind) {
    case "attach":
      return <Paperclip size={13} className="shrink-0 text-fg-muted" aria-hidden />;
    case "folder":
      return <FolderPlus size={13} className="shrink-0 text-fg-muted" aria-hidden />;
    case "tools":
      return <Wrench size={13} className="shrink-0 text-fg-muted" aria-hidden />;
    case "instructions":
      return <Terminal size={13} className="shrink-0 text-fg-muted" aria-hidden />;
    case "skill":
      return <GraduationCap size={13} className="shrink-0 text-accent" aria-hidden />;
    case "reverseWorkflow":
      return <Binary size={13} className="shrink-0 text-accent" aria-hidden />;
    case "prompt":
      return <MessageSquareText size={13} className="shrink-0 text-fg-muted" aria-hidden />;
    case "mcp":
      return <Plug size={13} className="shrink-0 text-accent" aria-hidden />;
  }
}

/** Accessible listbox for the composer's "/" actions, skills, saved prompts, and MCP prompts. */
export function SlashMenu(props: {
  id: string;
  rows: readonly ComposerActionRow[];
  active: number;
  onChoose: (row: ComposerActionRow) => void;
  onHover: (index: number) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  // The row the arrow keys reach is shown, also when it is outside the part of the list on screen.
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest" });
  }, [props.active]);
  if (props.rows.length === 0) {
    return (
      <div
        role="status"
        className="menu-up-in absolute right-0 bottom-full left-0 z-20 mb-2 rounded-xl border border-border bg-surface px-3 py-2 text-xs text-fg-muted shadow-float"
      >
        {COMPOSER_ACTION_WORDS.noMatches}
      </div>
    );
  }

  return (
    <ul
      ref={list}
      id={props.id}
      role="listbox"
      // Also on its scrollbar and its headings: the focus stays in the message box, whose losing it
      // closes the list.
      onMouseDown={(e) => e.preventDefault()}
      aria-label={COMPOSER_ACTION_WORDS.slashLabel}
      className="menu-up-in absolute right-0 bottom-full left-0 z-20 mb-2 max-h-64 overflow-y-auto rounded-xl border border-border bg-surface py-1 shadow-float"
    >
      {props.rows.map((row, index) => {
        const showHeader = index === 0 || props.rows[index - 1]?.group !== row.group;
        const selected = index === props.active;
        const descId = row.hint ? slashDescId(props.id, index) : undefined;
        return (
          <li key={row.id} role="presentation">
            {showHeader && (
              <div
                aria-hidden
                className="px-3 pt-1.5 pb-0.5 text-xs font-medium tracking-wide text-fg-muted uppercase"
              >
                {row.group}
              </div>
            )}
            <div
              id={slashOptionId(props.id, index)}
              role="option"
              aria-selected={selected}
              aria-describedby={descId}
              // Only a pointer that moved: rows that scroll under a still one are not chosen.
              onMouseMove={(e) => {
                if (e.movementX !== 0 || e.movementY !== 0) props.onHover(index);
              }}
              onClick={() => props.onChoose(row)}
              className={`flex cursor-pointer items-center gap-2.5 px-3 py-1.5 text-sm ${
                selected ? "bg-bg-muted" : "hover:bg-bg-subtle"
              }`}
            >
              {iconFor(row)}
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="truncate font-medium text-fg">{row.label}</span>
                  {row.badge && (
                    <span className="shrink-0 rounded-full border border-border bg-bg-subtle px-1.5 py-0.5 text-xs text-fg-muted">
                      {row.badge}
                    </span>
                  )}
                </div>
                {row.hint && (
                  <p id={descId} className="truncate text-xs text-fg-muted">
                    {row.hint}
                  </p>
                )}
              </div>
            </div>
          </li>
        );
      })}
    </ul>
  );
}
