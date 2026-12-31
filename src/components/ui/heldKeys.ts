// [1.1.0 V5] A key still held presses nothing. What a press of Enter or Space opens or closes moves
// the focus (a dialog takes it on its Close, a question gives it back to the button that asked) while
// the key can still be down, and its repeats would press what has the focus now.

function onKey(e: KeyboardEvent) {
  if (e.key !== "Enter" && e.key !== " ") return;
  if (e.type === "keydown" && e.repeat) e.preventDefault();
  else end();
}

function end() {
  window.removeEventListener("keydown", onKey, true);
  window.removeEventListener("keyup", onKey, true);
  window.removeEventListener("blur", end);
}

/** From now on repeats of Enter and Space press nothing, until the key is let go, a new press of one
 *  of them (which works), or the window losing the focus (no keyup comes then). Returns what ends it
 *  early. A dialog that a key can open calls it as `onOpenAutoFocus`: Radix then focuses its first
 *  button, its Close, which the held key would press. */
export function ignoreHeldKeys(): () => void {
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("keyup", onKey, true);
  window.addEventListener("blur", end);
  return end;
}
