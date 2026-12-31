import { useState, type KeyboardEvent } from "react";
import { Plus, Trash2 } from "lucide-react";
import { FOCUS_RING } from "../ui/styles";
import { STEP_LABEL, StepMark } from "./TaskParts";
import type { StepStatus, TaskStep } from "./types";

const field = `niche w-full rounded-lg px-2 py-1 text-sm ${FOCUS_RING}`;

/** Escape in a field leaves the edit. The field's own key: not also the chat's (Talk ends, a reply
 *  stops on Esc). */
function cancelOnEscape(e: KeyboardEvent, onCancel: () => void) {
  if (e.key !== "Escape") return;
  e.preventDefault();
  onCancel();
}

function Buttons(props: { onApply: () => void; onCancel: () => void; busy: boolean }) {
  return (
    // [1.1.0 V7] Escape with the focus on Apply or Cancel leaves the edit, as in its field: the key is
    // taken, so the panel does not close and drop the edit.
    <div className="mt-2 flex justify-end gap-2" onKeyDown={(e) => cancelOnEscape(e, props.onCancel)}>
      <button
        type="button"
        onClick={props.onCancel}
        className="raised rounded-md px-2.5 py-1 text-xs"
      >
        Cancel
      </button>
      <button
        type="button"
        disabled={props.busy}
        onClick={props.onApply}
        className="btn-primary rounded-md px-2.5 py-1 text-xs disabled:opacity-50"
      >
        Apply
      </button>
    </div>
  );
}

/** Edits one piece of text (the goal, the next action). */
export function TextEditor(props: {
  label: string;
  value: string;
  multiline?: boolean;
  busy: boolean;
  onApply: (value: string) => void;
  onCancel: () => void;
}) {
  const [value, setValue] = useState(props.value);
  return (
    <div>
      {props.multiline ? (
        <textarea
          aria-label={props.label}
          className={field + " min-h-16 resize-y"}
          value={value}
          autoFocus
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => cancelOnEscape(e, props.onCancel)}
        />
      ) : (
        <input
          aria-label={props.label}
          className={field}
          value={value}
          autoFocus
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => {
            // Not the Enter that takes an input method's word (Safari's comes after it, as key 229).
            if (e.key === "Enter" && !e.nativeEvent.isComposing && e.nativeEvent.keyCode !== 229 && !props.busy) props.onApply(value);
            cancelOnEscape(e, props.onCancel);
          }}
        />
      )}
      <Buttons busy={props.busy} onApply={() => props.onApply(value)} onCancel={props.onCancel} />
    </div>
  );
}

/** Edits the constraints: one per line. */
export function ConstraintsEditor(props: {
  value: string[];
  busy: boolean;
  onApply: (value: string[]) => void;
  onCancel: () => void;
}) {
  const [text, setText] = useState(props.value.join("\n"));
  const lines = () =>
    text
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l !== "");
  return (
    <div>
      <textarea
        aria-label="Constraints, one per line"
        className={field + " min-h-20 resize-y"}
        value={text}
        autoFocus
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => cancelOnEscape(e, props.onCancel)}
      />
      <Buttons busy={props.busy} onApply={() => props.onApply(lines())} onCancel={props.onCancel} />
    </div>
  );
}

export const NEXT_STATUS: Record<StepStatus, StepStatus> = { todo: "doing", doing: "done", done: "todo" };

/** Edits the steps: their text, status and order of entry. */
export function StepsEditor(props: {
  value: TaskStep[];
  busy: boolean;
  onApply: (value: { text: string; status: StepStatus }[]) => void;
  onCancel: () => void;
}) {
  const [rows, setRows] = useState(props.value.map((s) => ({ text: s.text, status: s.status })));
  const change = (i: number, row: { text: string; status: StepStatus }) =>
    setRows(rows.map((r, j) => (j === i ? row : r)));
  return (
    <div>
      <ol className="space-y-1.5">
        {rows.map((row, i) => (
          <li key={i} className="flex items-center gap-1.5">
            <button
              type="button"
              className="grid size-6 shrink-0 place-items-center rounded hover:bg-bg-muted"
              aria-label={`Step ${i + 1} is ${STEP_LABEL[row.status]}. Change it.`}
              onClick={() => change(i, { ...row, status: NEXT_STATUS[row.status] })}
            >
              <StepMark status={row.status} />
            </button>
            <input
              aria-label={`Step ${i + 1}`}
              className={field}
              value={row.text}
              onChange={(e) => change(i, { ...row, text: e.target.value })}
              onKeyDown={(e) => cancelOnEscape(e, props.onCancel)}
            />
            <button
              type="button"
              aria-label={`Remove step ${i + 1}`}
              className="shrink-0 rounded p-1 text-fg-muted hover:bg-bg-muted"
              onClick={() => setRows(rows.filter((_, j) => j !== i))}
            >
              <Trash2 size={14} aria-hidden />
            </button>
          </li>
        ))}
      </ol>
      <button
        type="button"
        className="mt-1.5 inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-xs text-accent hover:bg-bg-muted"
        onClick={() => setRows([...rows, { text: "", status: "todo" }])}
      >
        <Plus size={12} aria-hidden /> Add a step
      </button>
      <Buttons
        busy={props.busy}
        onApply={() => props.onApply(rows.filter((r) => r.text.trim() !== ""))}
        onCancel={props.onCancel}
      />
    </div>
  );
}
