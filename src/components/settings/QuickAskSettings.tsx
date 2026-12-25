// [0.7.0 C15] Settings -> Quick ask: global shortcut, clipboard default, and test button.
import { useEffect, useState } from "react";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo, QuickAskSettings as QuickAskSettingsDto } from "../../lib/types";
import { QUICK_ASK } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { SwitchField } from "../ui/SwitchField";
import { PRIMARY_BUTTON, SECONDARY_BUTTON } from "../studio/styles";
import { SettingsCard } from "./SettingsPage";

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta"]);

function keyEventToAccelerator(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  if (mods.length === 0) return null;
  const key =
    e.key === " "
      ? "Space"
      : e.key.length === 1
        ? e.key.toUpperCase()
        : e.key;
  return [...mods, key].join("+");
}

export function QuickAskSettings() {
  const [settings, setSettings] = useState<QuickAskSettingsDto>({ shortcut: null, includeCopied: false });
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  useEffect(() => {
    let alive = true;
    ipc
      .quickaskSettings()
      .then((s) => alive && setSettings(s))
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecording(false);
        return;
      }
      const accel = keyEventToAccelerator(e);
      if (!accel) return;
      setRecording(false);
      setBusy(true);
      setError(null);
      ipc
        .setQuickaskHotkey(accel)
        .then((next) => setSettings(next))
        .catch((err) => setError(toErrorInfo(err)))
        .finally(() => setBusy(false));
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording]);

  async function clearShortcut() {
    setBusy(true);
    setError(null);
    try {
      const next = await ipc.setQuickaskHotkey(null);
      setSettings(next);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function toggleCopied(on: boolean) {
    setBusy(true);
    setError(null);
    try {
      const next = await ipc.setQuickaskIncludeCopied(on);
      setSettings(next);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-4 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

      <SettingsCard
        title={QUICK_ASK.settingsHeading}
        description={QUICK_ASK.settingsHelp}
        action={
          <button
            type="button"
            onClick={() => void ipc.quickaskOpen().catch((err) => setError(toErrorInfo(err)))}
            className={PRIMARY_BUTTON}
          >
            {QUICK_ASK.tryIt}
          </button>
        }
      >
        <div className="flex flex-wrap items-center gap-2">
          <span className="rounded-lg border border-border bg-surface px-3 py-1.5 font-mono text-xs">
            {recording ? QUICK_ASK.shortcutRecording : (settings.shortcut ?? QUICK_ASK.shortcutOff)}
          </span>
          <button
            type="button"
            disabled={busy}
            onClick={() => setRecording((r) => !r)}
            className={SECONDARY_BUTTON}
          >
            {recording ? "Cancel" : QUICK_ASK.shortcutRecord}
          </button>
          {settings.shortcut && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void clearShortcut()}
              className={SECONDARY_BUTTON}
            >
              {QUICK_ASK.shortcutClear}
            </button>
          )}
        </div>
      </SettingsCard>

      <SettingsCard title="Clipboard">
        <SwitchField
          checked={settings.includeCopied}
          disabled={busy}
          onChange={(on) => void toggleCopied(on)}
          label={QUICK_ASK.defaultCopiedLabel}
          description={QUICK_ASK.defaultCopiedHelp}
        />
      </SettingsCard>
    </div>
  );
}
