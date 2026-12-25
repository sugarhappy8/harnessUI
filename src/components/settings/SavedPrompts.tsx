// [0.6.5 C5.3a] Settings -> Saved prompts page.
import { useCallback, useEffect, useState } from "react";
import { Copy, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo, SavedPrompt } from "../../lib/types";
import { SAVED_PROMPT_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { isPersonaPrompt } from "../composerActions";
import { PRIMARY_BUTTON, SECONDARY_BUTTON, SMALL_BUTTON } from "../studio/styles";
import { SavedPromptEditor } from "./SavedPromptEditor";
import { SettingsCard } from "./SettingsPage";

export function SavedPrompts() {
  const [prompts, setPrompts] = useState<SavedPrompt[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<ErrorInfo | null>(null);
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
    try {
      await ipc.deleteSavedPrompt(prompt.id);
      await refresh();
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
              className={`inline-flex items-center gap-1.5 ${SECONDARY_BUTTON}`}
            >
              <RotateCcw size={13} aria-hidden />
              <span>{SAVED_PROMPT_WORDS.restoreStarters}</span>
            </button>
            <button
              type="button"
              onClick={() => setEditing({ open: true, initial: null })}
              className={`inline-flex items-center gap-1.5 ${PRIMARY_BUTTON}`}
            >
              <Plus size={14} aria-hidden />
              <span>{SAVED_PROMPT_WORDS.add}</span>
            </button>
          </div>
        }
      >
        {!loading && prompts.length === 0 ? (
          <p className="rounded-lg border border-border bg-surface px-3 py-4 text-sm text-fg-muted">
            {SAVED_PROMPT_WORDS.empty}
          </p>
        ) : (
          <ul className="divide-y divide-border rounded-xl border border-border bg-surface">
            {prompts.map((prompt) => {
              const persona = isPersonaPrompt(prompt);
              return (
                <li key={prompt.id} className="flex items-start justify-between gap-3 px-3 py-2.5">
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate text-sm font-medium text-fg">{prompt.name}</span>
                      {persona && (
                        <span className="rounded-full border border-border bg-bg-subtle px-2 py-0.5 text-xs text-fg-muted">
                          {SAVED_PROMPT_WORDS.startsNewChat}
                        </span>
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
                      aria-label={`${SAVED_PROMPT_WORDS.delete} ${prompt.name}`}
                      onClick={() => void handleDelete(prompt)}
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
      </SettingsCard>
      <SavedPromptEditor
        open={editing.open}
        initial={editing.initial}
        onSaved={() => void refresh()}
        onClose={() => setEditing({ open: false, initial: null })}
      />
    </div>
  );
}
