import { useEffect, useId, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { Popover } from "radix-ui";
import { Check, Monitor, Trash2 } from "lucide-react";
import { clsx } from "clsx";
import { confirmBox } from "../../lib/confirm";
import { formatBytes } from "../../lib/format";
import type { ErrorInfo } from "../../lib/types";
import { VOICE } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { useVoice } from "../../store/voice";
import { ErrorBanner } from "../ErrorBanner";
import { SheetFooter } from "../studio/ModelSheet";
import { ICON_BUTTON } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";
import type { VoiceModel } from "./types";

// Voice's model sheet (0.3.0 Task W2), drawn as Studio's is (studio/ModelSheet.tsx): the
// composer's model chip (ModelChip.tsx) opens it as a popover anchored to the chip. It lists the
// voice models on this computer, each on one line: its name, what it does (in the verdict's
// words of design 6.3: "Clones voices", "7 voices", "One voice", or "Built-in voices" for a
// model never loaded) with its languages, its size, and its Delete, which asks first through the
// app's confirm box. Its foot is Studio's: *Add a model file* (Task W5: AddFiles.tsx, over Voice)
// and *Get more models*.
// Picking a model goes through the store's `pickModel`, which also loads one whose voices are
// not known yet, as design 6.2 says choosing it does. The sheet opens with focus on the
// model chosen; the arrow keys move through the models, Enter picks, Esc closes it, and focus
// goes back to the chip; once a model is deleted, focus goes to the next row (Task WW1). Every
// model here runs on this computer, so the sheet has no place
// filter and no search; a voice model's licence is shown where it is downloaded, not here.

const NONE: VoiceModel[] = [];

/** A model's language in words, for the one code it has; `null` when it cannot be named. */
function languageName(code: string): string | null {
  try {
    return new Intl.DisplayNames(["en"], { type: "language" }).of(code) ?? null;
  } catch {
    return null;
  }
}

/** What a model does, in a few words: whether it clones, else how many voices it has (when it
 *  was loaded once), then its language or how many it speaks. "Clones voices · 10 languages". */
export function modelDoes(model: VoiceModel): string {
  const voices = model.clones
    ? VOICE.models.clones
    : model.voices === null
      ? VOICE.models.builtIn
      : model.voices.length > 1
        ? VOICE.models.voices(model.voices.length)
        : VOICE.models.oneVoice;
  const languages =
    model.languages.length > 1
      ? VOICE.models.languages(model.languages.length)
      : model.languages[0] !== undefined
        ? languageName(model.languages[0])
        : null;
  return languages ? `${voices}${VOICE.clip.joiner}${languages}` : voices;
}

/** The model sheet, anchored to the chip `anchor` holds (its button gets focus back). */
export function ModelSheet(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
  anchor: RefObject<HTMLElement | null>;
}) {
  const { open, onOpenChange, anchor } = props;
  // The sheet closed because focus went elsewhere (a press outside it, Get models): it then
  // stays there rather than going back to the chip.
  const leftFocus = useRef(false);
  const chipButton = () => anchor.current?.querySelector<HTMLElement>("button") ?? null;
  return (
    <Popover.Root open={open} onOpenChange={onOpenChange}>
      <Popover.Anchor virtualRef={anchor as RefObject<HTMLElement>} />
      <Popover.Portal>
        <Popover.Content
          side="top"
          align="start"
          sideOffset={8}
          collisionPadding={8}
          aria-label={VOICE.models.sheet}
          data-voice-model-sheet
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            leftFocus.current = false;
            const sheet = e.currentTarget as HTMLElement;
            (sheet.querySelector<HTMLElement>("[data-sheet-pick][aria-current]") ?? sheet.querySelector<HTMLElement>("[data-sheet-pick]"))?.focus();
          }}
          onInteractOutside={(e) => {
            // A press of the chip itself closes the sheet from the chip.
            if (anchor.current?.contains(e.target as Node)) e.preventDefault();
            else leftFocus.current = true;
          }}
          onCloseAutoFocus={(e) => {
            // Back to the chip, as Radix does for a trigger: it has none here.
            e.preventDefault();
            if (!leftFocus.current) chipButton()?.focus();
          }}
          className="z-50 flex max-h-[min(30rem,var(--radix-popover-content-available-height))] w-[26rem] max-w-[calc(100vw-1rem)] flex-col overflow-hidden rounded-2xl border border-border bg-surface text-fg shadow-pop"
        >
          <SheetBody
            onClose={() => onOpenChange(false)}
            onHandOff={() => {
              leftFocus.current = true;
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** The sheet's list and foot. */
function SheetBody(props: { onClose(): void; onHandOff(): void }) {
  const installed = useVoice((s) => s.models?.installed ?? NONE);
  const modelId = useVoice((s) => s.modelId);
  const headingId = useId();
  // The model being deleted (its buttons wait), and why the last delete failed.
  const [deleting, setDeleting] = useState<string | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // Whether the sheet is still there when a delete's answer comes (the confirm box is another
  // window): a failure is then said on the section's banner instead, never nowhere.
  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);

  const pick = (model: VoiceModel) => {
    useVoice.getState().pickModel(model.id);
    props.onClose();
  };
  // Where focus goes once a model is deleted (Task WW1, R2-04): the row after it, else the row
  // before it, else the sheet's heading. The last model deleted takes the composer, and the sheet
  // with it: focus then goes to the top bar's Get models.
  const body = useRef<HTMLDivElement>(null);
  const focusAfterDelete = (ids: string[], getModels: HTMLElement | null) => {
    const sheet = body.current;
    if (!shown.current || sheet === null || !sheet.isConnected) {
      // Only deleting the last model should move focus out of the sheet. A late frame
      // must never focus a different Voice view and dismiss its newly opened popover.
      if (getModels?.isConnected && useVoice.getState().models?.installed.length === 0) getModels.focus();
      return;
    }
    const picks = Array.from(sheet.querySelectorAll<HTMLElement>("[data-sheet-pick]"));
    const next = ids.map((id) => picks.find((p) => p.dataset.sheetModel === id)).find((p) => p !== undefined);
    (next ?? document.getElementById(headingId))?.focus();
  };
  const remove = (model: VoiceModel) => {
    setError(null);
    setDeleting(model.id);
    const getModels = document.querySelector<HTMLElement>("[data-voice-get-models-button]");
    const ids = installed.map((m) => m.id);
    const at = ids.indexOf(model.id);
    const after = [ids[at + 1], ids[at - 1]].filter((id): id is string => id !== undefined);
    confirmBox(VOICE.models.confirmDelete(model.name))
      .then(async (yes) => {
        if (!yes) return;
        await useVoice.getState().deleteModel(model.id);
        requestAnimationFrame(() => focusAfterDelete(after, getModels));
      })
      .catch((e: unknown) => {
        if (shown.current) setError(toErrorInfo(e));
        else useVoice.getState().fail(e);
      })
      .finally(() => {
        if (shown.current) setDeleting(null);
      });
  };
  const getMore = () => {
    props.onHandOff();
    props.onClose();
    useVoice.getState().showGetModels(true);
    requestAnimationFrame(() => document.querySelector<HTMLElement>("[data-voice-get-models-button]")?.focus());
  };
  // The dialog opens over Voice; focus goes back to the chip once it closes.
  const addFile = () => {
    props.onHandOff();
    props.onClose();
    useVoice.getState().showAddFiles(true);
  };

  // Up and Down move through the models (from a row's Delete, as from the row).
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const target = e.target as HTMLElement;
    const picks = Array.from(e.currentTarget.querySelectorAll<HTMLElement>("[data-sheet-pick]"));
    const row = target.closest<HTMLElement>("[data-sheet-row]")?.querySelector<HTMLElement>("[data-sheet-pick]") ?? target;
    const at = picks.indexOf(row);
    if (at < 0) return;
    const next = picks[at + (e.key === "ArrowDown" ? 1 : -1)];
    e.preventDefault();
    next?.focus();
  };

  return (
    <div ref={body} onKeyDown={onKeyDown} className="@container flex min-h-0 flex-auto flex-col">
      <div className="min-h-0 flex-auto overflow-y-auto px-2 pb-2">
        <section aria-labelledby={headingId}>
          <div className="flex min-w-0 items-center gap-2 px-2 pt-3 pb-1 text-fg-muted">
            <Monitor size={14} aria-hidden />
            {/* Task WW4: it can take the keyboard's focus (after a delete): the app's quiet ring. */}
            <h3 id={headingId} tabIndex={-1} className={`text-section -mx-1 shrink-0 rounded-md px-1 text-fg ${FOCUS_RING}`}>
              {VOICE.models.here}
            </h3>
            <span className="ml-auto min-w-0 truncate text-xs">{VOICE.models.tag}</span>
          </div>
          {error && (
            <div className="px-1 py-1">
              <ErrorBanner error={error} onDismiss={() => setError(null)} />
            </div>
          )}
          <ul className="flex flex-col">
            {installed.map((model) => {
              const selected = model.id === modelId;
              return (
                <li
                  key={model.id}
                  data-sheet-row
                  className={clsx(
                    "flex min-w-0 items-center rounded-lg pr-1 hover:bg-bg-muted has-[[data-sheet-pick]:focus-visible]:bg-bg-muted",
                    selected && "bg-accent/5",
                  )}
                >
                  <button
                    type="button"
                    data-sheet-pick
                    data-sheet-model={model.id}
                    aria-current={selected || undefined}
                    onClick={() => pick(model)}
                    className={`flex min-h-11 min-w-0 flex-1 items-center gap-2.5 rounded-lg py-1.5 pr-1 pl-2 text-left ${FOCUS_RING}`}
                  >
                    <Check size={14} aria-hidden className={clsx("shrink-0 text-accent", !selected && "invisible")} />
                    <span className="flex min-w-0 flex-1 flex-col">
                      <span className="min-w-0 truncate text-sm font-medium">{model.name}</span>
                      <span className="min-w-0 truncate text-xs text-fg-muted">{modelDoes(model)}</span>
                    </span>
                    <span className="shrink-0 pl-2 text-sm text-fg-muted tabular-nums">{formatBytes(model.sizeBytes)}</span>
                  </button>
                  <button
                    type="button"
                    aria-label={VOICE.models.delete(model.name)}
                    disabled={deleting !== null}
                    onClick={() => remove(model)}
                    className={ICON_BUTTON}
                  >
                    <Trash2 size={15} aria-hidden />
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      </div>
      <SheetFooter onAddFile={addFile} onGetMore={getMore} />
    </div>
  );
}
