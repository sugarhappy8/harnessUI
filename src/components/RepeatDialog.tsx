// [0.7.0 C14] Dialog to create or edit a scheduled task from a chat or Settings -> Scheduled tasks.
import { useState } from "react";
import { Dialog } from "radix-ui";
import { X } from "lucide-react";
import * as ipc from "../lib/ipc";
import type { ErrorInfo, ScheduleRuleKind, ScheduleSummary } from "../lib/types";
import { SCHEDULES } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { ErrorBanner } from "./ErrorBanner";
import { SelectField } from "./ui/SelectField";
import { FOCUS_RING } from "./ui/styles";
import { BOX, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

export function RepeatDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Chat id to snapshot when creating a new schedule. */
  sourceChatId?: number | null;
  /** Default title/prompt when creating from a chat. */
  defaultName?: string;
  defaultPrompt?: string;
  /** Existing schedule when editing. */
  existing?: ScheduleSummary | null;
  onSaved?: (saved: ScheduleSummary) => void;
  /** Where the keyboard goes as it closes: no button opened it that Radix could give it back to. */
  onCloseAutoFocus?: () => void;
}) {
  const { open, onOpenChange, existing } = props;
  const [saving, setSaving] = useState(false);
  const formKey = existing ? `edit-${existing.id}` : `new-${props.sourceChatId ?? "none"}`;

  function handleOpenChange(next: boolean) {
    if (!next && saving) return;
    onOpenChange(next);
  }

  return (
    <Dialog.Root open={open} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content
          onCloseAutoFocus={props.onCloseAutoFocus}
          className="fixed top-1/2 left-1/2 w-[30rem] max-w-[94vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop"
        >
          <div className="dialog-bar -mx-5 -mt-5 mb-4 flex items-center justify-between rounded-t-2xl px-5 py-3">
            <Dialog.Title className="text-title">
              {existing ? SCHEDULES.dialogEditTitle : SCHEDULES.dialogTitle}
            </Dialog.Title>
            <Dialog.Close
              disabled={saving}
              className={`rounded-lg p-1 text-fg-muted hover:bg-bg-muted hover:text-fg disabled:opacity-40 ${FOCUS_RING}`}
              aria-label="Close"
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="mb-3 text-xs text-fg-muted">
            {SCHEDULES.onlyWhileOpen}
          </Dialog.Description>
          {open && (
            <RepeatDialogForm
              key={formKey}
              {...props}
              saving={saving}
              onSavingChange={setSaving}
            />
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function RepeatDialogForm(props: {
  onOpenChange: (open: boolean) => void;
  sourceChatId?: number | null;
  defaultName?: string;
  defaultPrompt?: string;
  existing?: ScheduleSummary | null;
  onSaved?: (saved: ScheduleSummary) => void;
  saving: boolean;
  onSavingChange: (saving: boolean) => void;
}) {
  const { onOpenChange, existing, saving, onSavingChange } = props;
  const [name, setName] = useState(existing ? existing.name : (props.defaultName ?? ""));
  const [prompt, setPrompt] = useState(existing ? existing.prompt : (props.defaultPrompt ?? ""));
  const [kind, setKind] = useState<ScheduleRuleKind>(existing ? existing.rule.kind : "daily");
  const [weekday, setWeekday] = useState<number>(existing ? (existing.rule.weekday ?? 0) : 0);
  const [time, setTime] = useState(existing ? existing.rule.time : "09:00");
  const [error, setError] = useState<ErrorInfo | null>(null);

  async function submit() {
    const [hRaw, mRaw] = time.split(":");
    const hour = Number.parseInt(hRaw ?? "9", 10);
    const minute = Number.parseInt(mRaw ?? "0", 10);
    if (!Number.isFinite(hour) || !Number.isFinite(minute)) return;
    const normalizedTime = `${pad2(Math.max(0, Math.min(23, hour)))}:${pad2(Math.max(0, Math.min(59, minute)))}`;
    onSavingChange(true);
    setError(null);
    try {
      const saved = await ipc.scheduleSave({
        id: existing?.id ?? null,
        sourceChatId: existing ? null : (props.sourceChatId ?? null),
        name: name.trim(),
        prompt: prompt.trim(),
        rule: {
          kind,
          weekday: kind === "weekly" ? weekday : null,
          time: normalizedTime,
        },
      });
      props.onSaved?.(saved);
      onOpenChange(false);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      onSavingChange(false);
    }
  }

  return (
          <form
            className="space-y-3 text-sm"
            onSubmit={(e) => {
              e.preventDefault();
              void submit();
            }}
          >
            <div>
              <label htmlFor="schedule-name" className="mb-1 block text-xs font-medium">
                {SCHEDULES.nameLabel}
              </label>
              <input
                id="schedule-name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={SCHEDULES.namePlaceholder}
                required
                className={`${BOX} w-full`}
              />
            </div>

            <div>
              <label htmlFor="schedule-prompt" className="mb-1 block text-xs font-medium">
                {SCHEDULES.promptLabel}
              </label>
              <textarea
                id="schedule-prompt"
                value={prompt}
                onChange={(e) => setPrompt(e.target.value)}
                rows={4}
                required
                className={`${BOX} w-full resize-y`}
              />
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <SelectField<ScheduleRuleKind>
                label={SCHEDULES.whenLabel}
                value={kind}
                onChange={setKind}
                options={[
                  { value: "daily", label: SCHEDULES.kinds.daily },
                  { value: "weekdays", label: SCHEDULES.kinds.weekdays },
                  { value: "weekly", label: SCHEDULES.kinds.weekly },
                ]}
              />
              <div>
                <label htmlFor="schedule-time" className="mb-1 block text-xs font-medium">
                  {SCHEDULES.timeLabel}
                </label>
                <input
                  id="schedule-time"
                  type="time"
                  value={time}
                  onChange={(e) => setTime(e.target.value)}
                  required
                  className={`${BOX} w-full`}
                />
              </div>
            </div>

            {kind === "weekly" && (
              <SelectField<string>
                label="Day of the week"
                value={String(weekday)}
                onChange={(v) => setWeekday(Number(v))}
                options={SCHEDULES.weekdays.map((label, idx) => ({ value: String(idx), label }))}
              />
            )}

            <p className="text-xs text-fg-muted">{SCHEDULES.readOnlyNote}</p>

            {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                disabled={saving}
                onClick={() => onOpenChange(false)}
                className={`${SECONDARY_BUTTON} disabled:opacity-40`}
              >
                {SCHEDULES.cancel}
              </button>
              <button
                type="submit"
                disabled={saving || !name.trim() || !prompt.trim()}
                className={`${PRIMARY_BUTTON} disabled:opacity-40`}
              >
                {saving ? SCHEDULES.saving : SCHEDULES.save}
              </button>
            </div>
          </form>
  );
}
