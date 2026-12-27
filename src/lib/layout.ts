// The room the chat's column has beside the chat list and the Panel (Task WW4). The chat list
// (Sidebar.tsx, `w-64`) and the Panel (Workbench.tsx, `w-[min(46vw,44rem)] min-w-80`) take
// their widths from these numbers; layout.test.ts pins that their classes still say them.
//
// The numbers are pixels at the 100% Text size. Those classes are in rem, which Settings → General
// → Text size changes: at 150% the list is 384 px wide. A window is then as narrow for them as one
// zoomed to 150%, so its width is measured against them with `pageWidth`.

/** How much Text size enlarges a rem: 1.5 at 150%. 1 where the page cannot tell. */
function textScale(): number {
  const size = getComputedStyle(document.documentElement).fontSize;
  const px = size.endsWith("px") ? parseFloat(size) : 16;
  return px > 0 ? px / 16 : 1;
}

/** The window's width in this file's pixels: 800 for a 1200 px window at the 150% Text size. */
export function pageWidth(): number {
  return window.innerWidth / textScale();
}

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

/** [0.5.0 E1.1] The window width under which the Panel (at its narrowest, 20rem) and a
 *  `MIN_CHAT_COLUMN` column no longer fit side by side: 680 px, 42.5rem. Under it the Panel covers
 *  the chat (Workbench.tsx) instead of squeezing it, where the chat's header was cut off at the
 *  Panel's edge. Like `listFitsAlone`, only a zoomed window, or one with larger text, is ever this
 *  narrow. */
export const PANEL_COVERS_BELOW = 320 + MIN_CHAT_COLUMN;

/** [0.5.0 E1.1] The media query the page reads for it (usePanelCovers): the Panel covers the chat
 *  and the chat under it is made inert from the same width. A media query's rem is 16 px whatever
 *  the Text size, so that is in the number. */
export function panelCoversQuery(): string {
  return `(width < ${(PANEL_COVERS_BELOW / 16) * textScale()}rem)`;
}

/** [0.5.0 E1.1] Whether a window `width` wide keeps the chat's column at least `MIN_CHAT_COLUMN`
 *  wide beside the chat list alone: from 616 px. `width` is the page's own (`pageWidth`), which a
 *  zoom shrinks: the smallest window, 720 px, is 480 px at 150%, and 576 px at 125%. At
 *  100% the window is never narrower than 720 px, so this is only ever false in a zoomed window.
 *  B1.2 (docs/dev/0.5.0/chat-design.md) folds the list under `LIST_FOLD_WIDTH` = 800 px, which
 *  includes every width this one folds for. */
export function listFitsAlone(width: number): boolean {
  return width - CHAT_LIST_WIDTH >= MIN_CHAT_COLUMN;
}

/** [0.5.0 B1.2] Under this window width (800 px) the chat list folds by itself so the chat, Studio
 *  and Voice keep room for their content. */
export const LIST_FOLD_WIDTH = 800;

/** [0.5.0 B1.2] Whether the chat list fits in a window `width` wide: 800 px or more, and 0 (not
 *  laid out yet, so the list never starts folded in a normal window whose first frame reported 0). */
export function listFitsWindow(width: number): boolean {
  return width === 0 || width >= LIST_FOLD_WIDTH;
}

/** [0.5.0 E1.1] Whether a window `width` wide is too narrow for the chat list and a column beside
 *  it, as the app measures it: `listFitsAlone` for a width it has, and not narrow for one it has not
 *  (0). The main window is made hidden, and a webview that has not been laid out may report no width
 *  for its first frame: the list then starts folded and, as a resize never shows it, stays folded.
 *  A real width, which a resize delivers once there is one, decides. */
export function tooNarrowForList(width: number): boolean {
  return width > 0 && !listFitsAlone(width);
}
