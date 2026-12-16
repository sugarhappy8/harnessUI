// [0.6.5 C5.3a] Editor dialog for creating or editing a saved prompt (and optional persona settings).
import { useEffect, useState } from "react";
import { Dialog } from "radix-ui";
import { X } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo, ModelOption, SavedPrompt, ToolDto } from "../../lib/types";
import { SAVED_PROMPT_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { parseBlanks } from "./blanks";
import {
  BOX,
  DIALOG_CLOSE,
  DIALOG_OVERLAY,
  DIALOG_PANEL,
  PRIMARY_BUTTON,
  SECONDARY_BUTTON,
} from "../studio/styles";

export function SavedPromptEditor(props: {
  open: boolean;
  initial: SavedPrompt | null;
  onSaved: () => void;
  onClose: () => void;
}) {
  const [name, setName] = useState("");
  const [text, setText] = useState("");
  const [modelRef, setModelRef] = useState<string>("");
  const [systemPrompt, setSystemPrompt] = useState("");
  const [tools, setTools] = useState<string[]>([]);
  const [useTools, setUseTools] = useState(false);
  const [models, setModels] = useState<ModelOption[]>([]);
  const [availableTools, setAvailableTools] = useState<ToolDto[]>([]);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  useEffect(() => {
    if (!props.open) return;
    const init = props.initial;
    setName(init?.name ?? "");
    setText(init?.text ?? "");
    setModelRef(init?.modelRef ?? "");
    setSystemPrompt(init?.systemPrompt ?? "");
    setTools(init?.tools ? [...init.tools] : []);
    setUseTools(Array.isArray(init?.tools) && init.tools.length > 0);
    setError(null);
    let alive = true;
    ipc
      .listModelOptions()
      .then((list) => alive && setModels(list))
      .catch(() => alive && setModels([]));
    ipc
      .listPromptTools()
      .then((list) => alive && setAvailableTools(list))
      .catch(() => alive && setAvailableTools([]));
    return () => {
      alive = false;
    };
  }, [props.open, props.initial]);

  const parsed = parseBlanks(text);
  const clientError =
    !parsed.ok
      ? parsed.error === "tooManyBlanks"
        ? SAVED_PROMPT_WORDS.tooManyBlanks
        : SAVED_PROMPT_WORDS.badBrace
      : null;

  function toggleTool(exposed: string) {
    setTools((prev) => (prev.includes(exposed) ? prev.filter((x) => x !== exposed) : [...prev, exposed]));
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (saving) return;
    setSaving(true);
    setError(null);
    try {
      const payload: SavedPrompt = {
        id: props.initial?.id ?? "",
        name: name.trim(),
        text,
        modelRef: modelRef || null,
        systemPrompt: systemPrompt.trim() ? systemPrompt : null,
        tools: useTools ? tools : null,
        starterKey: props.initial?.starterKey ?? null,
      };
      await ipc.saveSavedPrompt(payload);
      props.onSaved();
      props.onClose();
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setSaving(false);
    }
  }

  const switchableTools = availableTools.filter((t) => !t.companion);
  const modelInList = !modelRef || models.some((m) => m.ref === modelRef);

  return (
    <Dialog.Root open={props.open} onOpenChange={(o) => !o && props.onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className={DIALOG_OVERLAY} />
        <Dialog.Content className={`${DIALOG_PANEL} max-w-lg`} aria-describedby={undefined}>
          <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border px-4 py-3">
            <Dialog.Title className="text-base font-semibold">
              {props.initial?.id ? SAVED_PROMPT_WORDS.edit : SAVED_PROMPT_WORDS.add}
            </Dialog.Title>
            <button
              type="button"
              aria-label={SAVED_PROMPT_WORDS.cancel}
              onClick={props.onClose}
              className={DIALOG_CLOSE}
            >
              <X size={16} aria-hidden />
            </button>
          </div>
          <form onSubmit={(e) => void handleSubmit(e)} className="flex min-h-0 flex-1 flex-col">
            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4">
              {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
              <div className="space-y-1">
                <label htmlFor="saved-prompt-name" className="block text-sm font-medium">
                  {SAVED_PROMPT_WORDS.nameLabel}
                </label>
                <input
                  id="saved-prompt-name"
                  type="text"
                  maxLength={60}
                  required
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  className={`w-full ${BOX}`}
                />
              </div>
              <div className="space-y-1">
                <label htmlFor="saved-prompt-text" className="block text-sm font-medium">
                  {SAVED_PROMPT_WORDS.textLabel}
                </label>
                <textarea
                  id="saved-prompt-text"
                  rows={5}
                  maxLength={8000}
                  required
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                  className={`w-full resize-y ${BOX}`}
                />
                <p className="text-xs text-fg-muted">{SAVED_PROMPT_WORDS.textHint}</p>
                {clientError && (
                  <p role="alert" className="text-xs text-danger">
                    {clientError}
                  </p>
                )}
              </div>
              <div className="space-y-3 border-t border-border pt-3">
                <div>
                  <h4 className="text-sm font-medium">{SAVED_PROMPT_WORDS.personaHeading}</h4>
                  <p className="text-xs text-fg-muted">{SAVED_PROMPT_WORDS.personaHint}</p>
                </div>
                <div className="space-y-1">
                  <label htmlFor="saved-prompt-model" className="block text-sm font-medium">
                    {SAVED_PROMPT_WORDS.modelLabel}
                  </label>
                  <select
                    id="saved-prompt-model"
                    value={modelRef}
                    onChange={(e) => setModelRef(e.target.value)}
                    className={`w-full ${BOX}`}
                  >
                    <option value="">{SAVED_PROMPT_WORDS.modelNone}</option>
                    {!modelInList && modelRef && <option value={modelRef}>{modelRef}</option>}
                    {models.map((m) => (
                      <option key={m.ref} value={m.ref}>
                        {m.friendlyName || m.label}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="space-y-1">
                  <label htmlFor="saved-prompt-instructions" className="block text-sm font-medium">
                    {SAVED_PROMPT_WORDS.instructionsLabel}
                  </label>
                  <textarea
                    id="saved-prompt-instructions"
                    rows={3}
                    maxLength={4000}
                    value={systemPrompt}
                    onChange={(e) => setSystemPrompt(e.target.value)}
                    className={`w-full resize-y ${BOX}`}
                  />
                </div>
                {switchableTools.length > 0 && (
                  <div className="space-y-2">
                    <label className="flex items-center gap-2 text-sm font-medium">
                      <input
                        type="checkbox"
                        checked={useTools}
                        onChange={(e) => setUseTools(e.target.checked)}
                        className="accent-accent"
                      />
                      <span>{SAVED_PROMPT_WORDS.toolsLabel}</span>
                    </label>
                    <p className="text-xs text-fg-muted">{SAVED_PROMPT_WORDS.toolsHint}</p>
                    {useTools && (
                      <div className="max-h-36 space-y-1 overflow-y-auto rounded-lg border border-border bg-bg p-2">
                        {switchableTools.map((t) => (
                          <label key={t.exposed} className="flex items-center gap-2 text-xs">
                            <input
                              type="checkbox"
                              checked={tools.includes(t.exposed)}
                              onChange={() => toggleTool(t.exposed)}
                              className="accent-accent"
                            />
                            <span className="truncate font-mono">{t.exposed}</span>
                            {t.server && <span className="ml-auto shrink-0 text-fg-muted">{t.server}</span>}
                          </label>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            </div>
            <div className="flex shrink-0 justify-end gap-2 border-t border-border px-4 py-3">
              <button type="button" onClick={props.onClose} disabled={saving} className={SECONDARY_BUTTON}>
                {SAVED_PROMPT_WORDS.cancel}
              </button>
              <button
                type="submit"
                disabled={saving || !name.trim() || !text.trim() || clientError !== null}
                className={PRIMARY_BUTTON}
              >
                {SAVED_PROMPT_WORDS.save}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
