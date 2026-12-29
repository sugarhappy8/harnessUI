import type { ReactNode } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { CircleSlash } from "lucide-react";
import { CopyMark, useCopied } from "../light/Copied";
import { DoneMark, FailedMark } from "../light/Marks";
import { when } from "./TaskParts";
import type { ChangedFile, TaskCheck } from "./types";
import { Tip } from "../ui/Tip";

function inApp(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function copy(text: string): Promise<void> {
  if (inApp()) await writeText(text);
  else await navigator.clipboard.writeText(text);
}

const KIND: Record<ChangedFile["kind"], string> = { created: "new", edited: "edited", deleted: "deleted" };

/** Files the work changed with the file tools, newest first. A click copies the path. */
export function ChangedFiles(props: { files: ChangedFile[]; notListed: number }) {
  const [copied, flashCopied] = useCopied();
  if (props.files.length === 0) {
    return <p className="text-xs text-fg-muted">None yet.</p>;
  }
  return (
    <>
      <ul className="space-y-0.5" aria-label="Changed files">
        {props.files.map((f) => (
          <li key={f.path}>
            <Tip content="Copy the path">
              <button
                type="button"
                data-path={f.path}
                onClick={() => {
                  void copy(f.path).then(
                    () => flashCopied(f.path),
                    () => flashCopied(null),
                  );
                }}
                className="group flex w-full items-start gap-2 rounded px-1 py-0.5 text-left hover:bg-bg-muted"
              >
                <span
                  className={
                    "mt-0.5 w-12 shrink-0 text-xs " +
                    (f.kind === "deleted" ? "text-danger" : f.kind === "created" ? "text-success" : "text-fg-muted")
                  }
                >
                  {KIND[f.kind]}
                </span>
                <span className="min-w-0 flex-1 font-mono text-xs break-all">{f.shown}</span>
                <span className="inline-flex shrink-0 items-center gap-1 text-xs text-fg-muted">
                  <CopyMark
                    copied={copied === f.path}
                    size={12}
                    className={copied === f.path ? "" : "opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100"}
                  />
                  {copied === f.path && "copied"}
                </span>
              </button>
            </Tip>
          </li>
        ))}
      </ul>
      {props.notListed > 0 && (
        <p className="mt-1 text-xs text-fg-muted">
          {props.notListed === 1 ? "One earlier file is" : `${props.notListed} earlier files are`} not listed.
        </p>
      )}
    </>
  );
}

function verdict(c: TaskCheck): { label: string; tone: string; icon: ReactNode } {
  if (!c.finished) {
    return { label: "did not finish", tone: "text-warning", icon: <CircleSlash size={14} aria-hidden /> };
  }
  if (c.passed) {
    return { label: "passed", tone: "text-success", icon: <DoneMark size={14} /> };
  }
  return {
    label: c.exitCode !== null ? `failed (exit code ${c.exitCode})` : "failed",
    tone: "text-danger",
    icon: <FailedMark size={14} />,
  };
}

/** Tests, builds, lints and type checks that ran, the most recent first. */
export function Checks(props: { checks: TaskCheck[] }) {
  if (props.checks.length === 0) {
    return <p className="text-xs text-fg-muted">None yet.</p>;
  }
  return (
    <ul className="space-y-1.5" aria-label="Checks">
      {props.checks.map((c) => {
        const v = verdict(c);
        return (
          <li key={c.command} data-check-passed={c.passed} className="text-xs">
            <div className="flex items-start gap-2">
              <span className={"mt-0.5 shrink-0 " + v.tone}>{v.icon}</span>
              <span className="min-w-0 flex-1">
                <code className="font-mono break-all">{c.command}</code>
                <span className={"ml-1.5 font-medium " + v.tone}>{v.label}</span>
                <span className="ml-1.5 text-fg-muted">{when(c.at)}</span>
              </span>
            </div>
            {c.summary && <p className="mt-0.5 ml-6 break-words whitespace-pre-wrap text-fg-muted">{c.summary}</p>}
          </li>
        );
      })}
    </ul>
  );
}
