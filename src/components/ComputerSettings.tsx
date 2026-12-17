import { useEffect, useRef, useState } from "react";
import { AlertTriangle, CheckCircle2 } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import * as ipc from "../lib/ipc";
import type { ComputerStatus, Convention, ErrorInfo } from "../lib/types";
import { APP_NAME } from "../lib/app";
import { isMacNow } from "../lib/shortcut";
import { CLICK_TEST } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { ErrorBanner } from "./ErrorBanner";

const CONVENTIONS: { value: Convention; label: string; models: string }[] = [
  { value: "pixels", label: "Pixels of the image the model saw", models: "Qwen2.5-VL family: UI-TARS-1.5, Fara-7B, Holo1.5" },
  { value: "grid1000", label: "0–1000 grid, [x, y]", models: "Qwen3-VL, Qwen3.5, Holo2 and later" },
  { value: "box1000", label: "0–1000 boxes, [x1, y1, x2, y2]", models: "Models that answer with boxes; the centre is used" },
  { value: "box1000Yx", label: "0–1000 boxes, [y1, x1, y2, x2]", models: "Gemma family (y before x)" },
];

const CLICK_TEST_ROUNDS = 5;

interface ClickTestSummary {
  answered: number;
  hits: Record<Convention, number>;
}

/** "Pixels of the image…" → "pixels of the image…", to follow "Automatic: ". */
function afterColon(label: string): string {
  return label.charAt(0).toLowerCase() + label.slice(1);
}

/** Service name shown before sending synthetic click-test pictures to a remote model. */
function remoteServiceName(label: string): string {
  const sep = label.indexOf(" · ");
  return sep > 0 ? label.slice(0, sep) : label;
}

/**
 * Settings → Computer use (9.3): permissions on macOS, and how each model writes screen
 * positions. That is picked from the model's name, so there is nothing to set up; the user
 * can choose another convention for a model here, and the choice is saved at once.
 */
export function ComputerSettings() {
  const { modelOptions, detail } = useApp();
  const [model, setModel] = useState<string | null>(detail?.chat.modelRef ?? modelOptions[0]?.ref ?? null);
  const [status, setStatus] = useState<ComputerStatus | null>(null);
  // Bumped to read the status again (after a change, or "Check again").
  const [reads, setReads] = useState(0);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // [0.6.5 E9.5] Synthetic 5-round click test state (ephemeral, never stored).
  const [askingRemote, setAskingRemote] = useState(false);
  const [testingRound, setTestingRound] = useState<number | null>(null);
  const [testResult, setTestResult] = useState<ClickTestSummary | null>(null);
  const cancelTestRef = useRef(false);
  // Asked each time it is drawn, through the app's one Mac check (src/lib/shortcut.ts).
  const mac = isMacNow();

  useEffect(() => {
    // Switching models cancels any active click test and clears stale results.
    cancelTestRef.current = true;
    setAskingRemote(false);
    setTestingRound(null);
    setTestResult(null);
  }, [model]);

  useEffect(() => {
    // An answer for a model the user has since moved away from is dropped.
    let alive = true;
    ipc
      .computerStatus(model)
      .then((s) => alive && setStatus(s))
      .catch((e) => alive && setError(toErrorInfo(e)));
    return () => {
      alive = false;
    };
  }, [model, reads]);
  const refresh = () => setReads((n) => n + 1);

  function openSettingsPane(url: string) {
    openUrl(url).catch((e) => {
      const info = toErrorInfo(e);
      // The opener plugin rejects with a plain string; say what failed and what to do instead.
      setError(
        info.code === "unexpected"
          ? {
              ...info,
              message: "System Settings could not be opened.",
              nextStep: "Open System Settings yourself and follow the steps below.",
            }
          : info,
      );
    });
  }

  /** Saves the convention for the model; `null` goes back to Automatic. */
  async function choose(convention: Convention | null) {
    if (!model) return;
    try {
      await ipc.setComputerProfile(model, convention);
    } catch (e) {
      setError(toErrorInfo(e));
    }
    refresh();
  }

  async function runClickTest(confirmedRemote: boolean) {
    if (!model) return;
    cancelTestRef.current = false;
    setAskingRemote(false);
    setTestResult(null);
    setError(null);
    const hits: Record<Convention, number> = {
      pixels: 0,
      grid1000: 0,
      box1000: 0,
      box1000Yx: 0,
    };
    let answered = 0;
    try {
      for (let r = 1; r <= CLICK_TEST_ROUNDS; r++) {
        if (cancelTestRef.current) return;
        setTestingRound(r);
        const res = await ipc.testClicks(model, r, confirmedRemote);
        if (cancelTestRef.current) return;
        if (res.answered) {
          answered += 1;
          if (res.hits.pixels) hits.pixels += 1;
          if (res.hits.grid1000) hits.grid1000 += 1;
          if (res.hits.box1000) hits.box1000 += 1;
          if (res.hits.box1000Yx) hits.box1000Yx += 1;
        }
      }
      setTestResult({ answered, hits });
    } catch (e) {
      if (!cancelTestRef.current) setError(toErrorInfo(e));
    } finally {
      setTestingRound(null);
    }
  }

  function startClickTest() {
    if (!model) return;
    if (model.startsWith("remote:")) {
      setAskingRemote(true);
      setTestResult(null);
    } else {
      void runClickTest(false);
    }
  }

  function cancelClickTest() {
    cancelTestRef.current = true;
    setAskingRemote(false);
    setTestingRound(null);
  }

  if (!status) return error ? <ErrorBanner error={error} onDismiss={() => setError(null)} /> : null;
  const profile = status.profile;
  const autoLabel = CONVENTIONS.find((c) => c.value === profile?.autoConvention)?.label ?? "";
  const selectedOption = modelOptions.find((o) => o.ref === model) ?? null;
  const modelDisplay = selectedOption?.friendlyName ?? selectedOption?.label ?? model ?? "";
  const serviceName = selectedOption ? remoteServiceName(selectedOption.label) : "this service";

  // Find a grid that strictly beat the currently active grid.
  const betterGrid = (() => {
    if (!testResult || !profile || testResult.answered === 0) return null;
    const currentHits = testResult.hits[profile.convention] ?? 0;
    let best: (typeof CONVENTIONS)[number] | null = null;
    let bestHits = currentHits;
    for (const c of CONVENTIONS) {
      if (testResult.hits[c.value] > bestHits) {
        best = c;
        bestHits = testResult.hits[c.value];
      }
    }
    return best;
  })();

  return (
    <div className="space-y-4 text-sm">
      <h2 className="text-lg font-medium">Computer use</h2>
      <p className="text-fg-muted">
        Lets a model that can see images take screenshots and use the mouse and keyboard. It is off until you switch on
        Computer under Tools in a chat. Every kind of input to an app asks first; input to this app is always refused; a
        red border and a Stop button stay on screen while it acts, and the stop hotkey releases every key and button at
        once.
      </p>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      {!status.available && (
        <p className="flex items-start gap-1 text-warning">
          <AlertTriangle size={14} className="mt-0.5 shrink-0" aria-hidden />
          Computer use is not available on this system.
        </p>
      )}
      {mac && (
        <section className="space-y-2">
          <h3 className="font-medium">macOS permissions</h3>
          {[
            { ok: status.screenRecording, name: "Screen Recording", url: status.screenRecordingUrl },
            { ok: status.accessibility, name: "Accessibility", url: status.accessibilityUrl },
          ].map((p) => (
            <div key={p.name} className="flex items-center gap-2">
              {p.ok ? (
                <CheckCircle2 size={14} className="text-success" aria-hidden />
              ) : (
                <AlertTriangle size={14} className="text-warning" aria-hidden />
              )}
              <span>
                {p.name}: {p.ok ? "allowed" : "not allowed"}
              </span>
              {!p.ok && (
                <button type="button" className="text-accent underline" onClick={() => openSettingsPane(p.url)}>
                  Open System Settings
                </button>
              )}
            </div>
          ))}
          <p className="text-xs text-fg-muted">
            In System Settings → Privacy &amp; Security, turn on {APP_NAME} under Screen Recording and Accessibility, then
            come back here (macOS may ask you to restart the app). Unsigned builds lose these permissions on every update.
          </p>
          <button type="button" className="rounded-md border border-border px-3 py-1" onClick={refresh}>
            Check again
          </button>
        </section>
      )}
      <section className="space-y-2">
        <h3 className="font-medium">How the model writes positions</h3>
        <p className="text-fg-muted">
          Models write screen positions in different ways. The app picks the way from the model&apos;s name, so there is
          nothing to set up. If clicks land in the wrong place, choose another convention here.
        </p>
        <label className="block">
          Model
          <select
            value={model ?? ""}
            onChange={(e) => setModel(e.target.value || null)}
            className="mt-1 block w-full rounded-md border border-border bg-bg px-2 py-1"
          >
            {modelOptions.map((o) => (
              <option key={o.ref} value={o.ref}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        {profile ? (
          <div className="space-y-1" role="radiogroup" aria-label="Coordinate convention">
            <label className="flex items-start gap-2">
              <input
                type="radio"
                className="mt-1"
                name="convention"
                checked={profile.automatic}
                onChange={() => void choose(null)}
              />
              <span>
                Automatic: {afterColon(autoLabel)}
                <span className="block text-xs text-fg-muted">
                  {profile.autoGuess ? "Best guess for an unknown model." : "Picked from the model's name."}
                </span>
              </span>
            </label>
            {CONVENTIONS.map((c) => (
              <label key={c.value} className="flex items-start gap-2">
                <input
                  type="radio"
                  className="mt-1"
                  name="convention"
                  checked={!profile.automatic && profile.convention === c.value}
                  onChange={() => void choose(c.value)}
                />
                <span>
                  {c.label}
                  <span className="block text-xs text-fg-muted">{c.models}</span>
                </span>
              </label>
            ))}
          </div>
        ) : (
          <p className="text-fg-muted">No model yet. Download or connect one first.</p>
        )}
      </section>
      {profile && (
        <section className="space-y-2 rounded-lg border border-border bg-bg-subtle p-3" data-click-test>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="font-medium">{CLICK_TEST.button}</h3>
            {testingRound !== null ? (
              <button
                type="button"
                className="rounded-md border border-border px-3 py-1 text-xs hover:bg-bg-muted"
                onClick={cancelClickTest}
              >
                {CLICK_TEST.cancel}
              </button>
            ) : (
              <button
                type="button"
                disabled={!status.available || !model || askingRemote}
                className="rounded-md border border-border px-3 py-1 text-xs hover:bg-bg-muted disabled:opacity-50"
                onClick={startClickTest}
              >
                {CLICK_TEST.button}
              </button>
            )}
          </div>
          <p className="text-xs text-fg-muted">{CLICK_TEST.help}</p>
          {askingRemote && (
            <div role="region" aria-label={CLICK_TEST.button} className="space-y-2 rounded-md border border-border bg-surface p-2.5 text-xs">
              <p>{CLICK_TEST.askRemote(serviceName)}</p>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  className="rounded-md bg-accent px-3 py-1 text-accent-fg"
                  onClick={() => void runClickTest(true)}
                >
                  {CLICK_TEST.send}
                </button>
                <button
                  type="button"
                  className="rounded-md border border-border px-3 py-1 hover:bg-bg-muted"
                  onClick={cancelClickTest}
                >
                  {CLICK_TEST.cancel}
                </button>
              </div>
            </div>
          )}
          {testingRound !== null && (
            <p role="status" className="text-xs text-fg-muted">
              {CLICK_TEST.round(testingRound)}
            </p>
          )}
          {testResult && (
            <div className="space-y-1.5 text-xs" data-click-test-result>
              {testResult.answered === 0 ? (
                <p>{CLICK_TEST.noAnswer}</p>
              ) : (
                <>
                  <ul className="space-y-0.5">
                    {CONVENTIONS.map((c) => (
                      <li key={c.value} className={c.value === profile.convention ? "font-medium" : "text-fg-muted"}>
                        {CLICK_TEST.result(testResult.hits[c.value], c.label)}
                      </li>
                    ))}
                  </ul>
                  {betterGrid && (
                    <div className="flex flex-wrap items-center gap-2 pt-1">
                      <span>{CLICK_TEST.better(betterGrid.label)}</span>
                      <button
                        type="button"
                        className="rounded-md border border-border bg-surface px-2.5 py-1 hover:bg-bg-muted"
                        onClick={() => void choose(betterGrid.value)}
                      >
                        {CLICK_TEST.use(modelDisplay)}
                      </button>
                    </div>
                  )}
                </>
              )}
            </div>
          )}
        </section>
      )}
    </div>
  );
}
