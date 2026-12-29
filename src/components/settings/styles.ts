import { FOCUS_RING } from "../ui/styles";

/** The main action of a part of a page, as high as the quiet button beside it. */
export const MAIN_BUTTON = `btn-primary min-h-[2.125rem] rounded-lg px-3 py-1.5 text-sm font-medium ${FOCUS_RING}`;

/** A small button on a card's line or beside a heading. */
export const LINE_BUTTON = `raised inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs disabled:opacity-60 ${FOCUS_RING}`;

/** The answer that deletes, in a question on the page itself. */
export const DANGER_BUTTON = `min-h-[2.125rem] rounded-lg bg-danger px-3 py-1.5 text-sm font-medium text-danger-fg hover:bg-danger-hover disabled:opacity-60 ${FOCUS_RING}`;
