// [0.6.0 C16] Action bar under the artifact source editor when text is selected.
import { useRef, useState, type KeyboardEvent } from "react";
import { DropdownMenu } from "radix-ui";
import { ChevronDown } from "lucide-react";
import { ARTIFACT_EDIT } from "../../lib/words";
import type { TextRange } from "./SourceEditor";
import {
  MAX_LANGUAGE_CHARS,
  MAX_SELECTION_CHARS,
  loadRecentLanguages,
  rememberLanguage,
  selectionEditMessage,
  type SelectionAction,
} from "./selectionEdit";

const BAR_BUTTON =
  "rounded-lg border border-border bg-surface px-2.5 py-1 text-xs font-medium hover:border-border-strong hover:bg-bg-muted disabled:opacity-50";

/** Enter that accepts an input method's word, not one that sends. In WebKit the composition has
 *  ended by then, and only the key's code (229) tells. */
const accepting = (e: KeyboardEvent) => e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229;

export function SelectionBar(props: {
  artifact: { id: number; title: string };
  source: string;
  selection: TextRange | null;
  unsaved: boolean;
  noTools: boolean;
  busy: boolean;
  onSend: (message: string) => void;
}) {
  const { artifact, source, selection, unsaved, noTools, busy, onSend } = props;
  const [customOpen, setCustomOpen] = useState(false);
  const [customText, setCustomText] = useState("");
  const [translateOpen, setTranslateOpen] = useState(false);
  const [languageText, setLanguageText] = useState("");
  const [recentLanguages, setRecentLanguages] = useState<string[]>(() => loadRecentLanguages());
  const languageMenu = useRef<HTMLDivElement>(null);
  const languageField = useRef<HTMLInputElement>(null);
  /** The languages used before, as the arrow keys reach them. */
  const languageRows = () =>
    Array.from(languageMenu.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);

  if (!selection || selection.end <= selection.start) return null;

  const length = selection.end - selection.start;
  if (length > MAX_SELECTION_CHARS) {
    return (
      <div
        role="region"
        aria-label={ARTIFACT_EDIT.barLabel}
        data-selection-bar
        className="flex shrink-0 flex-wrap items-center gap-2 border-t border-border bg-surface/60 px-3 py-2 text-xs text-fg-muted"
      >
        <span>{ARTIFACT_EDIT.tooLong}</span>
      </div>
    );
  }

  const disabledReason = unsaved
    ? ARTIFACT_EDIT.unsaved
    : noTools
      ? ARTIFACT_EDIT.noTools
      : busy
        ? ARTIFACT_EDIT.busy
        : null;
  const disabled = disabledReason !== null;

  const dispatch = (action: SelectionAction) => {
    if (disabled) return;
    onSend(selectionEditMessage(artifact, source, selection, action));
    setCustomOpen(false);
    setCustomText("");
    setTranslateOpen(false);
    setLanguageText("");
  };

  const sendTranslate = (raw: string) => {
    const clean = raw.trim().slice(0, MAX_LANGUAGE_CHARS);
    if (!clean || disabled) return;
    setRecentLanguages(rememberLanguage(clean));
    dispatch({ kind: "translate", language: clean });
  };

  const sendCustom = () => {
    const clean = customText.trim();
    if (!clean || disabled) return;
    dispatch({ kind: "custom", instruction: clean });
  };

  return (
    <div
      role="region"
      aria-label={ARTIFACT_EDIT.barLabel}
      data-selection-bar
      className="flex shrink-0 flex-col gap-2 border-t border-border bg-surface/60 px-3 py-2 text-xs"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          disabled={disabled}
          className={BAR_BUTTON}
          onClick={() => setCustomOpen((o) => !o)}
        >
          {ARTIFACT_EDIT.changeThis}
        </button>
        <button
          type="button"
          disabled={disabled}
          className={BAR_BUTTON}
          onClick={() => dispatch({ kind: "shorter" })}
        >
          {ARTIFACT_EDIT.shorter}
        </button>
        <button
          type="button"
          disabled={disabled}
          className={BAR_BUTTON}
          onClick={() => dispatch({ kind: "simpler" })}
        >
          {ARTIFACT_EDIT.simpler}
        </button>
        <button
          type="button"
          disabled={disabled}
          className={BAR_BUTTON}
          onClick={() => dispatch({ kind: "fixMistakes" })}
        >
          {ARTIFACT_EDIT.fixMistakes}
        </button>
        <DropdownMenu.Root
          open={translateOpen && !disabled}
          onOpenChange={(open) => {
            if (open) setRecentLanguages(loadRecentLanguages());
            setTranslateOpen(open);
          }}
        >
          <DropdownMenu.Trigger asChild>
            <button
              type="button"
              disabled={disabled}
              className={`${BAR_BUTTON} inline-flex items-center gap-1`}
            >
              <span>{ARTIFACT_EDIT.translateTo}</span>
              <ChevronDown size={12} aria-hidden className="text-fg-muted" />
            </button>
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content
              ref={languageMenu}
              onKeyDown={(e) => {
                // The menu takes Tab and its arrow keys know only the languages, so the field gets
                // the focus here: Tab, or Down from the last language.
                const fromMenu = e.target === e.currentTarget || languageRows().includes(e.target as HTMLElement);
                if (!fromMenu) return;
                if ((e.key === "Tab" && !e.shiftKey) || (e.key === "ArrowDown" && e.target === languageRows().at(-1))) {
                  e.preventDefault();
                  languageField.current?.focus();
                }
              }}
              align="start"
              sideOffset={4}
              className="z-50 w-56 max-w-[92vw] rounded-xl border border-border bg-surface p-1.5 text-xs shadow-pop"
            >
              {recentLanguages.map((lang) => (
                <DropdownMenu.Item
                  key={lang}
                  className="flex cursor-default items-center rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
                  onSelect={() => sendTranslate(lang)}
                >
                  <span className="truncate">{lang}</span>
                </DropdownMenu.Item>
              ))}
              {recentLanguages.length > 0 && <DropdownMenu.Separator className="my-1 h-px bg-border" />}
              <div
                className="flex items-center gap-1 p-1"
                onKeyDown={(e) => {
                  // Prevent Radix typeahead from hijacking typing in the free-text field.
                  if (e.key !== "Escape") e.stopPropagation();
                }}
              >
                <input
                  ref={languageField}
                  type="text"
                  // With no language to choose, the menu has nothing else that takes the focus.
                  autoFocus={recentLanguages.length === 0}
                  value={languageText}
                  maxLength={MAX_LANGUAGE_CHARS}
                  placeholder={ARTIFACT_EDIT.translatePlaceholder}
                  aria-label={ARTIFACT_EDIT.translatePlaceholder}
                  onChange={(e) => setLanguageText(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "ArrowUp" && recentLanguages.length > 0) {
                      e.preventDefault();
                      languageRows().at(-1)?.focus();
                    } else if (e.key === "Enter") {
                      if (accepting(e)) return;
                      e.preventDefault();
                      sendTranslate(languageText);
                    }
                  }}
                  className="min-w-0 flex-1 rounded-md border border-border bg-bg px-2 py-1 text-xs outline-none focus:border-accent"
                />
                <button
                  type="button"
                  disabled={!languageText.trim()}
                  onClick={() => sendTranslate(languageText)}
                  className="btn-primary rounded-md px-2 py-1 text-xs font-medium disabled:opacity-40"
                >
                  {ARTIFACT_EDIT.send}
                </button>
              </div>
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
        {disabledReason && (
          <span role="status" className="text-fg-muted">
            {disabledReason}
          </span>
        )}
      </div>
      {customOpen && !disabled && (
        <div className="flex flex-wrap items-center gap-1.5">
          <input
            type="text"
            autoFocus
            value={customText}
            placeholder={ARTIFACT_EDIT.changePlaceholder}
            aria-label={ARTIFACT_EDIT.changePlaceholder}
            onChange={(e) => setCustomText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                if (accepting(e)) return;
                e.preventDefault();
                sendCustom();
              } else if (e.key === "Escape") {
                e.preventDefault();
                setCustomOpen(false);
              }
            }}
            className="min-w-0 flex-1 rounded-md border border-border bg-bg px-2.5 py-1 text-xs outline-none focus:border-accent"
          />
          <button
            type="button"
            disabled={!customText.trim()}
            onClick={sendCustom}
            className="btn-primary rounded-md px-2.5 py-1 text-xs font-medium disabled:opacity-40"
          >
            {ARTIFACT_EDIT.send}
          </button>
          <button
            type="button"
            onClick={() => setCustomOpen(false)}
            className={BAR_BUTTON}
          >
            {ARTIFACT_EDIT.cancel}
          </button>
        </div>
      )}
    </div>
  );
}
