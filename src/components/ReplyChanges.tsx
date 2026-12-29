import { useEffect, useRef, useState, type ReactNode } from "react";
import { AlertDialog, Dialog } from "radix-ui";
import { FileText, Redo2, Undo2 } from "lucide-react";
import * as ipc from "../lib/ipc";
import { AGAIN, UNDO } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import type { ChangedFile, OtherChange, ReplyChanges } from "../lib/types";
import { Changing } from "./light/Changing";
import { SkeletonLines } from "./light/Skeleton";
import { CARD_BUTTON } from "./studio/styles";

// [0.4.0 B1 / 0.5.0 B8] What a reply changed in files, under the reply: a compact card with
// file names on one line, Undo on the right, 30-second Redo after Undo, and read-only View
// changes diff dialog. Paths come from the app already made visible (`visible` in the Rust DTO).

const REDO_WINDOW_MS = 30_000;

/** Module-level map of `<chatId>:<firstMessageId>` -> epoch ms deadline so Redo stays offered
 *  for 30 s even when Undo reloads the chat via `openChat`. Never persisted to disk. */
const redoDeadlines = new Map<string, number>();

/** Test-only helper to clear in-memory Redo deadlines between tests. */
export function _resetRedoDeadlinesForTest() {
  redoDeadlines.clear();
}

function redoKey(chatId: number, firstMessageId: number): string {
  return `${chatId}:${firstMessageId}`;
}

function folderOf(f: ChangedFile): string {
  return f.name !== "" && f.path.endsWith(f.name) ? f.path.slice(0, f.path.length - f.name.length) : "";
}

function phrase(f: ChangedFile): string {
  if (f.change === "created") return UNDO.created;
  if (!f.copy) return UNDO.noCopy;
  return f.change === "edited" ? UNDO.edited : UNDO.deleted;
}

function diffErrorText(code: string, fallback: string): string {
  switch (code) {
    case "diff_not_text":
      return UNDO.notText;
    case "diff_changed_since":
      return UNDO.diffChanged;
    case "diff_no_copy":
      return UNDO.diffNoCopy;
    case "diff_too_large":
      return UNDO.diffTooLarge;
    default:
      return fallback || UNDO.diffNoCopy;
  }
}

/** The files, each with its name, its folder and (`withPhrase`) what undoing does to it. */
export function ChangesList(props: { files: ChangedFile[]; others?: OtherChange[]; withPhrase?: boolean }) {
  return (
    <ul
      className={`max-h-60 space-y-1.5 overflow-auto text-left ${props.files.length > 6 ? "fade-foot pb-6" : ""}`}
      data-changes-list
    >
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
          <AlertDialog.Title className="shrink-0 text-title">{props.title}</AlertDialog.Title>
          <AlertDialog.Description asChild>
            <div className="mt-2 flex min-h-0 flex-col gap-2 overflow-y-auto">{props.children}</div>
          </AlertDialog.Description>
          <div className="mt-4 flex shrink-0 justify-end gap-2">
            <AlertDialog.Cancel className="raised rounded-lg px-3 py-1.5">
              {props.cancelLabel}
            </AlertDialog.Cancel>
            <AlertDialog.Action
              onClick={() => {
                if (props.open) props.onConfirm();
              }}
              className="btn-primary rounded-lg px-3 py-1.5 font-medium"
            >
              {props.actionLabel}
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

type DiffEntry =
  | { kind: "loading" }
  | { kind: "ok"; text: string }
  | { kind: "error"; message: string };

/** Read-only dialog showing unified diffs for each file changed in the reply (0.6.5 B8.4). */
function DiffDialog(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
  chatId: number;
  firstMessageId: number;
  files: ChangedFile[];
}) {
  const [diffs, setDiffs] = useState<Record<string, DiffEntry>>({});
  const diffScope = `${props.chatId}:${props.firstMessageId}:`;

  useEffect(() => {
    if (!props.open) return;
    let alive = true;

    for (const f of props.files) {
      const cacheKey = `${diffScope}${f.path}`;
      ipc
        .replyChangeDiff(props.chatId, props.firstMessageId, f.path)
        .then((text) => {
          if (alive) setDiffs((prev) => ({ ...prev, [cacheKey]: { kind: "ok", text } }));
        })
        .catch((err: unknown) => {
          if (!alive) return;
          const info = toErrorInfo(err);
          setDiffs((prev) => ({
            ...prev,
            [cacheKey]: { kind: "error", message: diffErrorText(info.code, info.message) },
          }));
        });
    }
    return () => {
      alive = false;
    };
  }, [props.open, props.chatId, props.firstMessageId, props.files, diffScope]);

  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content className="fixed top-1/2 left-1/2 flex max-h-[calc(100vh-2rem)] w-[42rem] max-w-[94vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop">
          <Dialog.Title className="shrink-0 text-title">{UNDO.diffTitle}</Dialog.Title>
          <div className="mt-3 min-h-0 flex-1 space-y-3 overflow-y-auto fade-foot pb-6">
            {props.files.map((f) => {
              const entry = diffs[`${diffScope}${f.path}`] ?? { kind: "loading" };
              return (
                <section key={f.path} className="space-y-1">
                  <div className="flex flex-wrap items-baseline gap-x-2 text-xs">
                    <span className="font-medium wrap-anywhere">{f.name}</span>
                    {folderOf(f) && (
                      <span className="text-fg-muted wrap-anywhere" dir="ltr">
                        {folderOf(f)}
                      </span>
                    )}
                  </div>
                  {entry.kind === "loading" && <SkeletonLines lines={3} className="py-2" />}
                  {entry.kind === "error" && (
                    <p className="text-xs text-fg-muted">{entry.message}</p>
                  )}
                  {entry.kind === "ok" && (
                    <pre
                      className="niche max-h-60 overflow-auto rounded-lg p-2.5 font-mono text-xs whitespace-pre"
                      dir="ltr"
                    >
                      {entry.text}
                    </pre>
                  )}
                </section>
              );
            })}
          </div>
          <div className="mt-4 flex shrink-0 justify-end">
            <button
              type="button"
              onClick={() => props.onOpenChange(false)}
              className="raised rounded-lg px-3 py-1.5"
            >
              {UNDO.close}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** Under the last message of a reply that changed files: card with file names, View changes,
 *  Undo, and 30-second Redo after Undo (0.6.5 B8). */
export function ReplyChangesRow(props: {
  chatId: number;
  firstMessageId: number;
  changes: ReplyChanges;
  /** The reply ran commands (which cannot be undone). */
  ranCommands: boolean;
  /** A reply is being written: nothing is undone or redone meanwhile. */
  busy: boolean;
}) {
  const { changes } = props;
  const openChat = useApp((s) => s.openChat);
  const showError = useApp((s) => s.showError);
  const [asking, setAsking] = useState(false);
  const [viewingDiff, setViewingDiff] = useState(false);
  const [working, setWorking] = useState(false);
  const [line, setLine] = useState<string | null>(null);
  const key = redoKey(props.chatId, props.firstMessageId);

  const [redoDeadline, setRedoDeadline] = useState<number | null>(() => {
    const existing = redoDeadlines.get(key);
    return existing && existing > Date.now() ? existing : null;
  });

  // Keep deadline aligned across key/state changes and hide Redo automatically once 30s elapses.
  useEffect(() => {
    const existing = redoDeadlines.get(key) ?? null;
    const active = existing !== null && existing > Date.now() ? existing : null;
    if (active === null) {
      redoDeadlines.delete(key);
    }
    const syncTimer = window.setTimeout(() => {
      setRedoDeadline(active);
    }, 0);
    if (active === null) {
      return () => window.clearTimeout(syncTimer);
    }
    const remaining = Math.max(0, active - Date.now());
    const expireTimer = window.setTimeout(() => {
      redoDeadlines.delete(key);
      setRedoDeadline(null);
    }, remaining);
    return () => {
      window.clearTimeout(syncTimer);
      window.clearTimeout(expireTimer);
    };
  }, [key, changes.undone, redoDeadline]);

  const pending = changes.files.filter((f) => !f.undone);
  const done = changes.undone || pending.length === 0;
  // Also after an Undo that had to leave a file alone: what it did put back can be redone.
  const canRedo = redoDeadline !== null && (done || changes.files.some((f) => f.undone));

  /** Draws the chat again with what the files are now, unless another chat was opened meanwhile. */
  const reload = async () => {
    if (useApp.getState().activeChatId === props.chatId) await openChat(props.chatId);
  };

  const undo = () => {
    setWorking(true);
    ipc
      .undoReplyChanges(props.chatId, props.firstMessageId)
      .then(async (report) => {
        const deadline = Date.now() + REDO_WINDOW_MS;
        redoDeadlines.set(key, deadline);
        setRedoDeadline(deadline);
        setLine(UNDO.report(report));
        await reload();
      })
      .catch((err: unknown) => showError(toErrorInfo(err)))
      .finally(() => setWorking(false));
  };

  const redo = () => {
    setWorking(true);
    ipc
      .redoReplyChanges(props.chatId, props.firstMessageId)
      .then(async (report) => {
        redoDeadlines.delete(key);
        setRedoDeadline(null);
        setLine(UNDO.redoReport(report));
        await reload();
      })
      .catch((err: unknown) => showError(toErrorInfo(err)))
      .finally(() => setWorking(false));
  };

  // Replies that only moved items or removed folders keep the plain line (B8.1).
  if (changes.files.length === 0) {
    return (
      <div data-reply-changes className="flex flex-wrap items-center gap-x-3 gap-y-1 text-meta text-fg-muted">
        <span>{UNDO.othersOnly(changes.others.length)}</span>
        <div className="basis-full">
          <ChangesList files={[]} others={changes.others} />
        </div>
      </div>
    );
  }

  const displayFiles = done ? changes.files : pending;
  const namesLine = displayFiles.map((f) => f.name).join(", ");
  const fullPathsTitle = displayFiles.map((f) => f.path).join("\n");

  return (
    <div data-reply-changes className="space-y-1">
      <div
        data-reply-changes-card
        className="flex flex-wrap items-center gap-x-2.5 gap-y-1.5 niche rounded-xl px-3 py-2 text-meta text-fg-muted"
      >
        <span className="inline-flex shrink-0 items-center gap-1.5 font-medium text-fg">
          <FileText size={14} className="shrink-0 text-fg-muted" aria-hidden />
          <Changing value={done ? UNDO.undoneShort : UNDO.changed(pending.length)} />
        </span>
        <span
          className="min-w-0 flex-1 truncate text-fg-muted"
          title={fullPathsTitle} // title: shows the whole cut-off name
          data-reply-changes-names
        >
          {namesLine}
        </span>
        <div className="ml-auto flex shrink-0 items-center gap-2">
          <button
            type="button"
            onClick={() => setViewingDiff(true)}
            className="text-xs text-fg-muted underline-offset-2 hover:text-fg hover:underline"
          >
            {UNDO.viewChanges}
          </button>
          {canRedo && (
            <button
              type="button"
              disabled={props.busy || working}
              onClick={redo}
              className={`${CARD_BUTTON} inline-flex items-center gap-1.5`}
            >
              <Redo2 size={13} aria-hidden />
              {UNDO.redo}
            </button>
          )}
          {!done && (
            <button
              type="button"
              disabled={props.busy || working}
              onClick={() => setAsking(true)}
              className={`${CARD_BUTTON} inline-flex items-center gap-1.5`}
            >
              <Undo2 size={13} aria-hidden />
              {UNDO.button}
            </button>
          )}
        </div>
      </div>
      {line && (
        <div role="status" className="enter-fade text-meta text-fg-muted">
          {line}
        </div>
      )}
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
      <DiffDialog
        open={viewingDiff}
        onOpenChange={setViewingDiff}
        chatId={props.chatId}
        firstMessageId={props.firstMessageId}
        files={changes.files}
      />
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
