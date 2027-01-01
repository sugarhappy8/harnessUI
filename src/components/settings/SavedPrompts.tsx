// [0.6.5 C5.3a] Settings -> Saved prompts page.
import { useCallback, useEffect, useRef, useState } from "react";
import { Copy, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo, SavedPrompt } from "../../lib/types";
import { PERSONA_WORDS, SAVED_PROMPT_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { isPersonaPrompt } from "../composerActions";
import { ConfirmDialog } from "../studio/ConfirmDialog";
import { SMALL_BUTTON } from "../studio/styles";
import { SavedPromptEditor } from "./SavedPromptEditor";
import { SettingsCard } from "./SettingsPage";
import { ListMotion } from "../light/ListMotion";
import { EmptyPanel } from "../light/Scene";
import { StatusPill } from "./parts";
import { LINE_BUTTON } from "./styles";

export function SavedPrompts() {
  const [prompts, setPrompts] = useState<SavedPrompt[]>([]);
  const [loading, setLoading] = useState(true);
  const list = useRef<HTMLUListElement>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // [1.1.0 V6] The question before a delete (kept while its dialog fades out), and where the
  // keyboard goes when it closes: the row's *Delete*, or the next one once the row is gone.
  const [asked, setAsked] = useState<{ prompt: SavedPrompt; open: boolean } | null>(null);
  const after = useRef<HTMLElement | null>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const [editing, setEditing] = useState<{ open: boolean; initial: SavedPrompt | null }>({
    open: false,
    initial: null,
  });

  const refresh = useCallback(async () => {
    setError(null);
    try {
      const list = await ipc.listSavedPrompts();
      setPrompts(list);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let alive = true;
    ipc
      .listSavedPrompts()
      .then((list) => {
        if (alive) setPrompts(list);
      })
      .catch((err: unknown) => {
        if (alive) setError(toErrorInfo(err));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, []);

  async function handleDelete(prompt: SavedPrompt) {
    setError(null);
    const at = prompts.findIndex((p) => p.id === prompt.id);
    // The row after the one that goes, else the one before.
    const neighbour = prompts[at + 1] ?? prompts[at - 1];
    try {
      await ipc.deleteSavedPrompt(prompt.id);
      await refresh();
      after.current =
        (neighbour && list.current?.querySelector<HTMLElement>(`[data-item="${neighbour.id}"] [data-delete]`)) ||
        addButton.current;
      after.current?.focus();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function handleRestore() {
    setError(null);
    try {
      const list = await ipc.restoreStarterPrompts();
      setPrompts(list);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  function handleDuplicate(prompt: SavedPrompt) {
    setEditing({
      open: true,
      initial: {
        ...prompt,
        id: "",
        name: `${prompt.name} copy`,
        starterKey: null,
      },
    });
  }

  return (
    <div className="space-y-4">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <SettingsCard
        title={SAVED_PROMPT_WORDS.heading}
        description={SAVED_PROMPT_WORDS.lead}
        action={
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => void handleRestore()}
              className={LINE_BUTTON}
            >
              <RotateCcw size={13} aria-hidden />
              <span>{SAVED_PROMPT_WORDS.restoreStarters}</span>
            </button>
            <button
              ref={addButton}
              type="button"
              onClick={() => setEditing({ open: true, initial: null })}
              className={LINE_BUTTON}
            >
              <Plus size={14} aria-hidden className="text-accent" />
              <span>{SAVED_PROMPT_WORDS.add}</span>
            </button>
          </div>
        }
      >
        {!loading && prompts.length === 0 ? (
          <EmptyPanel scene="chat">{SAVED_PROMPT_WORDS.empty}</EmptyPanel>
        ) : (
          <ul ref={list} className="slab relative divide-y divide-border rounded-xl">
            {prompts.map((prompt) => {
              const persona = isPersonaPrompt(prompt);
              return (
                <li key={prompt.id} data-item={prompt.id} className="flex flex-wrap items-start justify-between gap-3 px-3 py-2.5">
                  <div className="min-w-48 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate text-sm font-medium text-fg">{prompt.name}</span>
                      {persona && (
                        <StatusPill>{SAVED_PROMPT_WORDS.startsNewChat}</StatusPill>
                      )}
                    </div>
                    <p className="line-clamp-2 text-xs text-fg-muted">{prompt.text}</p>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      aria-label={`${SAVED_PROMPT_WORDS.edit} ${prompt.name}`}
                      onClick={() => setEditing({ open: true, initial: prompt })}
                      className={`inline-flex items-center gap-1 ${SMALL_BUTTON}`}
                    >
                      <Pencil size={12} aria-hidden />
                      <span>{SAVED_PROMPT_WORDS.edit}</span>
                    </button>
                    <button
                      type="button"
                      aria-label={`${SAVED_PROMPT_WORDS.duplicate} ${prompt.name}`}
                      onClick={() => handleDuplicate(prompt)}
                      className={`inline-flex items-center gap-1 ${SMALL_BUTTON}`}
                    >
                      <Copy size={12} aria-hidden />
                      <span>{SAVED_PROMPT_WORDS.duplicate}</span>
                    </button>
                    <button
                      type="button"
                      data-delete
                      aria-label={`${SAVED_PROMPT_WORDS.delete} ${prompt.name}`}
                      onClick={(e) => {
                        after.current = e.currentTarget;
                        setAsked({ prompt, open: true });
                      }}
                      className={`inline-flex items-center gap-1 ${SMALL_BUTTON} hover:text-danger`}
                    >
                      <Trash2 size={12} aria-hidden />
                      <span>{SAVED_PROMPT_WORDS.delete}</span>
                    </button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
        <ListMotion list={list} items={prompts.map((p) => p.id)} />
      </SettingsCard>
      <ConfirmDialog
        open={asked?.open ?? false}
        onOpenChange={(open) => {
          if (!open) setAsked((a) => a && { ...a, open: false });
        }}
        title={SAVED_PROMPT_WORDS.deleteConfirm(asked?.prompt.name ?? "")}
        body={PERSONA_WORDS.deleteBody}
        cancelLabel={SAVED_PROMPT_WORDS.cancel}
        actionLabel={SAVED_PROMPT_WORDS.delete}
        destructive
        onConfirm={() => asked && void handleDelete(asked.prompt)}
        onCloseAutoFocus={(e) => {
          e.preventDefault();
          after.current?.focus();
        }}
      />
      <SavedPromptEditor
        open={editing.open}
        initial={editing.initial}
        onSaved={() => void refresh()}
        onClose={() => setEditing({ open: false, initial: null })}
      />
    </div>
  );
}
