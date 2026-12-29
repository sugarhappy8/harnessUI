// The key combination a shortcut recorder saves (Quick ask and Hands free), in the words the
// backend's parser takes.
import { isMacNow } from "../../lib/shortcut";

const MODIFIER_KEYS = new Set(["Control", "Alt", "AltGraph", "Shift", "Meta"]);

/** A character the parser takes as it is. */
const PLAIN = /^[A-Za-z0-9`\\[\],=\-.';/]$/u;

/** What Shift types on a US keyboard, by the key it belongs to. */
const SHIFTED: Record<string, string> = {
  Backquote: "~",
  Minus: "_",
  Equal: "+",
  BracketLeft: "{",
  BracketRight: "}",
  Backslash: "|",
  Semicolon: ":",
  Quote: '"',
  Comma: "<",
  Period: ">",
  Slash: "?",
};

/** The pressed key's name. The character alone is not enough: Shift and Option change it (Option
 *  with Space types a no-break space on a Mac). A Mac registers a shortcut by the key's place, so
 *  its code is the name there. Windows and Linux register it by what the key is on the layout in
 *  use, so there the code is used only where the character says nothing. */
function keyName(e: KeyboardEvent, mac: boolean, windows: boolean): string {
  const { code, key } = e;
  if (code === "Space" || key === " ") return "Space";
  const digit = /^Digit(\d)$/u.exec(code)?.[1];
  if (digit) return digit;
  // One letter, not "KeyA": the backend's check for combinations that type letters reads it so.
  const letter = /^Key([A-Z])$/u.exec(code)?.[1];
  // Windows sends the arrow, End and the like for the number pad's keys while Num Lock is off (or
  // Shift is held), and registers those apart from the digits: the key it sent is the one meant.
  const padMoves = windows && code.startsWith("Numpad") && key.length > 1 && key !== "Enter";
  if ((code.startsWith("Numpad") && !padMoves) || (mac && code !== "")) return letter ?? code;
  if (PLAIN.test(key)) return key.toUpperCase();
  if (SHIFTED[code] === key) return code;
  return letter ?? (key.length === 1 ? key.toUpperCase() : key);
}

/** `null` while only modifiers are down, or when none is. */
export function keyEventToAccelerator(
  e: KeyboardEvent,
  mac: boolean = isMacNow(),
  windows: boolean = /Windows/.test(navigator.userAgent),
): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  if (mods.length === 0) return null;
  return [...mods, keyName(e, mac, windows)].join("+");
}
