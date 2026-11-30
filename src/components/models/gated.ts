import type { ErrorInfo } from "../../lib/types";
import { GET_MODELS } from "../../lib/words";

/** Settings on its Hugging Face page, where the token goes (as Studio's gate line opens it). */
function openHuggingFaceSettings() {
  window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "huggingface" }));
}

/** What to do about `error`, as a button: *Open Settings* for a gated model with no token
 *  saved (`hf_needs_token`), whose next step names Settings → Hugging Face. No other error
 *  has one. */
export function tokenAction(error: ErrorInfo | null): { label: string; onClick: () => void } | undefined {
  if (error?.code !== "hf_needs_token") return undefined;
  return { label: GET_MODELS.openSettings, onClick: openHuggingFaceSettings };
}
