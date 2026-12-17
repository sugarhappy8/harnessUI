// [0.6.5 C5.3b/C5.3c] Dialog to fill saved-prompt `{blank}` placeholders or MCP prompt arguments.
import { useState } from "react";
import { Dialog } from "radix-ui";
import { X } from "lucide-react";
import { SAVED_PROMPT_WORDS } from "../lib/words";
import {
  BOX,
  DIALOG_CLOSE,
  DIALOG_OVERLAY,
  DIALOG_PANEL,
  PRIMARY_BUTTON,
  SECONDARY_BUTTON,
} from "./studio/styles";

export interface BlankField {
  name: string;
  description?: string | null;
  required?: boolean;
}

/** Asks for each blank / argument value before inserting or previewing a prompt. */
export function FillBlanks(props: {
  open: boolean;
  title: string;
  subtitle?: string;
  fields: readonly BlankField[];
  submitLabel: string;
  busy?: boolean;
  error?: string | null;
  onSubmit: (values: Record<string, string>) => void;
  onCancel: () => void;
}) {
  const [values, setValues] = useState<Record<string, string>>({});
  const resetKey = props.open ? `${props.title}\0${props.fields.map((f) => f.name).join("\0")}` : "";
  const [prevResetKey, setPrevResetKey] = useState("");
  if (resetKey !== prevResetKey) {
    setPrevResetKey(resetKey);
    if (props.open) {
      const init: Record<string, string> = {};
      for (const f of props.fields) init[f.name] = "";
      setValues(init);
    }
  }

  const missingRequired = props.fields.some((f) => f.required && !(values[f.name] ?? "").trim());

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (missingRequired || props.busy) return;
    props.onSubmit(values);
  }

  return (
    <Dialog.Root open={props.open} onOpenChange={(o) => !o && props.onCancel()}>
      <Dialog.Portal>
        <Dialog.Overlay className={DIALOG_OVERLAY} />
        <Dialog.Content className={`${DIALOG_PANEL} max-w-md`} aria-describedby={undefined}>
          <div className="flex items-center justify-between gap-2 border-b border-border px-4 py-3">
            <div className="min-w-0">
              <Dialog.Title className="truncate text-base font-semibold">{props.title}</Dialog.Title>
              {props.subtitle && <p className="truncate text-xs text-fg-muted">{props.subtitle}</p>}
            </div>
            <button
              type="button"
              aria-label={SAVED_PROMPT_WORDS.cancel}
              onClick={props.onCancel}
              className={DIALOG_CLOSE}
            >
              <X size={16} aria-hidden />
            </button>
          </div>
          <form onSubmit={handleSubmit} className="space-y-4 p-4">
            <div className="max-h-64 space-y-3 overflow-y-auto pr-1">
              {props.fields.map((field, index) => {
                const inputId = `fill-blank-${index}`;
                return (
                  <div key={field.name} className="space-y-1">
                    <label htmlFor={inputId} className="block text-sm font-medium">
                      {field.name}
                      {field.required && <span className="ml-1 text-danger">*</span>}
                    </label>
                    <input
                      id={inputId}
                      type="text"
                      autoFocus={index === 0}
                      value={values[field.name] ?? ""}
                      disabled={props.busy}
                      onChange={(e) => setValues((prev) => ({ ...prev, [field.name]: e.target.value }))}
                      className={`w-full ${BOX}`}
                    />
                    {field.description && <p className="text-xs text-fg-muted">{field.description}</p>}
                  </div>
                );
              })}
            </div>
            {props.error && (
              <p role="alert" className="rounded-md border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger">
                {props.error}
              </p>
            )}
            <div className="flex justify-end gap-2">
              <button type="button" onClick={props.onCancel} disabled={props.busy} className={SECONDARY_BUTTON}>
                {SAVED_PROMPT_WORDS.cancel}
              </button>
              <button
                type="submit"
                disabled={missingRequired || props.busy}
                className={PRIMARY_BUTTON}
              >
                {props.submitLabel}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
