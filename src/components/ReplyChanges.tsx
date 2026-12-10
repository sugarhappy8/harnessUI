import { useRef, useState, type ReactNode } from "react";
import { AlertDialog } from "radix-ui";
import { Undo2 } from "lucide-react";
import * as ipc from "../lib/ipc";
import { AGAIN, UNDO } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import type { ChangedFile, OtherChange, ReplyChanges } from "../lib/types";
import { CARD_BUTTON } from "./studio/styles";

// [0.4.0 B1] What a reply changed in files, under the reply: the row with "Undo file changes",
// the list its question shows, and the question before Regenerate or Edit and resend runs over
// a reply that changed files. Paths come from the app already made visible (`visible` in the
// Rust DTO), so they are shown as they are.

function folderOf(f: ChangedFile): string {
  return f.name !== "" && f.path.endsWith(f.name) ? f.path.slice(0, f.path.length - f.name.length) : "";
}

function phrase(f: ChangedFile): string {
  if (f.change === "created") return UNDO.created;
  if (!f.copy) return UNDO.noCopy;
  return f.change === "edited" ? UNDO.edited : UNDO.deleted;
}

/** The files, each with its name, its folder and (`withPhrase`) what undoing does to it. */
export function ChangesList(props: { files: ChangedFile[]; others?: OtherChange[]; withPhrase?: boolean }) {
  return (
    <ul className="max-h-60 space-y-1.5 overflow-auto text-left" data-changes-list>
      {props.files.map((f) => (
        <li key={f.path} className="min-w-0">
          <span className="font-medium wrap-anywhere">{f.name}</span>
          {folderOf(f) && (
            <span className="ml-1.5 text-meta text-fg-muted wrap-anywhere" dir="ltr">
              {folderOf(f)}
            </span>
          )}
          {props.withPhrase && <div className="text-meta text-fg-muted">{phrase(f)}</div>}
        </li>
      ))}
      {props.others?.map((o) => (
        <li key={`${o.kind}:${o.path}`} className="min-w-0">
          <span className="wrap-anywhere">{o.path}</span>
          <div className="text-meta text-fg-muted">{o.kind === "folderDeleted" ? UNDO.folderDeleted : UNDO.moved}</div>
        </li>
      ))}
    </ul>
  );
}

/** A question with a list in it: Radix's description is a paragraph, which cannot hold one. */
function ListDialog(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
  title: string;
  children: ReactNode;
  cancelLabel: string;
  actionLabel: string;
  onConfirm(): void;
}) {
  return (
    <AlertDialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
        {/* [0.5.0 E1.1] A column no taller than the window (1rem above and below): the title and the
            two buttons keep their height, and what is between them (the words and the list) gives
            way, the list first (it may be shorter than its own 15rem cap, and scrolls). At 150% in
            the smallest window (320 px high for the page) ten files made the box 420 px, and Undo
            changes was under the window's edge. */}
        <AlertDialog.Content className="fixed top-1/2 left-1/2 flex max-h-[calc(100vh-2rem)] w-[28rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop">
          <AlertDialog.Title className="shrink-0 text-base font-semibold">{props.title}</AlertDialog.Title>
          <AlertDialog.Description asChild>
            <div className="mt-2 flex min-h-0 flex-col gap-2 overflow-y-auto">{props.children}</div>
          </AlertDialog.Description>
          <div className="mt-4 flex shrink-0 justify-end gap-2">
            <AlertDialog.Cancel className="rounded-md border border-border px-3 py-1.5 hover:bg-bg-muted">
              {props.cancelLabel}
            </AlertDialog.Cancel>
            <AlertDialog.Action
              onClick={() => {
                if (props.open) props.onConfirm();
              }}
              className="btn-primary rounded-md px-3 py-1.5 font-medium"
            >
              {props.actionLabel}
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/** Under the last message of a reply that changed files: how many, and Undo file changes. */
export function ReplyChangesRow(props: {
  chatId: number;
  firstMessageId: number;
  changes: ReplyChanges;
  /** The reply ran commands (which cannot be undone). */
  ranCommands: boolean;
  /** A reply is being written: nothing is undone meanwhile. */
  busy: boolean;
}) {
  const { changes } = props;
  const openChat = useApp((s) => s.openChat);
  const showError = useApp((s) => s.showError);
  const [asking, setAsking] = useState(false);
  const [working, setWorking] = useState(false);
  const [line, setLine] = useState<string | null>(null);
  const pending = changes.files.filter((f) => !f.undone);
  const done = changes.undone || pending.length === 0;

  const undo = () => {
    setWorking(true);
    ipc
      .undoReplyChanges(props.chatId, props.firstMessageId)
      .then(async (report) => {
        setLine(UNDO.report(report));
        await openChat(props.chatId);
      })
      .catch((err: unknown) => showError(toErrorInfo(err)))
      .finally(() => setWorking(false));
  };

  return (
    <div data-reply-changes className="flex flex-wrap items-center gap-x-3 gap-y-1 text-meta text-fg-muted">
      {changes.files.length === 0 ? (
        <>
          <span>{UNDO.othersOnly(changes.others.length)}</span>
          <div className="basis-full">
            <ChangesList files={[]} others={changes.others} />
          </div>
        </>
      ) : done ? (
        <span>{UNDO.undone}</span>
      ) : (
        <>
          <span>{UNDO.summary(pending.length)}</span>
          <button
            type="button"
            disabled={props.busy || working}
            onClick={() => setAsking(true)}
            className={`${CARD_BUTTON} inline-flex items-center gap-1.5`}
          >
            <Undo2 size={13} aria-hidden />
            {UNDO.button}
          </button>
        </>
      )}
      {line && <span role="status">{line}</span>}
      <ListDialog
        open={asking}
        onOpenChange={setAsking}
        title={UNDO.title}
        cancelLabel={UNDO.keep}
        actionLabel={UNDO.confirm}
        onConfirm={undo}
      >
        <p>{UNDO.intro}</p>
        <ChangesList files={pending} others={changes.others} withPhrase />
        {props.ranCommands && <p className="text-fg-muted">{UNDO.commands}</p>}
      </ListDialog>
    </div>
  );
}

/** The question before a reply is run again over files it changed. */
export function AgainDialog(props: {
  kind: "regenerate" | "edit";
  files: ChangedFile[];
  others: OtherChange[];
  commands: number;
  onAnswer(proceed: boolean): void;
}) {
  const regenerate = props.kind === "regenerate";
  // The action answers yes, and then closes the dialog, which would answer no: the first one counts.
  const answered = useRef(false);
  const answer = (proceed: boolean) => {
    if (answered.current) return;
    answered.current = true;
    props.onAnswer(proceed);
  };
  return (
    <ListDialog
      open
      onOpenChange={(open) => {
        if (!open) answer(false);
      }}
      title={regenerate ? AGAIN.titleRegenerate : AGAIN.titleEdit}
      cancelLabel={AGAIN.cancel}
      actionLabel={regenerate ? AGAIN.runRegenerate : AGAIN.runEdit}
      onConfirm={() => answer(true)}
    >
      <p>{regenerate ? AGAIN.bodyRegenerate : AGAIN.bodyEdit}</p>
      {props.files.length > 0 && (
        <>
          <p>{AGAIN.filesIntro(props.files.length)}</p>
          <ChangesList files={props.files} />
        </>
      )}
      {props.others.length > 0 && (
        <>
          <p>{AGAIN.othersIntro}</p>
          <ChangesList files={[]} others={props.others} />
        </>
      )}
      {props.commands > 0 && <p className="text-fg-muted">{AGAIN.commands(props.commands)}</p>}
      <p className="text-fg-muted">{AGAIN.tip}</p>
    </ListDialog>
  );
}
