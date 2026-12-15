// The class strings the chat's message box and its messages share (0.3.0 Tasks C2 and C3), so
// what is attached to a message looks the same in the box, in the edit box and on the page.

import { COMPOSER_CHIP } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";

/** [0.5.0 B12] Comfortable reading width for the chat column, its notices, the message box, and
 *  the welcome and empty-chat cards (a whole literal so Tailwind finds it). */
export const CHAT_COLUMN = "max-w-[45rem]";

/** [0.5.0 B4.1] A button in the message box's bottom row: a 2rem circle with its icon and, from
 *  44rem of box width, a pill with its word (the box is `@container/box`, Composer.tsx). Each
 *  button adds its own colours. The chip's own `px-2.5` stays in both: the `px-0` that the three
 *  buttons added never took effect. */
export const BOX_CHIP = `${COMPOSER_CHIP} w-8 justify-center @min-[44rem]/box:w-auto`;

/** Its word, drawn from the same 44rem. Hidden, it takes no room and leaves no gap. */
export const BOX_CHIP_WORD = "hidden @min-[44rem]/box:inline";

/** Dictate's icon slot: no box in the circle (the icon is the chip's own child, as on Attach and
 *  Talk); from 44rem a 16 px box, so the 13 px Square holds the width of the 16 px Mic. */
export const BOX_CHIP_ICON =
  "contents @min-[44rem]/box:grid @min-[44rem]/box:size-4 @min-[44rem]/box:shrink-0 " +
  "@min-[44rem]/box:place-items-center";

/** [0.5.0 B4.3] The hint under the box: one line from 36rem of box width; under it, the 0.3.0
 *  wrap (centred, even lines). */
export const BOX_HINT =
  "mt-1.5 px-3 text-center text-balance text-meta @min-[36rem]/box:flex " +
  "@min-[36rem]/box:justify-center @min-[36rem]/box:whitespace-nowrap";

/** Its first part (Enter ..., or the Talk panel's line): cut with an ellipsis when it must. */
export const BOX_HINT_START = "min-w-0 @min-[36rem]/box:truncate";

/** Its end (what the approval mode means): never shrunk. */
export const BOX_HINT_END = "@min-[36rem]/box:shrink-0 @min-[36rem]/box:pl-1";

/** A file or a mention attached to a message: a chip. */
export const ATTACHMENT_CHIP =
  "inline-flex max-w-full items-center gap-1.5 rounded-full border border-border bg-surface px-2.5 py-1 text-xs";

/** A chip's own Remove. */
export const CHIP_REMOVE = `-mr-1 grid size-4 shrink-0 place-items-center rounded-full text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`;

/** Remove on an attached picture, at its top right corner. */
export const PICTURE_REMOVE = `absolute -top-1.5 -right-1.5 grid size-5 place-items-center rounded-full border border-border bg-surface text-fg-muted shadow-soft hover:text-fg ${FOCUS_RING}`;
