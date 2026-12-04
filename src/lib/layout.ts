// The room the chat's column has beside the chat list and the Panel (Task WW4). The chat list
// (Sidebar.tsx, `w-64`) and the Panel (Workbench.tsx, `w-[min(46vw,44rem)] min-w-80`) take
// their widths from these numbers; layout.test.ts pins that their classes still say them.

/** The chat list's width: 16rem. */
export const CHAT_LIST_WIDTH = 256;

/** The narrowest the chat's column may be beside the chat list and the Panel: a tool card, the
 *  message box and its buttons fit in it. */
export const MIN_CHAT_COLUMN = 360;

/** How long the window's size must stay still before the room beside the Panel is measured again
 *  (Task WW5): once a person stops dragging its edge, not on every pixel. */
export const RESIZE_SETTLE_MS = 150;

/** The Panel's width in a window `width` wide: 46 % of the window, at most 44rem, at least 20rem. */
export function panelWidth(width: number): number {
  return Math.max(320, Math.min(0.46 * width, 704));
}

/** Whether a window `width` wide keeps the chat's column at least `MIN_CHAT_COLUMN` wide beside
 *  both the chat list and the Panel. */
export function listFitsBesidePanel(width: number): boolean {
  return width - CHAT_LIST_WIDTH - panelWidth(width) >= MIN_CHAT_COLUMN;
}
