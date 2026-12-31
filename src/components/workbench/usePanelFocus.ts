// [1.1.0 V7] The focus stays in the Workbench panel. A control that has it can go away (an edit is
// left, a pin is unpinned, a dialog closes) or be turned off (while its change is saved): the focus
// then fell to the page, where Esc stops the reply and the panel stays open. A dialog over the panel,
// the panel's own or one opened by its key (Settings, the command palette), gives the focus back to the
// control that had it before. For a control that is gone or off, the nearest part of the panel around
// it takes it, as EngineLine's line does: a second Enter presses nothing, Tab goes on from there, and
// Esc there leaves the edit it is in, or closes the panel.
import { useCallback, useEffect, useRef, type FocusEvent, type RefObject } from "react";
import { flushSync } from "react-dom";
import { ignoreHeldKeys } from "../ui/heldKeys";
import { focusQuietly } from "../ui/quietFocus";

/** A dialog over the page, until it is off it: one that closes keeps the focus while it fades out. Not
 *  a popover beside its button (`data-side`), which a click elsewhere closes, nor the approval card,
 *  an alertdialog in the chat's flow. */
const DIALOG = '[role="dialog"][data-state]:not([data-side]), [role="alertdialog"][data-state]';

let asked = false;

/** Opens the panel with `open` and gives it the focus, for a control that the panel takes the place of. */
export function openWithFocus(open: () => void) {
  asked = true;
  try {
    // The panel reads it as it opens, before this returns.
    flushSync(open);
  } finally {
    asked = false;
  }
}

/** Whether `openWithFocus` is opening the panel, and not the model or a control that keeps the focus. */
export const isFocusAsked = () => asked;

const isLost = (el: Element) => !el.isConnected || el.matches(":disabled");

/** For the panel's own element, on the page while `shown`: its `onFocus` and `onBlur`. */
export function usePanelFocus(panel: RefObject<HTMLElement | null>, shown: boolean) {
  /** What had the focus last, in the panel or in a dialog it opened, until something else took it. */
  const last = useRef<HTMLElement | null>(null);
  /** The last control in the panel itself, and what is around it, up to the panel. */
  const place = useRef<HTMLElement[]>([]);
  /** A dialog was over the page when this was last looked at. */
  const under = useRef(false);

  const keep = useCallback(() => {
    const was = last.current;
    const now = document.activeElement;
    const over = document.querySelector(DIALOG) !== null;
    const uncovered = under.current && !over;
    under.current = over;
    if (was === null || over || (now === was && !isLost(was))) return;
    last.current = null;
    // Something else took it: it stays there. So it does where it was let go of (a click on the chat's
    // words), which is not a dialog that took it and is gone.
    if (now !== was && now !== null && now !== document.body) return;
    if (!isLost(was) && !uncovered) return;
    for (const el of place.current) {
      if (isLost(el)) continue;
      // A part that is no control takes the focus only with a tabindex.
      if (el.tabIndex < 0) el.tabIndex = -1;
      focusQuietly(el, { preventScroll: true });
      if (document.activeElement === el) break;
    }
    // The Enter that answered a dialog can still be held on the button that opened it.
    ignoreHeldKeys();
  }, []);

  useEffect(() => {
    if (!shown || !panel.current) return;
    const watch = new MutationObserver(keep);
    watch.observe(panel.current, { childList: true, subtree: true, attributeFilter: ["disabled"] });
    // A dialog goes from here.
    watch.observe(document.body, { childList: true });
    return () => watch.disconnect();
  }, [panel, shown, keep]);

  return {
    // React passes on the events of the dialogs and menus the panel opened too, which are elsewhere on
    // the page: they leave the place in the panel as it was.
    onFocus: (e: FocusEvent<HTMLElement>) => {
      const box = e.currentTarget;
      last.current = e.target;
      if (!box.contains(e.target)) return;
      place.current = [];
      for (let el: HTMLElement | null = e.target; el; el = el === box ? null : el.parentElement) place.current.push(el);
    },
    // Once the focus is where it was going.
    onBlur: () => queueMicrotask(keep),
  };
}
