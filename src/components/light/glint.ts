/** Runs a glint once along an element's edge (`.glint` in styles/light.css): the message box, as a
 *  message leaves it. Started again from the beginning if it is still running. */
export function runGlint(el: HTMLElement | null): void {
  if (!el) return;
  delete el.dataset.run;
  // Read the layout once, so taking the mark away and putting it back starts the animation anew.
  void el.offsetWidth;
  el.dataset.run = "";
  // Taken off as it ends, or it would run again whenever its section is shown again.
  el.onanimationend = () => delete el.dataset.run;
}
