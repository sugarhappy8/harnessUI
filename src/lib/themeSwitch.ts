import { move } from "./motion";
import { applyTheme, type ThemeChoice } from "./theme";

/** Every colour on the page changes at once: with their own small transitions left on, hundreds of
 *  them would run, each part of the page at a pace of its own (styles/motion.css). */
function apply(choice: ThemeChoice): void {
  const root = document.documentElement;
  root.dataset.switching = "";
  applyTheme(choice);
  // The colours are taken over before the transitions come back.
  void root.offsetWidth;
  requestAnimationFrame(() => requestAnimationFrame(() => delete root.dataset.switching));
}

/** Changes the theme as a light is switched: the new one is there at once, and the old one's shade
 *  goes from over it in 200 ms. That shade is a picture only: every control under it can be
 *  pressed from the first moment, a second choice too, and an open dialog stays open (a view
 *  transition would take the presses meanwhile, and count one as outside the dialog). */
export function switchTheme(choice: ThemeChoice): void {
  const before = getComputedStyle(document.documentElement).getPropertyValue("--bg").trim();
  apply(choice);
  document.querySelector("[data-theme-shade]")?.remove();
  if (!before || getComputedStyle(document.documentElement).getPropertyValue("--bg").trim() === before) return;
  const shade = document.createElement("div");
  shade.dataset.themeShade = "";
  shade.setAttribute("aria-hidden", "true");
  shade.style.background = before;
  document.body.append(shade);
  const going = move(shade, [{ opacity: 0.7 }, { opacity: 0 }], { ms: 200, ease: "ease-out", name: "theme" });
  if (going) going.onfinish = going.oncancel = () => shade.remove();
  else shade.remove();
}
