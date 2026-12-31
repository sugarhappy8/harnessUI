// The keyboard back to the chat's message box when nothing else has it: what had it was a dialog, a
// panel or a box that is gone from the page.

/** Whether nothing has the keyboard: the focus fell to the page. */
export function isFocusLost(): boolean {
  return document.activeElement === null || document.activeElement === document.body;
}

/** Sends the keyboard to the chat's message box on the next frame if nothing holds it then. */
export function focusInputIfLost() {
  requestAnimationFrame(() => {
    if (isFocusLost()) window.dispatchEvent(new Event("app:focus-input"));
  });
}
