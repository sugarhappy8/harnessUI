import { useEffect, useState } from "react";
import { AlertDialog } from "radix-ui";
import { Check, FlaskConical, Minus, X } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type { ModelOption, Provider } from "../../lib/types";
import { useApp } from "../../store/app";
import { visiblePath } from "../FolderChip";
import { IconTile } from "../light/IconTile";
import { Progress } from "../light/Progress";
import { CARD_BUTTON, DIALOG_PANEL, PRIMARY_BUTTON } from "../studio/styles";
import { SelectField } from "../ui/SelectField";
import type { EvalProgress } from "./types";

/** Clicks on the start button are ignored for this long after the dialog opens. */
export const CONFIRM_INPUT_DELAY_MS = 700;

/** What starting a capability check does, in the words the user reads before it starts.
 *  `host` is the endpoint's host for a model of an endpoint, `null` for a local model. */
export function checkConfirm(host: string | null): string[] {
  return [
    "The app gives the model three short tasks and tries each with a few settings.",
    "The model gets only tools to read and change files, and only in a temporary folder made for the check. It cannot run commands, and the app runs nothing the model writes. The folder is removed afterwards.",
    "Nothing is asked while it runs: anything that would need your approval is refused.",
    "The settings that work best are saved for this model and used in your chats, unless you chose a setting yourself.",
    host === null
      ? "It can take a few minutes. Nothing leaves this computer."
      : `It can take a few minutes. The tasks and the model's replies go to ${host}.`,
  ];
}

/** What starting a benchmark does. There is no sandbox around the code the model writes,
 *  and the text says so. */
export function benchConfirm(host: string | null): string[] {
  return [
    "The app gives the model a fixed set of small coding tasks, one at a time, each in a temporary folder that is removed afterwards.",
    "The model writes code, and the app runs it on this computer with your rights: the task's tests, the model's scripts, and the app's own checks of the result.",
    "The app lets the model run only the task's tests and scripts and commands that look at files, and refuses everything else. Nothing is asked while it runs.",
    "The app cannot see inside code the model writes. Such code could read or change files elsewhere on this computer, or go online.",
    "Run the benchmark only with a model you trust.",
    "Tasks that need Python or Node.js are skipped when they are not installed.",
    host === null
      ? "It can take a long time. The results stay on this computer."
      : `It can take a long time. The tasks and the model's replies go to ${host}. The results stay on this computer.`,
  ];
}

/** The host a model's requests go to: `null` for a local model, else its endpoint's host. */
export function useEndpointHost(modelRef: string | null): string | null {
  const [providers, setProviders] = useState<Provider[]>([]);
  const remote = modelRef?.startsWith("remote:") ?? false;
  useEffect(() => {
    if (!remote) return;
    let alive = true;
    ipc
      .listProviders()
      .then((all) => {
        if (alive) setProviders(all);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [remote]);
  if (!modelRef || !remote) return null;
  const id = Number(modelRef.split(":")[1]);
  const provider = providers.find((p) => p.id === id);
  if (!provider) return "its endpoint";
  try {
    return new URL(provider.baseUrl).hostname || provider.baseUrl;
  } catch {
    return provider.baseUrl;
  }
}

/** The models a run can use: the loaded local model first (one that is still loading, or failed to
 *  load, cannot run), then the endpoints' models. `first`: the one chosen to begin with. */
export function useModelChoice(first: string | null = null) {
  const runtime = useApp((s) => s.runtime);
  const [options, setOptions] = useState<ModelOption[]>([]);
  const [chosen, setChosen] = useState<string | null>(first);
  const loaded = runtime?.state === "ready" && runtime.modelPath ? `local:${runtime.modelPath}` : null;
  useEffect(() => {
    let alive = true;
    ipc
      .listModelOptions()
      .then((all) => {
        if (alive) setOptions(all);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [loaded]);
  const usable = options.filter((o) => o.source === "provider" || o.ref === loaded);
  if (loaded && !usable.some((o) => o.ref === loaded)) {
    usable.unshift({ ref: loaded, label: runtime?.modelName ?? "Loaded model", source: "local", contextLength: null });
  }
  const value = chosen && usable.some((o) => o.ref === chosen) ? chosen : (usable[0]?.ref ?? null);
  return { options: usable, value, setChosen };
}

export function ModelSelect(props: {
  id: string;
  options: ModelOption[];
  value: string | null;
  disabled?: boolean;
  onChange: (ref: string) => void;
}) {
  if (props.options.length === 0) {
    return <p className="text-sm text-fg-muted">Load a local model or add an endpoint first.</p>;
  }
  return (
    <SelectField
      id={props.id}
      label="Model"
      hideLabel
      value={props.value}
      disabled={props.disabled}
      options={props.options.map((o) => ({
        value: o.ref,
        label: o.source === "local" ? `${visiblePath(o.label)} (loaded)` : visiblePath(o.label),
      }))}
      onChange={props.onChange}
    />
  );
}

export function ProgressLine(props: { progress: EvalProgress | null; idle: string }) {
  const p = props.progress;
  const text = p && p.total > 0 ? `${p.current || "Finishing"} (${Math.min(p.done + 1, p.total)} of ${p.total})` : props.idle;
  // The tasks that have ended: how far one task is, nobody can say.
  const share = p && p.total > 0 ? p.done / p.total : null;
  return (
    <div className="enter slab space-y-2 rounded-xl px-4 py-3">
      <p role="status" className="text-sm tabular-nums">
        {text}
      </p>
      <Progress value={share} />
    </div>
  );
}

const RESULT = {
  passed: { icon: Check, tone: "text-success" },
  failed: { icon: X, tone: "text-danger" },
  other: { icon: Minus, tone: "text-fg-muted" },
} as const;

/** How one task or check went: the word, and a mark whose shape says it too. */
export function ResultMark(props: { status: string }) {
  const { icon: Icon, tone } = RESULT[props.status === "passed" || props.status === "failed" ? props.status : "other"];
  return (
    <span className={`inline-flex items-center gap-1 font-medium ${tone}`}>
      <Icon size={13} strokeWidth={2.5} className="shrink-0" aria-hidden />
      {props.status}
    </span>
  );
}

/** What a table of results looks like: cut into the page, its head quiet, its figures in line. */
export const RESULT_TABLE = {
  box: "enter niche overflow-x-auto rounded-xl px-3.5 py-1.5",
  table: "w-full text-left text-xs tabular-nums [&_td]:py-1.5 [&_td:last-child]:whitespace-nowrap [&_th]:py-1.5",
} as const;

/** The plain-words confirmation shown before a run starts. Cancel has the focus. */
export function RunConfirm(props: {
  open: boolean;
  title: string;
  lines: readonly string[];
  model: string;
  startLabel: string;
  onOpenChange: (open: boolean) => void;
  onStart: () => void;
}) {
  return (
    <AlertDialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
        <AlertDialog.Content className={`${DIALOG_PANEL} text-sm`}>
          <div className="min-h-0 flex-1 overflow-y-auto p-5 pb-3">
            <AlertDialog.Title className="flex items-center gap-3 text-title">
              <IconTile icon={FlaskConical} size="sm" />
              {props.title}
            </AlertDialog.Title>
            <AlertDialog.Description className="mt-2 text-fg-muted">
              Model: <bdi dir="ltr">{visiblePath(props.model)}</bdi>
            </AlertDialog.Description>
            <ul aria-label="What happens" className="mt-3 list-disc space-y-1 pl-5 text-fg-muted">
              {props.lines.map((line) => (
                <li key={line}>{line}</li>
              ))}
            </ul>
          </div>
          {props.open && (
            <StartButtons
              label={props.startLabel}
              onStart={() => {
                props.onOpenChange(false);
                props.onStart();
              }}
            />
          )}
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

function StartButtons(props: { label: string; onStart: () => void }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    const t = window.setTimeout(() => setArmed(true), CONFIRM_INPUT_DELAY_MS);
    return () => window.clearTimeout(t);
  }, []);
  return (
    <div className="flex shrink-0 justify-end gap-2 groove px-5 py-3">
      <AlertDialog.Cancel className={`${CARD_BUTTON} py-1.5`}>Cancel</AlertDialog.Cancel>
      <button
        type="button"
        aria-disabled={!armed}
        onClick={() => armed && props.onStart()}
        className={`${PRIMARY_BUTTON} py-1.5 aria-disabled:opacity-50`}
      >
        {props.label}
      </button>
    </div>
  );
}

export function seconds(ms: number): string {
  return ms < 10_000 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms / 1000)} s`;
}

export function arrivalWords(a: string): string {
  switch (a) {
    case "native":
      return "native";
    case "text":
      return "from text";
    case "mixed":
      return "both";
    default:
      return "none";
  }
}
