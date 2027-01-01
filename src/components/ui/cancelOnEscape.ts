import type { KeyboardEvent } from "react";

/** [1.1.0 V7] Escape leaves an edit. On the edit's own box, so its buttons take the key as its field
 *  does. The key is taken: nothing behind the edit acts on it (the panel closes, Talk ends, a reply
 *  stops). An Escape that ends an input method's word is the method's (Safari's is key 229). */
export function cancelOnEscape(e: KeyboardEvent, onCancel: () => void) {
  if (e.key !== "Escape" || e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
  e.preventDefault();
  onCancel();
}
