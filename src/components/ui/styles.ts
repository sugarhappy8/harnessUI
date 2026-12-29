// The class strings the shared controls draw with. Every control that can take focus uses
// FOCUS_RING, so the app has one focus look (design 10.4).

/** The one focus ring: a 2 px ring in the ring's colour (`--focus-ring` in styles.css, the
 *  theme's focus colour at 80 %, 3:1 against white and the grey since 0.3.0 P1), no outline.
 *  A utility, so it also beats the base `:focus-visible` outline in `styles.css` (a primary
 *  button, whose shadow covers the ring, keeps an outline of its own there). The ring is a
 *  box-shadow, which forced colors (Windows High Contrast) remove, so a focused control also
 *  takes `outline-hidden`: no outline in normal themes, a transparent one there that forced
 *  colors draw. Only on focus, so a control at rest shows none. */
export const FOCUS_RING =
  "outline-none focus-visible:outline-hidden focus-visible:ring-2 focus-visible:ring-focus-ring";

/** The top bar of a section (the chat, Studio, Voice): one height in all three, so the sill, the
 *  line under it that says what the model does, stays where it is when another is opened. It is
 *  the container (`header`) its parts measure themselves by. */
export const SECTION_BAR = "glass sill @container/header z-10 flex min-h-[3.25rem] items-center px-3 py-1.5";

/** [0.3.0 C4] The box every control of the chat's header shares (Thinking, Tools, the folder
 *  chip, the approval mode, System prompt, Panel): 32 pixels high like the model chip beside
 *  them, Studio's top-bar radius, the small words at one weight, the one focus ring. It has no
 *  colour: the header's quiet look is `HEADER_CONTROL`, and a mode's warning or danger look
 *  (Allow all, Full access) goes on this box instead of on that one, because Tailwind orders two
 *  colours of one kind by their names, not by where they are written (`text-fg-muted` beats
 *  `text-danger`, `hover:text-fg` beats `hover:text-danger`). Each control adds its padding. */
export const HEADER_CONTROL_BOX = "flex h-8 shrink-0 items-center gap-1.5 rounded-lg text-sm whitespace-nowrap " + FOCUS_RING;

/** [0.3.0 C4] A control of the chat's header, as Studio's top-bar toggles (studio/TopBar.tsx):
 *  a quiet ghost button, muted words, a grey ground under the pointer. Only a control that holds
 *  a state shows one: pressed (`aria-pressed`), a toggle takes the accent on its ground, its words
 *  and its border if it has one, and no shadow. */
export const HEADER_CONTROL =
  `${HEADER_CONTROL_BOX} text-fg-muted hover:bg-bg-muted hover:text-fg ` +
  "aria-pressed:border-accent/40 aria-pressed:bg-accent/10 aria-pressed:text-accent aria-pressed:shadow-none";

/** A closed select, menu trigger or other field-like button. */
export const FIELD =
  "inline-flex min-h-8 items-center justify-between gap-2 rounded-lg border border-border bg-surface px-2.5 py-1 text-sm " +
  "hover:border-border-strong disabled:opacity-60 data-[placeholder]:text-fg-muted " +
  FOCUS_RING;

/** What a select, menu or tooltip floats in. */
export const POPUP = "z-50 rounded-xl border border-border bg-surface p-1 text-sm text-fg shadow-pop";

/** One row of a select or a menu. */
export const OPTION =
  "relative flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm select-none " +
  "data-[disabled]:text-fg-muted data-[highlighted]:bg-bg-muted " +
  FOCUS_RING;
