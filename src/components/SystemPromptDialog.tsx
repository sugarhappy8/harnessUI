import { useState } from "react";
import { Dialog } from "radix-ui";
import { X } from "lucide-react";

export function SystemPromptDialog(props: {
  open: boolean;
  initial: string;
  onOpenChange: (open: boolean) => void;
  onSave: (text: string | null) => void;
}) {
  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        {/* [0.5.0 E1.1] A column no taller than the window (1rem above and below): the title and
            the two buttons keep their height and the text box gives way, to 5rem at the least, so
            at 150% in the smallest window (320 px high for the page) none of them is cut off. */}
        <Dialog.Content className="fixed top-1/2 left-1/2 flex max-h-[calc(100vh-2rem)] w-[40rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface p-5 shadow-pop">
          <div className="mb-3 flex shrink-0 items-center justify-between">
            <Dialog.Title className="font-semibold">System prompt for this chat</Dialog.Title>
            <Dialog.Close aria-label="Close" className="text-fg-muted hover:text-fg">
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="mb-2 shrink-0 text-sm text-fg-muted">
            Instructions the model sees before every message in this chat. Leave empty for the
            default from Settings → General.
          </Dialog.Description>
          <PromptForm {...props} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** The text and its two buttons. On the page only while the dialog is open, so each opening starts
 *  from the open chat's own prompt, never from what an earlier opening left. */
function PromptForm(props: {
  initial: string;
  onOpenChange: (open: boolean) => void;
  onSave: (text: string | null) => void;
}) {
  const [text, setText] = useState(props.initial);
  return (
    <>
      <textarea
        aria-label="System prompt"
        value={text}
        onChange={(e) => setText(e.target.value)}
        rows={12}
        className="min-h-20 w-full rounded-md border border-border bg-bg-subtle p-3 font-mono text-[0.8125rem]"
      />
      <div className="mt-3 flex shrink-0 justify-end gap-2">
        <Dialog.Close className="rounded-md border border-border px-3 py-1.5 text-sm">Cancel</Dialog.Close>
        <button
          type="button"
          className="rounded-md bg-accent px-3 py-1.5 text-sm text-accent-fg"
          onClick={() => {
            props.onSave(text.trim() ? text : null);
            props.onOpenChange(false);
          }}
        >
          Save
        </button>
      </div>
    </>
  );
}
