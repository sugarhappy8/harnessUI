// [0.5.0 B20.3] The one Mac check of the app, and keys written the way this computer writes them.
// It imports nothing from words.ts: words.ts imports this, to write the shortcuts in its tooltips.

/** Whether this computer is a Mac, asked each time. The one place in the app that reads the
 *  platform. Use `isMac`; this is for the few screens that must follow a platform set after the
 *  app has loaded (a test changes `navigator.platform`, then draws the screen). */
export function isMacNow(): boolean {
  return typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);
}

/** [B20] The one Mac check, read once when the app starts: the tooltips, the shortcut sheet and
 *  the hold-to-talk words all ask it. */
export const isMac: boolean = isMacNow();

const MAC_NAMES = new Map([
  ["Mod", "⌘"],
  ["Shift", "⇧"],
  ["Alt", "⌥"],
]);
const OTHER_NAMES = new Map([["Mod", "Ctrl"]]);

/** The keys of a shortcut, as the sheet draws them: ["⌘", "B"] on a Mac, ["Ctrl", "B"] elsewhere.
 *  `spec` is written "Mod+B", "Mod+Shift+Space", "Enter" or "Esc". Mod is ⌘ on a Mac and Ctrl
 *  elsewhere, Shift and Alt are ⇧ and ⌥ on a Mac, and any other key is kept as written ("Mod+,"
 *  is Mod and the comma; "Mod++" is Mod and the plus key). */
export function shortcutKeys(spec: string, mac: boolean = isMac): string[] {
  const names = mac ? MAC_NAMES : OTHER_NAMES;
  return spec.split(/\+(?=.)/u).map((key) => names.get(key) ?? key);
}

/** The same as text, for a tooltip: "⌘B" and "⌘⇧Space" on a Mac, where the keys run together,
 *  and "Ctrl+B" and "Ctrl+Shift+Space" elsewhere. */
export function shortcut(spec: string, mac: boolean = isMac): string {
  return shortcutKeys(spec, mac).join(mac ? "" : "+");
}
