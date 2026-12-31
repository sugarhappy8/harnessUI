import { AlertDialog } from "radix-ui";
import { STUDIO_REMIX } from "../../../lib/words";
import { FOCUS_RING } from "../../ui/styles";

// [1.1.0 V8] Before something would leave a visual bible's changes behind: save them first, let
// them go, or stay. Three answers, so this is not ConfirmDialog.

const QUIET = `rounded-md border border-border px-3 py-1.5 hover:bg-bg-muted disabled:opacity-60 ${FOCUS_RING}`;

export function BibleQuestion(props: {
  open: boolean;
  /** The project whose visual bible has the changes; kept while the closed dialog fades out. */
  project: string;
  /** A save is running: nothing else can be answered until it ends. */
  saving: boolean;
  /** Where the focus goes back to once it closes. */
  back: HTMLElement | null;
  onStay(): void;
  onDiscard(): void;
  onSave(): void;
}) {
  return (
    <AlertDialog.Root
      open={props.open}
      onOpenChange={(open) => {
        if (!open && !props.saving) props.onStay();
      }}
    >
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
        <AlertDialog.Content
          className="fixed top-1/2 left-1/2 w-[26rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop"
          onEscapeKeyDown={(e) => {
            if (props.saving) e.preventDefault();
          }}
          onCloseAutoFocus={(e) => {
            e.preventDefault();
            props.back?.focus();
          }}
        >
          <AlertDialog.Title className="text-title">{STUDIO_REMIX.bibleQuestion}</AlertDialog.Title>
          <AlertDialog.Description className="mt-2 break-words text-fg-muted">
            {STUDIO_REMIX.bibleQuestionBody(props.project)}
          </AlertDialog.Description>
          <div className="mt-4 flex flex-wrap justify-end gap-2">
            <AlertDialog.Cancel disabled={props.saving} className={QUIET}>
              {STUDIO_REMIX.bibleStay}
            </AlertDialog.Cancel>
            <button type="button" disabled={props.saving} onClick={props.onDiscard} className={QUIET}>
              {STUDIO_REMIX.bibleDiscard}
            </button>
            <button
              type="button"
              disabled={props.saving}
              onClick={props.onSave}
              className="btn-primary rounded-md px-3 py-1.5 font-medium"
            >
              {STUDIO_REMIX.bibleSave}
            </button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
