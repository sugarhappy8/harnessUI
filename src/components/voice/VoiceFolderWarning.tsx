import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { AlertTriangle } from "lucide-react";
import { APP_NAME } from "../../lib/app";
import { confirmBox } from "../../lib/confirm";
import { VOICE_D8 } from "../../lib/words";
import { useVoice } from "../../store/voice";
import { SECONDARY_BUTTON } from "../studio/styles";

/** [0.7.0 D8.3b] Warning shown when the active Voice folder belongs to another install of the app. */
export function VoiceFolderWarning() {
  const owner = useVoice((s) => s.folderOwner);
  const [busy, setBusy] = useState(false);

  if (!owner || owner.state !== "other") return null;

  async function takeOver() {
    if (!(await confirmBox(VOICE_D8.confirmTakeOver))) return;
    setBusy(true);
    try {
      await useVoice.getState().takeOverFolder();
    } catch (e) {
      useVoice.getState().fail(e);
    } finally {
      setBusy(false);
    }
  }

  async function pickAnother() {
    setBusy(true);
    try {
      const folder = await openDialog({ directory: true, multiple: false });
      if (typeof folder === "string") {
        await useVoice.getState().setPrefs({ folder });
      }
    } catch (e) {
      useVoice.getState().fail(e);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      role="alert"
      data-voice-folder-warning
      className="flex items-start gap-2.5 rounded-xl border border-warning/35 bg-warning/10 p-3 text-sm"
    >
      <AlertTriangle size={16} aria-hidden className="mt-0.5 shrink-0 text-warning" />
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <p className="font-medium">{VOICE_D8.folderWarningTitle(APP_NAME)}</p>
        <p className="text-xs text-fg-muted">{VOICE_D8.folderWarningBody}</p>
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" disabled={busy} onClick={() => void takeOver()} className={SECONDARY_BUTTON}>
            {VOICE_D8.useFolderHere}
          </button>
          <button type="button" disabled={busy} onClick={() => void pickAnother()} className={SECONDARY_BUTTON}>
            {VOICE_D8.pickAnotherFolder}
          </button>
        </div>
      </div>
    </div>
  );
}
