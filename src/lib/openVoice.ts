/**
 * Opens Voice at *Get models* (0.3.0): where a voice model the chat can't use is got. App listens
 * for `app:open-voice`, shows Voice and closes the Models and Settings dialogs, so whoever sends
 * it lands there.
 */
export function openVoiceModels(): void {
  window.dispatchEvent(new CustomEvent("app:open-voice", { detail: "models" }));
}
