// [1.1.0 V5] Giving the keyboard back to a control without its hint. A `Tip` shows on focus, for
// who moves the keyboard to a control and wants to know what it is. Focus the app hands back by
// itself (a question was answered) is no such move, and the hint would cover what is beside the
// control: the Model menu's lies over the waiting line under it, on its Cancel.

let quiet = false;

/** Focuses `el`, and the hint of a `Tip` on it stays shut until its next hover or focus. */
export function focusQuietly(el: HTMLElement, options?: FocusOptions) {
  quiet = true;
  try {
    // The focus events run before this returns.
    el.focus(options);
  } finally {
    quiet = false;
  }
}

/** Whether the focus event being handled is `focusQuietly`'s. */
export const isQuietFocus = () => quiet;
