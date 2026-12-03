// The class strings the chat's message box and its messages share (0.3.0 Tasks C2 and C3), so
// what is attached to a message looks the same in the box, in the edit box and on the page.

import { FOCUS_RING } from "./ui/styles";

/** A file or a mention attached to a message: a chip. */
export const ATTACHMENT_CHIP =
  "inline-flex max-w-full items-center gap-1.5 rounded-full border border-border bg-surface px-2.5 py-1 text-xs";

/** A chip's own Remove. */
export const CHIP_REMOVE = `-mr-1 grid size-4 shrink-0 place-items-center rounded-full text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`;

/** Remove on an attached picture, at its top right corner. */
export const PICTURE_REMOVE = `absolute -top-1.5 -right-1.5 grid size-5 place-items-center rounded-full border border-border bg-surface text-fg-muted shadow-soft hover:text-fg ${FOCUS_RING}`;
