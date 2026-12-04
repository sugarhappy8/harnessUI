import type { ErrorInfo } from "../../lib/types";
import { GET_MODELS } from "../../lib/words";

/** Settings on its Hugging Face page, where the token goes (as Studio's gate line opens it). */
function openHuggingFaceSettings() {
  window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "huggingface" }));
}

/** *Open Settings*, on the page the token goes on: the button beside any sentence that names
 *  Settings → Hugging Face (a Compare column's "This model needs a Hugging Face token" too,
 *  which has no error of its own to pass to `tokenAction`). */
export const OPEN_TOKEN_SETTINGS = { label: GET_MODELS.openSettings, onClick: openHuggingFaceSettings };

/** What to do about `error`, as a button: *Open Settings* for a gated model with no token
 *  saved (`hf_needs_token`), whose next step names Settings → Hugging Face. No other error
 *  has one. */
export function tokenAction(error: ErrorInfo | null): { label: string; onClick: () => void } | undefined {
  return error?.code === "hf_needs_token" ? OPEN_TOKEN_SETTINGS : undefined;
}
