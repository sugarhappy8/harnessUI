import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import * as ipc from "../../lib/ipc";
import type {
  BackendInfo,
  EngineSpeedReport,
  ErrorInfo,
  GpuUse,
  InstalledModel,
  LocalModelSettings,
  SpeedVerdict,
  ThinkingLimit,
} from "../../lib/types";
import {
  backendShortWords,
  backendWords,
  CHAT_MEMORY_WORDS,
  deviceLabel,
  ENGINE_SPEED,
  gpuHelp,
  gpuLabel,
  GPU_USE_WORDS,
  HELP,
  IDLE_UNLOAD_WORDS,
  isAppleComputer,
  THINKING_WORDS,
  tokensWithWords,
  upgradeNoteWords,
} from "../../lib/words";
import { formatBytes } from "../../lib/format";
import { toErrorInfo, useApp } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { BackendDownloads } from "../BackendDownloads";
import { Field, type Option } from "../ModelSettings";
import { clearModelFitCache } from "../models/fitCache";
import { ConfirmDialog } from "../studio/ConfirmDialog";
import { SECONDARY_BUTTON } from "../studio/styles";
import { SelectField } from "../ui/SelectField";
import { SwitchField } from "../ui/SwitchField";
import { startEngineSpeedRun, useEngineSpeedRun } from "./engineSpeedRun";
import { Meter } from "../light/Meter";
import { Progress } from "../light/Progress";
import { SkeletonLines } from "../light/Skeleton";
import { StatusPill } from "./parts";
import { Fold, SettingsCard } from "./SettingsPage";

/** Fixed sizes offered for "How much it can remember" (besides Automatic). */
const SIZES = [2048, 4096, 8192, 16_384, 32_768, 65_536];

/** The backend Automatic tries first among graphics backends (runtime_manager `auto_choice`). */
const AUTO_ORDER = ["metal", "vulkan"];

/** Formats one engine speed verdict (replies or reading long prompts) in plain words. */
function verdictSentence(verdict: SpeedVerdict, kind: "replies" | "reading"): string | null {
  if (verdict.kind === "faster") {
    const name = backendShortWords(verdict.engine);
    return kind === "replies"
      ? ENGINE_SPEED.repliesFaster(name, verdict.percent)
      : ENGINE_SPEED.readingFaster(name, verdict.percent);
  }
  if (verdict.kind === "same") {
    return ENGINE_SPEED.close(kind === "replies" ? ENGINE_SPEED.repliesLabel : ENGINE_SPEED.readingLabel);
  }
  return null;
}

/**
 * Settings → Local models: the defaults for all models (0.0.6 D4; the tab keeps its
 * label), the backends found on this computer and the optional backend downloads. A model
 * uses these unless its own settings (the gear next to it) say otherwise.
 */
export function LocalModels() {
  const [backends, setBackends] = useState<BackendInfo[] | null>(null);
  const [settings, setSettings] = useState<LocalModelSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  // The first read failed: nothing is on its way then, also once its message is dismissed.
  const [unread, setUnread] = useState(false);
  // [0.6.0 D5.3b] Measure each engine (only shown when 2+ usable graphics engines exist).
  const [installed, setInstalled] = useState<InstalledModel[]>([]);
  const measured = useEngineSpeedRun((s) => s.path);
  const measuring = measured !== null;
  const progress = useEngineSpeedRun((s) => s.progress);
  const speedError = useEngineSpeedRun((s) => s.error);
  const [pickedPath, setPickedPath] = useState<string>(measured ?? "");
  const [report, setReport] = useState<EngineSpeedReport | null>(null);
  // [0.7.0 D3.5] Saved long-chat working memory on disk.
  const [chatMem, setChatMem] = useState<ipc.ChatMemoryStatus | null>(null);
  const [chatMemBusy, setChatMemBusy] = useState(false);
  const [confirmClearMem, setConfirmClearMem] = useState(false);
  const loadedModelPath = useApp((s) => s.runtime?.modelPath ?? null);

  const load = useCallback(async (reprobe: boolean) => {
    setBusy(true);
    try {
      setBackends(await ipc.listBackends(reprobe));
      setSettings(await ipc.getLocalModelSettings());
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }, []);
  const reprobe = useCallback(() => void load(true), [load]);
  useEffect(() => {
    let alive = true;
    Promise.all([ipc.listBackends(false), ipc.getLocalModelSettings()])
      .then(([b, s]) => {
        if (alive) {
          setBackends(b);
          setSettings(s);
        }
      })
      .catch((err) => {
        if (!alive) return;
        setError(toErrorInfo(err));
        setUnread(true);
      });
    try {
      if (typeof ipc.chatMemoryStatus === "function") {
        void ipc
          .chatMemoryStatus()
          .then((cm) => alive && setChatMem(cm))
          .catch(() => undefined);
      }
    } catch {
      // Optional in tests with strict partial ipc mocks.
    }
    return () => {
      alive = false;
    };
  }, []);

  const apple = isAppleComputer() || (backends ?? []).some((b) => b.kind === "metal" && b.available);
  // "Which graphics card": the devices of the chosen backend, or of the one Automatic uses.
  const usable = (backends ?? []).filter((b) => b.available && b.kind !== "cpu");
  const canCompareEngines = usable.length >= 2;

  useEffect(() => {
    if (!canCompareEngines) return;
    let alive = true;
    ipc
      .listInstalledModels()
      .then((list) => {
        if (!alive) return;
        const runnable = list.filter((m) => m.architectureSupported !== false);
        setInstalled(runnable);
        setPickedPath((prev) => {
          if (prev && runnable.some((m) => m.path === prev)) return prev;
          if (loadedModelPath && runnable.some((m) => m.path === loadedModelPath)) return loadedModelPath;
          return runnable[0]?.path ?? "";
        });
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [canCompareEngines, loadedModelPath]);

  // The report of the test that ended is shown: also one that ended while this page was not open.
  useEffect(() => {
    const take = () => {
      const { report: ended } = useEngineSpeedRun.getState();
      if (!ended) return;
      setReport(ended);
      useEngineSpeedRun.setState({ report: null });
    };
    take();
    return useEngineSpeedRun.subscribe(take);
  }, []);

  async function runSpeedTest() {
    if (!pickedPath || measuring) return;
    setError(null);
    setReport(null);
    await startEngineSpeedRun(pickedPath);
  }

  async function stopSpeedTest() {
    try {
      await ipc.stopEngineSpeedTest();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function save(patch: Partial<LocalModelSettings>) {
    if (!settings) return;
    // The upgrade note is shown once; any change hides it (and it is never stored).
    const next: LocalModelSettings = { ...settings, ...patch };
    delete next.upgradeNote;
    setSettings(next);
    try {
      await ipc.setLocalModelSettings(next);
      clearModelFitCache();
    } catch (err) {
      // Nothing was saved: the controls say what still is, unless changed again meanwhile.
      setSettings((now) => (now === next ? settings : now));
      setError(toErrorInfo(err));
    }
  }

  const problem = error ?? speedError;
  const deviceBackend =
    settings?.backend != null
      ? usable.find((b) => b.kind === settings.backend)
      : AUTO_ORDER.map((k) => usable.find((b) => b.kind === k)).find((b) => b !== undefined);
  const devices = deviceBackend?.devices ?? [];
  const activeGraphicsBackend = settings?.backend ?? deviceBackend?.kind ?? usable[0]?.kind ?? null;

  const backendOptions: Option[] = [
    { value: "auto", label: "Automatic (recommended)" },
    ...(backends ?? []).map((b) => ({
      value: b.kind,
      label: `${backendWords(b.kind)}${b.available ? "" : " (not available)"}`,
      disabled: !b.available,
    })),
  ];
  if (settings?.backend && !backendOptions.some((o) => o.value === settings.backend)) {
    backendOptions.push({ value: settings.backend, label: `${backendWords(settings.backend)} (not available)` });
  }
  const contextOptions: Option[] = [
    { value: "auto", label: "Automatic (recommended)" },
    ...SIZES.map((n) => ({ value: String(n), label: tokensWithWords(n) })),
  ];
  if (settings && !SIZES.includes(settings.ctx)) {
    contextOptions.push({ value: String(settings.ctx), label: tokensWithWords(settings.ctx) });
  }
  const deviceOptions: Option[] = [
    { value: "auto", label: "Automatic (recommended)" },
    ...devices.map((d) => ({ value: d.name, label: deviceLabel({ ...d, recommended: false }) })),
  ];
  if (settings?.device && !devices.some((d) => d.name === settings.device)) {
    deviceOptions.push({ value: settings.device, label: "A graphics card that is not connected now" });
  }
  const onOff: Option[] = [
    { value: "off", label: "Off" },
    { value: "on", label: "On" },
  ];

  const repliesLine = report ? verdictSentence(report.repliesVerdict, "replies") : null;
  const readingLine = report ? verdictSentence(report.readingVerdict, "reading") : null;
  const winnerBackend =
    report?.repliesVerdict.kind === "faster"
      ? report.repliesVerdict.engine
      : report?.readingVerdict.kind === "faster"
        ? report.readingVerdict.engine
        : null;
  /** What each engine's bar is drawn against. */
  const fastest = Math.max(0, ...(report?.results ?? []).map((r) => r.replyTps ?? 0));
  const succeededBackends = (report?.results ?? []).filter((r) => !r.error && r.replyTps != null);

  return (
    <div className="space-y-5">
      {problem && (
        <ErrorBanner
          error={problem}
          onDismiss={() => {
            setError(null);
            useEngineSpeedRun.setState({ error: null });
          }}
        />
      )}
      <SettingsCard
        title="Defaults for all models"
        description="Every model uses these unless you change them in its own settings (the gear next to a model). A model that is loaded keeps its settings until it restarts."
      >
        {!settings && !unread && <SkeletonLines lines={6} />}
        {settings && (
          <>
            <Field
              id="defaults-backend"
              label="Run models on"
              value={settings.backend ?? "auto"}
              options={backendOptions}
              onChange={(v) => void save({ backend: v === "auto" ? null : v })}
            />
            {canCompareEngines && (
              <div
                data-engine-speed
                className="slab space-y-2.5 rounded-xl px-3 py-3 text-xs"
              >
                <p className="text-fg-muted">{ENGINE_SPEED.help}</p>
                {installed.length > 1 && (
                  <SelectField
                    id="engine-speed-model"
                    label={ENGINE_SPEED.pickModel}
                    value={pickedPath}
                    disabled={measuring}
                    options={installed.map((m) => ({ value: m.path, label: m.fileName }))}
                    onChange={setPickedPath}
                  />
                )}
                {installed.length === 0 ? (
                  <p className="text-fg-muted">{ENGINE_SPEED.noModel}</p>
                ) : measuring ? (
                  <div className="flex flex-wrap items-center justify-between gap-2" role="status">
                    <span data-engine-speed-progress className="text-fg">
                      {progress
                        ? ENGINE_SPEED.progress(backendShortWords(progress.backend), progress.step, progress.total)
                        : ENGINE_SPEED.progress(backendShortWords(usable[0]!.kind), 1, usable.length)}
                    </span>
                    <button
                      type="button"
                      onClick={() => void stopSpeedTest()}
                      className="raised rounded-lg px-2.5 py-1 text-xs"
                    >
                      {ENGINE_SPEED.stop}
                    </button>
                    <Progress value={progress ? (progress.step - 1) / progress.total : 0} />
                  </div>
                ) : (
                  <div>
                    <button
                      type="button"
                      onClick={() => void runSpeedTest()}
                      className="raised rounded-lg px-2.5 py-1 text-xs font-medium"
                    >
                      {ENGINE_SPEED.button}
                    </button>
                  </div>
                )}
                {report && (
                  <div data-engine-speed-report className="space-y-2 groove pt-2">
                    <ul className="space-y-1">
                      {report.results.map((r) => {
                        const name = backendShortWords(r.backend);
                        return (
                          <li key={r.backend} className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5">
                            <span className="font-medium text-fg">{name}</span>
                            {r.error ? (
                              <span className="text-warning">{ENGINE_SPEED.failed(name)}</span>
                            ) : (
                              <span className="flex items-center gap-2 text-fg-muted">
                                {r.replyTps != null && fastest > 0 && <Meter value={r.replyTps / fastest} />}
                                <span>
                                {r.replyTps != null && ENGINE_SPEED.replySpeed(r.replyTps)}
                                {r.promptTps != null && <> · {ENGINE_SPEED.promptSpeed(r.promptTps)}</>}
                                </span>
                              </span>
                            )}
                          </li>
                        );
                      })}
                    </ul>
                    {(repliesLine || readingLine) && (
                      <div data-engine-speed-verdict className="space-y-0.5 font-medium text-fg">
                        {repliesLine && <p>{repliesLine}</p>}
                        {readingLine && <p>{readingLine}</p>}
                      </div>
                    )}
                    {succeededBackends.length > 0 && (
                      <div className="flex flex-wrap items-center gap-2 pt-0.5">
                        {winnerBackend && winnerBackend !== activeGraphicsBackend ? (
                          <>
                            <button
                              type="button"
                              onClick={() => void save({ backend: winnerBackend })}
                              className="btn-primary rounded-lg px-2.5 py-1 text-xs font-medium"
                            >
                              {ENGINE_SPEED.switchToEngine(backendShortWords(winnerBackend))}
                            </button>
                            {activeGraphicsBackend && (
                              <button
                                type="button"
                                onClick={() => setReport(null)}
                                className="raised rounded-lg px-2.5 py-1 text-xs"
                              >
                                {ENGINE_SPEED.keepEngine(backendShortWords(activeGraphicsBackend))}
                              </button>
                            )}
                          </>
                        ) : (
                          <>
                            {activeGraphicsBackend && (
                              <button
                                type="button"
                                onClick={() => setReport(null)}
                                className="raised rounded-lg px-2.5 py-1 text-xs"
                              >
                                {ENGINE_SPEED.keepEngine(backendShortWords(activeGraphicsBackend))}
                              </button>
                            )}
                            {succeededBackends
                              .filter((r) => r.backend !== activeGraphicsBackend)
                              .map((r) => (
                                <button
                                  key={r.backend}
                                  type="button"
                                  onClick={() => void save({ backend: r.backend })}
                                  className="raised rounded-lg px-2.5 py-1 text-xs"
                                >
                                  {ENGINE_SPEED.switchToEngine(backendShortWords(r.backend))}
                                </button>
                              ))}
                          </>
                        )}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
            <Field
              id="defaults-context"
              label="How much it can remember"
              value={settings.contextAuto ? "auto" : String(settings.ctx)}
              options={contextOptions}
              onChange={(v) => void save(v === "auto" ? { contextAuto: true } : { contextAuto: false, ctx: Number(v) })}
              help={
                <>
                  <p>{HELP.context}</p>
                  {settings.upgradeNote !== undefined && (
                    <p className="text-fg" role="note">
                      {upgradeNoteWords(settings.upgradeNote)}
                    </p>
                  )}
                </>
              }
            />
            <Field
              id="defaults-gpu"
              label={gpuLabel(apple)}
              value={settings.gpu}
              options={(["all", "fit", "off"] as const).map((g) => ({ value: g, label: GPU_USE_WORDS[g] }))}
              onChange={(v) => void save({ gpu: v as GpuUse })}
              help={<p>{gpuHelp(apple)}</p>}
            />
            <Field
              id="defaults-save-memory"
              label="Save memory"
              value={settings.saveMemory ? "on" : "off"}
              options={onOff}
              onChange={(v) => void save({ saveMemory: v === "on" })}
              help={<p>{HELP.saveMemory}</p>}
            />
            <Field
              id="defaults-keep-in-memory"
              label="Keep the model in memory"
              value={settings.keepInMemory ? "on" : "off"}
              options={onOff}
              onChange={(v) => void save({ keepInMemory: v === "on" })}
              help={<p>{HELP.keepInMemory}</p>}
            />
            <Field
              id="defaults-idle-unload"
              label={IDLE_UNLOAD_WORDS.label}
              value={String(settings.unloadAfterMinutes ?? 0)}
              options={[
                { value: "0", label: IDLE_UNLOAD_WORDS.never },
                { value: "5", label: IDLE_UNLOAD_WORDS.afterMinutes(5) },
                { value: "15", label: IDLE_UNLOAD_WORDS.afterMinutes(15) },
                { value: "30", label: IDLE_UNLOAD_WORDS.afterMinutes(30) },
                { value: "60", label: IDLE_UNLOAD_WORDS.afterMinutes(60) },
              ]}
              onChange={(v) => void save({ unloadAfterMinutes: Number(v) })}
              help={<p>{IDLE_UNLOAD_WORDS.help}</p>}
            />
            {chatMem && (
              <div className="slab space-y-2 rounded-xl p-3">
                <SwitchField
                  checked={chatMem.enabled}
                  disabled={chatMemBusy}
                  label={CHAT_MEMORY_WORDS.label}
                  description={CHAT_MEMORY_WORDS.help}
                  onChange={(on) => {
                    setChatMemBusy(true);
                    setError(null);
                    ipc
                      .setChatMemoryEnabled(on)
                      .then((next) => setChatMem(next))
                      .catch((err) => setError(toErrorInfo(err)))
                      .finally(() => setChatMemBusy(false));
                  }}
                />
                <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-fg-muted">
                  <span>{CHAT_MEMORY_WORDS.used(formatBytes(chatMem.usedBytes))}</span>
                  {chatMem.usedBytes > 0 && (
                    <button
                      type="button"
                      disabled={chatMemBusy}
                      onClick={() => setConfirmClearMem(true)}
                      className={SECONDARY_BUTTON}
                    >
                      {CHAT_MEMORY_WORDS.removeButton}
                    </button>
                  )}
                </div>
                <ConfirmDialog
                  open={confirmClearMem}
                  onOpenChange={setConfirmClearMem}
                  title={CHAT_MEMORY_WORDS.confirmTitle}
                  body={CHAT_MEMORY_WORDS.confirmBody}
                  cancelLabel={CHAT_MEMORY_WORDS.cancel}
                  actionLabel={CHAT_MEMORY_WORDS.confirmAction}
                  destructive
                  onConfirm={() => {
                    setChatMemBusy(true);
                    setError(null);
                    ipc
                      .clearChatMemory()
                      .then((next) => setChatMem(next))
                      .catch((err) => setError(toErrorInfo(err)))
                      .finally(() => setChatMemBusy(false));
                  }}
                />
              </div>
            )}
            <Fold label="More options">
                {devices.length > 1 && (
                  <Field
                    id="defaults-device"
                    label="Which graphics card"
                    value={settings.device ?? "auto"}
                    options={deviceOptions}
                    onChange={(v) => void save({ device: v === "auto" ? null : v })}
                  />
                )}
                <Field
                  id="defaults-thinking"
                  label="How long it may think"
                  value={settings.thinkingLimit}
                  options={(["noLimit", "short", "medium", "long"] as const).map((t) => ({ value: t, label: THINKING_WORDS[t] }))}
                  onChange={(v) => void save({ thinkingLimit: v as ThinkingLimit })}
                  help={<p>{HELP.thinking} Only for models that think before answering.</p>}
                />
            </Fold>
          </>
        )}
      </SettingsCard>
      <SettingsCard
        title="Found on this computer"
        action={
          <button
            type="button"
            onClick={() => void load(true)}
            disabled={busy}
            className="raised rounded-lg inline-flex items-center gap-1 px-2.5 py-1 text-xs text-fg-muted hover:text-fg disabled:opacity-60"
          >
            <RefreshCw size={12} aria-hidden className={busy ? "animate-spin" : ""} /> Check again
          </button>
        }
      >
        <ul className="space-y-2 text-sm">
          {(backends ?? []).map((b) => (
            <li key={b.kind} className="slab rounded-lg px-3 py-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-medium">{backendWords(b.kind)}</span>
                <StatusPill tone={b.available ? "success" : "plain"}>{b.available ? "Can be used" : "Not available"}</StatusPill>
              </div>
              {b.devices.map((d) => (
                <p key={d.name} className="mt-0.5 text-xs text-fg-muted">
                  {deviceLabel({ ...d, recommended: false })}
                </p>
              ))}
              {b.error && <p className="mt-0.5 text-xs text-fg-muted">{b.error}</p>}
            </li>
          ))}
          {backends?.length === 0 && (
            <li className="text-xs text-fg-muted">
              This build has no program to run models. Reinstall the app.
            </li>
          )}
        </ul>
      </SettingsCard>
      <BackendDownloads onChanged={reprobe} />
    </div>
  );
}
