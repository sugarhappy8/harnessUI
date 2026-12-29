import { useCallback, useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { Dialog, Tabs } from "radix-ui";
import {
  Activity,
  AppWindow,
  BookOpen,
  CalendarClock,
  Cpu,
  Download,
  Eye,
  FileSearch,
  GitBranch,
  Globe,
  GraduationCap,
  HardDrive,
  Image,
  Keyboard,
  MessageSquareText,
  Mic,
  Monitor,
  MousePointerClick,
  Network,
  Plug,
  RefreshCw,
  ScrollText,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  Wrench,
  X,
} from "lucide-react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { loadTheme, type ThemeChoice } from "../lib/theme";
import { switchTheme } from "../lib/themeSwitch";
import { applyTextSize, loadTextSize, TEXT_SIZES, type TextSize } from "../lib/textSize";
import * as ipc from "../lib/ipc";
import type { AppInfo } from "../lib/ipc";
import type { FirstRunInfo, UpdateStatus } from "../lib/types";
import { APP_NAME } from "../lib/app";
import { failedTitles, useExportAll } from "../lib/chatExport";
import { EXPORT_WORDS, SETTINGS_NAV_WORDS, TEXT_SIZE, updateLine, VOICE_D8 } from "../lib/words";
import { toErrorInfo, turnChatId, useApp } from "../store/app";
import { useConnect } from "../store/connect";
import { useTalk } from "../store/talk";
import { listenInEffect } from "../lib/listen";
import { PanelBoundary } from "./CrashNotice";
import { askBeforeChange, backendWhenIdle, runChange } from "../store/modelChange";
import { ErrorBanner } from "./ErrorBanner";
import { ExportChatDialog } from "./ExportChatDialog";
import { BackupRestore } from "./BackupRestore";
import { SavedPrompts } from "./settings/SavedPrompts";
import { visibleLines, visiblePath } from "./FolderChip";
import { AuditLogView, PermissionsSettings } from "./PermissionsSettings";
import { NetworkContacts } from "./NetworkContacts";
import { McpSettings } from "./McpSettings";
import { SkillsSettings } from "./SkillsSettings";
import { BrowserSettings } from "./BrowserSettings";
import { ComputerSettings } from "./ComputerSettings";
import { GitSettings } from "./GitSettings";
import { SearchSettings } from "./SearchSettings";
import { Benchmarks } from "./evals/Benchmarks";
import { ModelCheck } from "./evals/ModelCheck";
import { LocalModels } from "./settings/LocalModels";
import { OtherApps } from "./settings/OtherApps";
import { MyComputers } from "./settings/MyComputers";
import { Reverse } from "./settings/Reverse";
import { Endpoints } from "./settings/Endpoints";
import { Notifications } from "./settings/Notifications";
import { SameCallLimit } from "./settings/SameCallLimit";
import { StudioSettings } from "./settings/StudioSettings";
import { VoiceSettings } from "./settings/VoiceSettings";
import { DiskSettings } from "./settings/DiskSettings";
import { LibrarySettings } from "./settings/LibrarySettings";
import { ScheduleSettings } from "./settings/ScheduleSettings";
import { QuickAskSettings } from "./settings/QuickAskSettings";
import { HandsFreeSettings } from "./settings/HandsFreeSettings";
import {
  isSettingsSection,
  matchSections,
  SETTINGS_GROUPS,
  SETTINGS_SECTIONS,
  type SettingsSection,
} from "./settings/sections";
import { SECONDARY_BUTTON } from "./studio/styles";
import { MovingLight } from "./light/MovingLight";
import { ChipGroup } from "./ui/ChipGroup";
import { SelectField } from "./ui/SelectField";
import { SwitchField } from "./ui/SwitchField";
import { FOCUS_RING } from "./ui/styles";
import { SettingsCard, SettingsPage } from "./settings/SettingsPage";
import type { DiagnosticsReport, ErrorInfo } from "../lib/types";

const THEMES: { value: ThemeChoice; label: string }[] = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

const SECTION_ICONS: Record<SettingsSection, typeof SlidersHorizontal> = {
  general: SlidersHorizontal,
  prompts: MessageSquareText,
  schedules: CalendarClock,
  quickAsk: Keyboard,
  handsFree: Eye,
  runtime: Cpu,
  endpoints: Plug,
  myComputers: Monitor,
  huggingface: Download,
  studio: Image,
  voice: Mic,
  disk: HardDrive,
  permissions: ShieldCheck,
  browser: Globe,
  computer: MousePointerClick,
  git: GitBranch,
  search: Search,
  library: BookOpen,
  mcp: Wrench,
  skills: GraduationCap,
  reverse: FileSearch,
  otherApps: AppWindow,
  audit: ScrollText,
  network: Network,
  diagnostics: Activity,
};

const tabClass =
  "flex shrink-0 items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm text-fg-muted transition-colors data-[state=active]:font-medium data-[state=active]:text-fg hover:bg-bg-muted/70 hover:text-fg";

/** The section list's ref: when the list appears (the dialog opens, or opens on another
 * section), it scrolls so the chosen section's row is in view, centred. In a short window the
 * list shows only part of itself, and a link elsewhere (the notice's Permissions link, the
 * Tools panel's Browser link) opens Settings on a section further down. Layout offsets, not
 * screen rectangles, because the dialog is scaled while it opens. A row scrolled into view
 * another way (clicked, or reached with the arrow keys) keeps the list's own room above and
 * below it (`scroll-py-3`, Task FW2), so its focus ring never meets the header's line. */
function showChosenSection(list: HTMLDivElement | null) {
  const tab = list?.querySelector<HTMLElement>('[role="tab"][data-state="active"]');
  if (!list || !tab) return;
  const top = tab.offsetParent === list ? tab.offsetTop : tab.offsetTop - list.offsetTop - list.clientTop;
  if (top < list.scrollTop || top + tab.offsetHeight > list.scrollTop + list.clientHeight) {
    list.scrollTop = top - (list.clientHeight - tab.offsetHeight) / 2;
  }
}

function General() {
  const [theme, setTheme] = useState<ThemeChoice>(loadTheme);
  const [textSize, setTextSize] = useState<TextSize>(loadTextSize);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const themeId = useId();
  const textSizeId = useId();
  useEffect(() => {
    if (ipc.isTauri()) ipc.appInfo().then(setInfo).catch(() => setInfo(null));
  }, []);
  return (
    <div className="space-y-4">
      <SettingsCard title="Appearance" description="Choose how harnessUI looks and how large text appears.">
        <div className="space-y-4">
          <div className="space-y-1.5">
            <p id={themeId} className="text-sm font-medium">
              Theme
            </p>
            <ChipGroup
              label="Theme"
              labelledBy={themeId}
              size="md"
              look="tabs"
              value={theme}
              options={THEMES}
              onChange={(next) => {
                setTheme(next);
                switchTheme(next);
              }}
            />
          </div>
          <div className="space-y-1.5">
            <p id={textSizeId} className="text-sm font-medium">
              {TEXT_SIZE.label}
            </p>
            <ChipGroup
              label={TEXT_SIZE.label}
              labelledBy={textSizeId}
              size="md"
              look="tabs"
              value={String(textSize)}
              options={TEXT_SIZES.map((pct) => ({ value: String(pct), label: TEXT_SIZE.choice(pct) }))}
              onChange={(v) => {
                const pct = Number(v) as TextSize;
                setTextSize(pct);
                applyTextSize(pct);
              }}
            />
          </div>
        </div>
      </SettingsCard>

      {ipc.isTauri() && (
        <SettingsCard title="Chat and agent limits" description="Defaults for replies, tool limits, and notifications.">
          <div className="space-y-4">
            <StepsPerTurn />
            <div className="border-t border-border/60 pt-4">
              <SameCallLimit />
            </div>
            <div className="border-t border-border/60 pt-4">
              <Notifications />
            </div>
            <div className="border-t border-border/60 pt-4">
              <DefaultSystemPrompt />
            </div>
          </div>
        </SettingsCard>
      )}

      {ipc.isTauri() && (
        <SettingsCard ariaLabel={EXPORT_WORDS.sectionTitle}>
          <YourChatsAndData />
        </SettingsCard>
      )}

      <SettingsCard title="About and updates">
        <section aria-label="About">
          <p className="text-sm text-fg-muted">
            {info
              ? `${info.name} ${info.version}${info.commit ? ` (build ${info.commit})` : ""} · ${info.os} ${info.arch}`
              : APP_NAME}
          </p>
          <p className="mt-1 text-xs text-fg-muted">
            Runs locally. No account, no telemetry. Licenses for bundled software are in
            THIRD-PARTY-NOTICES.md next to the app.
          </p>
        </section>
        {ipc.isTauri() && (
          <div className="space-y-4 border-t border-border/60 pt-4">
            <Updates />
            <div className="border-t border-border/60 pt-4">
              <ModelCatalog />
            </div>
          </div>
        )}
      </SettingsCard>
    </div>
  );
}

/**
 * [0.5.0 C2.2] Export all chats (and room for later backup/restore rows) in Settings -> General.
 * Kept in its own component with the export row first so later data actions add below it cleanly.
 */
function YourChatsAndData() {
  const [open, setOpen] = useState(false);
  const running = useExportAll((s) => s.running);
  const progress = useExportAll((s) => s.progress);
  const report = useExportAll((s) => s.report);
  const error = useExportAll((s) => s.error);
  const start = useExportAll((s) => s.start);
  const clearError = useExportAll((s) => s.clearError);

  return (
    <section aria-label={EXPORT_WORDS.sectionTitle} className="space-y-2">
      <h3 className="text-sm font-medium">{EXPORT_WORDS.sectionTitle}</h3>
      <div className="space-y-1.5">
        <div className="flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={running}
            onClick={() => setOpen(true)}
            className={SECONDARY_BUTTON}
          >
            {EXPORT_WORDS.exportAll}
          </button>
          <span className="min-w-0 text-xs text-fg-muted">{EXPORT_WORDS.exportAllHint}</span>
        </div>
        {running && progress && (
          <p role="status" className="text-xs text-fg-muted tabular-nums">
            {EXPORT_WORDS.exportingAll(progress.done, progress.total)}
          </p>
        )}
        {!running && report && (
          <div role="status" className="space-y-1 text-xs text-fg-muted break-words">
            <p>
              {report.saved === 0 && report.failed.length === 0
                ? EXPORT_WORDS.noChats
                : EXPORT_WORDS.exportedAll(report.saved, report.folder)}
            </p>
            {report.failed.length > 0 && (
              <p className="text-danger">{EXPORT_WORDS.exportAllFailed(failedTitles(report.failed))}</p>
            )}
          </div>
        )}
        {error && <ErrorBanner error={error} onDismiss={clearError} />}
      </div>
      <BackupRestore />
      <ExportChatDialog
        mode="all"
        open={open}
        onOpenChange={setOpen}
        onStartAll={(format, options, folder) => void start(format, options, folder)}
      />
    </section>
  );
}

const STEP_CHOICES = [25, 50, 100, 200];
const DEFAULT_STEPS = 50;

/** How many times the model may be called in one turn (setting "stepsPerTurn"). */
export function StepsPerTurn() {
  const [steps, setSteps] = useState<number>(DEFAULT_STEPS);
  const [error, setError] = useState<ErrorInfo | null>(null);
  useEffect(() => {
    let alive = true;
    ipc
      .getSetting<unknown>("stepsPerTurn")
      .then((v) => alive && setSteps(typeof v === "number" ? v : DEFAULT_STEPS))
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);
  async function choose(n: number) {
    const before = steps;
    setSteps(n);
    setError(null);
    try {
      await ipc.setSetting("stepsPerTurn", n);
    } catch (err) {
      setSteps(before);
      setError(toErrorInfo(err));
    }
  }
  // A value set some other way still shows as the current choice.
  const choices = STEP_CHOICES.includes(steps) ? STEP_CHOICES : [...STEP_CHOICES, steps].sort((a, b) => a - b);
  const stepsId = useId();
  return (
    <div className="space-y-1.5">
      <p id={stepsId} className="text-sm font-medium">
        Steps per turn
      </p>
      <ChipGroup
        look="tabs"
        label="Steps per turn"
        labelledBy={stepsId}
        size="md"
        value={String(steps)}
        options={choices.map((n) => ({ value: String(n), label: String(n) }))}
        onChange={(v) => void choose(Number(v))}
      />
      <p className="text-xs text-fg-muted">
        How many times the model may act before it stops and reports. A long task, such as installing
        software, needs more. When the limit is reached you can choose Continue.
      </p>
      {error && (
        <div className="mt-2">
          <ErrorBanner error={error} onDismiss={() => setError(null)} />
        </div>
      )}
    </div>
  );
}

/** The system prompt for chats without their own (setting "defaultSystemPrompt"). */
function DefaultSystemPrompt() {
  const [text, setText] = useState("");
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  useEffect(() => {
    let alive = true;
    ipc
      .getSetting<unknown>("defaultSystemPrompt")
      .then((v) => alive && setText(typeof v === "string" ? v : ""))
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);
  async function save() {
    setError(null);
    try {
      // An empty box means no default of our own: the built-in prompt is used.
      await ipc.setSetting("defaultSystemPrompt", text.trim() ? text : null);
      setSaved(true);
      setTimeout(() => setSaved(false), 1500);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }
  return (
    <section aria-label="Default system prompt">
      <label htmlFor="default-system-prompt" className="mb-1 block text-sm font-medium">
        Default system prompt
      </label>
      <p id="default-system-prompt-help" className="mb-2 text-xs text-fg-muted">
        Used by chats that have no system prompt of their own. Leave empty for the built-in one.
      </p>
      <textarea
        id="default-system-prompt"
        aria-describedby="default-system-prompt-help"
        value={text}
        onChange={(e) => setText(e.target.value)}
        rows={5}
        className="w-full rounded-md border border-border bg-bg-subtle p-2 font-mono text-xs"
      />
      <button
        type="button"
        onClick={() => void save()}
        className="mt-1 rounded-md border border-border px-3 py-1 text-sm hover:bg-bg-muted"
      >
        {saved ? "Saved" : "Save"}
      </button>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
    </section>
  );
}

function catalogInfo(i: FirstRunInfo) {
  return { sequence: i.catalogSequence, disabledReason: i.refreshDisabledReason };
}

/** The model catalog's version, and a signed refresh from the project's releases (11). */
function ModelCatalog() {
  const [info, setInfo] = useState<ReturnType<typeof catalogInfo> | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  useEffect(() => {
    let alive = true;
    ipc
      .firstRunInfo()
      .then((i) => alive && setInfo(catalogInfo(i)))
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);
  async function refresh() {
    setBusy(true);
    setError(null);
    setResult(null);
    const before = info?.sequence;
    try {
      const now = await ipc.refreshCatalog();
      setResult(now === before ? "The catalog is up to date." : `Updated to version ${now}.`);
      setInfo(catalogInfo(await ipc.firstRunInfo()));
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section aria-label="Model catalog">
      <h3 className="mb-1 text-sm font-medium">Model catalog</h3>
      <p className="mb-2 text-xs text-fg-muted">
        The list of suggested models. Refresh downloads a newer signed list from github.com.
      </p>
      <div className="flex flex-wrap items-center gap-2 text-sm">
        {info && <span>Catalog version {info.sequence}</span>}
        <button
          type="button"
          disabled={busy || !info || info.disabledReason !== null}
          aria-describedby={info?.disabledReason ? "catalog-refresh-reason" : undefined}
          onClick={() => void refresh()}
          className="flex items-center gap-1 rounded-md border border-border px-3 py-1 hover:bg-bg-muted disabled:opacity-40"
        >
          <RefreshCw size={12} aria-hidden className={busy ? "animate-spin" : ""} /> Refresh catalog
        </button>
        {result !== null && <span className="text-fg-muted">{result}</span>}
      </div>
      {info?.disabledReason && (
        <p id="catalog-refresh-reason" className="mt-1 text-xs text-fg-muted">
          {info.disabledReason}
        </p>
      )}
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
    </section>
  );
}

/**
 * Updates (0.0.8): the app checks github.com on its own, at start and every six hours, unless
 * the user turns that off here. A newer version is downloaded and its signature checked in the
 * background; then this section and the small "Update ready" box offer "Restart and update".
 * Nothing is installed without that click.
 */
export function Updates() {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  // The status could not be read, and none was read before it: the section says so. Try again
  // reads it again (`attempt` counts the tries).
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [installing, setInstalling] = useState(false);
  // The notice's error, and whether a read of the status gave it: that one can be tried again.
  const [error, setError] = useState<{ info: ErrorInfo; read: boolean } | null>(null);
  const replying = useApp((s) => turnChatId(s) !== null);
  useEffect(() => {
    let alive = true;
    let loaded = false;
    // A change that arrives before the status does cannot be applied yet, and the status may
    // have been read just before it: then read the status again, after the change.
    let missed = false;
    const read = () =>
      ipc
        .updateStatus()
        .then((s) => {
          if (!alive) return;
          loaded = true;
          setFailed(false);
          setStatus(s);
          if (missed) {
            missed = false;
            void read();
          }
        })
        .catch((e: unknown) => {
          if (!alive) return;
          // Said in the section, never dropped. A status read before this one stays on screen,
          // older than the change that was missed: the notice offers Try again.
          setError({ info: toErrorInfo(e), read: true });
          if (!loaded) setFailed(true);
        });
    // Checking, downloading, ready or failed, also when the automatic check does it.
    const stop = listenInEffect(() =>
      ipc.onUpdateState((state) => {
        if (!alive) return;
        if (!loaded) missed = true;
        else setStatus((cur) => (cur ? { ...cur, ...state } : cur));
      }),
    );
    void read();
    return () => {
      alive = false;
      stop();
    };
  }, [attempt]);
  const readAgain = () => {
    setError(null);
    setAttempt((n) => n + 1);
  };
  if (!status) {
    // Still reading: nothing to show yet.
    if (!failed) return null;
    return (
      <section aria-label="Updates">
        <h3 className="mb-1 text-sm font-medium">Updates</h3>
        <div className="flex flex-wrap items-center gap-2 text-sm">
          <span className="text-fg-muted">Couldn&apos;t check for updates.</span>
          <button type="button" onClick={readAgain} className="rounded-md border border-border px-3 py-1">
            Try again
          </button>
        </div>
        {error && <ErrorBanner error={error.info} onDismiss={() => setError(null)} />}
      </section>
    );
  }
  async function run(f: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError({ info: toErrorInfo(e), read: false });
    } finally {
      setBusy(false);
    }
  }
  async function checkNow() {
    await run(async () => {
      try {
        await ipc.checkForUpdate();
      } catch (e) {
        // A check that did not work is in the status line below; say it only once.
        if (toErrorInfo(e).code !== "update_check") throw e;
      }
      // What the check found, and whether a download started (it may already be running).
      const s = await ipc.updateStatus();
      setStatus(s);
    });
  }
  async function install() {
    setInstalling(true);
    setError(null);
    try {
      // On success the app restarts and this never returns.
      await ipc.installUpdate();
    } catch (e) {
      setError({ info: toErrorInfo(e), read: false });
    } finally {
      setInstalling(false);
    }
  }
  const line = updateLine(status);
  // The notes of the version that is ready, or else of the one found.
  const shown = status.ready ?? status.available;
  const notes = shown?.notes?.trim() ? shown.notes : null;
  const working = busy || status.checking || status.downloading !== null;
  return (
    <section aria-label="Updates">
      <h3 className="mb-1 text-sm font-medium">Updates</h3>
      {!status.configured ? (
        <p className="text-sm text-fg-muted">
          This build cannot update itself. New versions are on the project&apos;s GitHub releases page.
        </p>
      ) : (
        <div className="space-y-2 text-sm">
          <SwitchField
            label="Check for updates automatically (contacts github.com)"
            checked={status.autoCheck}
            onChange={(on) => {
              void run(async () => {
                await ipc.setUpdateAutoCheck(on);
                setStatus((cur) => (cur ? { ...cur, autoCheck: on } : cur));
              });
            }}
          />
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={working || installing}
              onClick={() => void checkNow()}
              className="rounded-md border border-border px-3 py-1 disabled:opacity-40"
            >
              Check now
            </button>
            {line && <span className={status.ready ? undefined : "text-fg-muted"}>{line}</span>}
            {status.ready && (
              <button
                type="button"
                disabled={installing || busy}
                onClick={() => void install()}
                className="rounded-lg btn-primary px-3 py-1 font-medium"
              >
                {installing ? "Updating…" : "Restart and update"}
              </button>
            )}
          </div>
          {status.ready && replying && <p className="text-xs text-fg-muted">Updating stops the current reply.</p>}
          {notes && (
            <div
              role="region"
              aria-label="Release notes"
              tabIndex={0}
              className="max-h-40 overflow-y-auto text-xs break-words whitespace-pre-wrap text-fg-muted"
            >
              {notes}
            </div>
          )}
        </div>
      )}
      {error && (
        <ErrorBanner
          error={error.info}
          onDismiss={() => setError(null)}
          action={error.read ? { label: "Try again", onClick: readAgain } : undefined}
        />
      )}
    </section>
  );
}

function HuggingFace() {
  const [saved, setSaved] = useState<boolean | null>(null);
  const [token, setToken] = useState("");
  const [account, setAccount] = useState<string | null>(null);
  const [mirror, setMirror] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  useEffect(() => {
    let alive = true;
    Promise.all([ipc.hubTokenStatus(), ipc.getHfEndpoint()])
      .then(([t, m]) => {
        if (!alive) return;
        setSaved(t.saved);
        setMirror(m ?? "");
      })
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);

  async function saveToken() {
    setBusy(true);
    setError(null);
    try {
      setAccount(await ipc.hubSetToken(token));
      setSaved(true);
      setToken("");
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function clearToken() {
    setError(null);
    try {
      await ipc.hubClearToken();
      setSaved(false);
      setAccount(null);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function saveMirror() {
    try {
      await ipc.setHfEndpoint(mirror.trim() || null);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  return (
    <div className="space-y-4 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <SettingsCard
        title="Hugging Face token"
        description="Only needed for gated models. It is checked with Hugging Face, kept in your system keychain, and sent only to huggingface.co."
      >
        {saved ? (
          <div className="flex flex-wrap items-center gap-3">
            <span className="rounded-full bg-success/15 px-2.5 py-0.5 text-xs font-medium text-success">
              {account ? `Saved (signed in as ${account})` : "A token is saved."}
            </span>
            <button type="button" className="text-xs text-fg-muted underline hover:text-fg" onClick={() => void clearToken()}>
              Remove
            </button>
          </div>
        ) : (
          <form
            className="flex flex-wrap gap-2 sm:flex-nowrap"
            onSubmit={(e) => {
              e.preventDefault();
              void saveToken();
            }}
          >
            <label className="sr-only" htmlFor="hf-token">
              Hugging Face token
            </label>
            <input
              id="hf-token"
              type="password"
              autoComplete="off"
              value={token}
              placeholder="hf_…"
              onChange={(e) => setToken(e.target.value)}
              className="min-w-0 flex-1 rounded-md border border-border bg-bg px-2.5 py-1.5"
            />
            <button
              type="submit"
              disabled={busy || !token.trim()}
              className="btn-primary rounded-md px-3.5 py-1.5 text-sm font-medium disabled:opacity-40"
            >
              {busy ? "Checking…" : "Save"}
            </button>
          </form>
        )}
      </SettingsCard>
      <SettingsCard
        title="Mirror (advanced)"
        description="For networks where huggingface.co is unreachable. Must be https. The token is never sent to a mirror, so gated models need the official site."
      >
        <div className="flex flex-wrap gap-2 sm:flex-nowrap">
          <label className="sr-only" htmlFor="hf-mirror">
            Mirror address
          </label>
          <input
            id="hf-mirror"
            value={mirror}
            placeholder="https://huggingface.co (default)"
            onChange={(e) => setMirror(e.target.value)}
            className="min-w-0 flex-1 rounded-md border border-border bg-bg px-2.5 py-1.5 font-mono text-xs"
          />
          <button
            type="button"
            onClick={() => void saveMirror()}
            className="rounded-md border border-border px-3.5 py-1.5 hover:bg-bg-muted"
          >
            Save
          </button>
        </div>
      </SettingsCard>
    </div>
  );
}

function formatMs(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`;
}

export function Diagnostics() {
  const [report, setReport] = useState<string | null>(null);
  const [savedTo, setSavedTo] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const runtime = useApp((s) => s.runtime);
  const talkTimings = useTalk((s) => s.lastTimings);

  async function run() {
    setError(null);
    // The timed generation replaces the loaded model: a reply, a model check or another
    // app's request using it is asked about first, the same as Reload (D3). Cancel runs
    // nothing; "Restart when it ends" waits, with the waiting line and its Cancel.
    const answer = await askBeforeChange(runtime);
    if (!answer) return;
    setBusy(true);
    try {
      let r = null as DiagnosticsReport | null;
      // The check goes on for minutes after its wait, so the waiting line follows the
      // backend's wait (`reloadWaiting`), named as a restart, and is not kept up for the
      // whole call: it shows, with a Cancel that works, only while the check waits.
      await runChange("reload", undefined, async () => {
        r = await ipc.runDiagnostics(runtime?.modelPath ?? null, backendWhenIdle(answer));
        return r !== null;
      });
      // null: the wait for the model was cancelled, which is not an error.
      if (r === null) return;
      setReport(r.text);
      setSavedTo(r.savedTo);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-4">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <SettingsCard
        title="Backend check"
        description="Checks every llama.cpp backend on this computer, lists the devices it finds and, if a model is loaded, times a short generation on each usable backend. Nothing is sent anywhere; the report is saved to the logs folder."
      >
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void run()}
            disabled={busy}
            className="btn-primary rounded-md px-3.5 py-1.5 text-sm font-medium disabled:opacity-50"
          >
            {busy ? "Running… (this can take a few minutes)" : "Run backend check"}
          </button>
          <button
            type="button"
            onClick={() => void ipc.openLogsFolder().catch((err) => setError(toErrorInfo(err)))}
            className="rounded-md border border-border px-3.5 py-1.5 text-sm hover:bg-bg-muted"
          >
            Open logs folder
          </button>
        </div>
      </SettingsCard>
      <SettingsCard title="Voice timings">
        <p data-talk-timings className="text-xs text-fg-muted">
          {talkTimings
            ? VOICE_D8.talkTimingsLine(
                formatMs(talkTimings.heardMs),
                formatMs(talkTimings.replyStartMs),
                formatMs(talkTimings.firstAudioMs),
              )
            : VOICE_D8.talkTimingsNone}
        </p>
      </SettingsCard>
      {report && (
        <>
          {/* The report names the loaded model's path: hidden and direction-changing characters
              show as codes, its lines stay. Copy report copies it as it was written. */}
          <pre className="max-h-72 overflow-auto rounded-md bg-bg-muted p-3 text-xs whitespace-pre-wrap">
            {visibleLines(report)}
          </pre>
          <div className="flex gap-3 text-xs">
            <button type="button" className="underline" onClick={() => void writeText(report)}>
              Copy report
            </button>
            {savedTo && (
              <span className="text-fg-muted">
                Saved to <bdi dir="ltr">{visiblePath(savedTo)}</bdi>
              </span>
            )}
          </div>
        </>
      )}
    </div>
  );
}

/** One page of Settings, with its own error boundary: a page that fails to draw shows a notice
 *  with Try again, and the other pages and the dialog keep working. Radix draws only the page
 *  shown, so another page chosen starts afresh. */
function Page(props: { section: SettingsSection; children: ReactNode }) {
  return (
    <PanelBoundary where="settings">
      <SettingsPage section={props.section}>{props.children}</SettingsPage>
    </PanelBoundary>
  );
}

function SettingsBody(props: {
  initial: SettingsSection;
  query: string;
  onQuery: (q: string) => void;
}) {
  const [section, setSection] = useState<SettingsSection>(props.initial);
  const { onQuery } = props;
  // A page's link to another page (Voice's and Studio's "see all" on the disk). The app opens
  // Settings on that page, which changes nothing when Settings was last opened on it: the page
  // is shown here then, with the whole list, as when it opens.
  useEffect(() => {
    const onOpen = (event: Event) => {
      const asked: unknown = (event as CustomEvent<unknown>).detail;
      setSection(typeof asked === "string" && isSettingsSection(asked) ? asked : "general");
      onQuery("");
    };
    window.addEventListener("app:open-settings", onOpen);
    return () => window.removeEventListener("app:open-settings", onOpen);
  }, [onQuery]);
  const tablistId = useId();
  const sections = useRef<HTMLDivElement | null>(null);
  const sectionList = useCallback((list: HTMLDivElement | null) => {
    sections.current = list;
    showChosenSection(list);
  }, []);
  const matches = useMemo(() => matchSections(props.query), [props.query]);
  const matchSet = useMemo(() => new Set<SettingsSection>(matches), [matches]);
  const trimmed = props.query.trim();
  const connectStatus = useConnect((s) => s.status);
  const connectDot =
    connectStatus?.state === "blocked"
      ? "bg-warning"
      : connectStatus?.sharing || connectStatus?.devices.some((d) => d.link.state === "connected")
        ? "bg-success"
        : null;

  const grouped = useMemo(
    () =>
      SETTINGS_GROUPS.map((g) => ({
        ...g,
        items: SETTINGS_SECTIONS.filter((s) => s.group === g.id && matchSet.has(s.value)),
      })).filter((g) => g.items.length > 0),
    [matchSet],
  );

  const selectOptions = useMemo(
    () =>
      SETTINGS_SECTIONS.filter((s) => matchSet.has(s.value)).map((s) => ({
        value: s.value,
        label: s.label,
      })),
    [matchSet],
  );
  const selectGroups = useMemo(
    () => grouped.map((g) => ({ label: g.label, values: g.items.map((s) => s.value) })),
    [grouped],
  );

  return (
    <Tabs.Root
      value={section}
      onValueChange={(v) => {
        if (isSettingsSection(v)) setSection(v);
      }}
      orientation="vertical"
      className="flex min-h-0 flex-1 max-[800px]:flex-col"
    >
      <div className="side-wall flex min-h-0 w-56 shrink-0 flex-col rounded-bl-2xl max-[800px]:rounded-none max-[800px]:w-auto max-[800px]:flex-row max-[800px]:flex-wrap max-[800px]:items-center max-[800px]:gap-2 max-[800px]:px-3 max-[800px]:py-2">
        <div className="p-3 pb-2 max-[800px]:min-w-0 max-[800px]:flex-1 max-[800px]:p-0">
          <div className="relative flex items-center">
            <Search size={13} className="pointer-events-none absolute left-2 text-fg-muted" aria-hidden />
            <input
              type="search"
              aria-label={SETTINGS_NAV_WORDS.search}
              aria-controls={tablistId}
              data-settings-search
              placeholder={SETTINGS_NAV_WORDS.search}
              value={props.query}
              onChange={(e) => props.onQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && matches.length > 0) {
                  e.preventDefault();
                  setSection(matches[0]!);
                }
              }}
              className={`no-native-clear w-full niche rounded-lg py-1.5 pr-6 pl-7 text-xs placeholder:text-fg-muted ${FOCUS_RING}`}
            />
            {props.query !== "" && (
              <button
                type="button"
                aria-label="Clear settings search"
                onClick={() => props.onQuery("")}
                className={`absolute right-1.5 grid size-5 place-items-center rounded-md text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
              >
                <X size={12} aria-hidden />
              </button>
            )}
          </div>
        </div>
        <div data-settings-picker className="min-w-0 flex-1 min-[800px]:hidden">
          <SelectField<SettingsSection>
            label={SETTINGS_NAV_WORDS.sectionPicker}
            hideLabel
            value={matchSet.has(section) ? section : null}
            placeholder={SETTINGS_NAV_WORDS.sectionPicker}
            options={selectOptions}
            groups={selectGroups}
            onChange={setSection}
            disabled={selectOptions.length === 0}
          />
        </div>
        {trimmed !== "" && matches.length === 0 ? (
          <p role="status" className="px-3 pb-2 text-xs text-fg-muted max-[800px]:w-full max-[800px]:px-0 max-[800px]:pb-0">
            {SETTINGS_NAV_WORDS.noMatch(trimmed)}
          </p>
        ) : trimmed !== "" ? (
          <p className="px-3 pb-1.5 text-xs text-fg-muted tabular-nums max-[800px]:hidden">
            {matches.length} of {SETTINGS_SECTIONS.length} sections
          </p>
        ) : null}
        <Tabs.List
          id={tablistId}
          ref={sectionList}
          className="relative isolate flex min-h-0 w-56 flex-1 flex-col gap-0.5 overflow-y-auto fade-foot scroll-py-6 p-3 pt-1 pb-6 max-[800px]:hidden"
          aria-label="Settings sections"
        >
          <MovingLight within={sections} watch={`${section} ${props.query}`} className="lit-row" />
          {grouped.map((g, gi) => (
            <div key={g.id} className="contents">
              <p
                aria-hidden="true"
                data-settings-group={g.id}
                className={`shrink-0 px-2.5 pb-1 text-meta font-medium ${gi === 0 ? "pt-0" : "pt-4"}`}
              >
                {g.label}
              </p>
              {g.items.map((s) => {
                const Icon = SECTION_ICONS[s.value];
                const dot = s.value === "myComputers" ? connectDot : null;
                return (
                  <Tabs.Trigger key={s.value} value={s.value} className={tabClass}>
                    <Icon size={15} className="icon-glass shrink-0 opacity-80" aria-hidden />
                    <span className="min-w-0 flex-1 truncate">{s.label}</span>
                    {dot && (
                      <span
                        aria-hidden
                        data-settings-status-dot={s.value}
                        className={`size-2 shrink-0 rounded-full ${dot}`}
                      />
                    )}
                  </Tabs.Trigger>
                );
              })}
            </div>
          ))}
        </Tabs.List>
      </div>
      <div className="min-w-0 flex-1 overflow-y-auto fade-foot px-7 py-6">
        <Tabs.Content value="general" className="tab-enter"><Page section="general"><General /></Page></Tabs.Content>
        <Tabs.Content value="prompts" className="tab-enter"><Page section="prompts"><SavedPrompts /></Page></Tabs.Content>
        <Tabs.Content value="schedules" className="tab-enter"><Page section="schedules"><ScheduleSettings /></Page></Tabs.Content>
        <Tabs.Content value="quickAsk" className="tab-enter"><Page section="quickAsk"><QuickAskSettings /></Page></Tabs.Content>
        <Tabs.Content value="handsFree" className="tab-enter">
          <Page section="handsFree">
            <HandsFreeSettings
              onOpenModels={() => {
                window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }));
              }}
              onOpenPermissions={() => {
                setSection("computer");
              }}
            />
          </Page>
        </Tabs.Content>
        <Tabs.Content value="runtime" className="tab-enter"><Page section="runtime"><LocalModels /><ModelCheck /></Page></Tabs.Content>
        <Tabs.Content value="endpoints" className="tab-enter"><Page section="endpoints"><Endpoints /></Page></Tabs.Content>
        <Tabs.Content value="myComputers" className="tab-enter"><Page section="myComputers"><MyComputers /></Page></Tabs.Content>
        <Tabs.Content value="huggingface" className="tab-enter"><Page section="huggingface"><HuggingFace /></Page></Tabs.Content>
        <Tabs.Content value="studio" className="tab-enter"><Page section="studio"><StudioSettings /></Page></Tabs.Content>
        <Tabs.Content value="voice" className="tab-enter"><Page section="voice"><VoiceSettings /></Page></Tabs.Content>
        <Tabs.Content value="disk" className="tab-enter"><Page section="disk"><DiskSettings /></Page></Tabs.Content>
        <Tabs.Content value="permissions" className="tab-enter"><Page section="permissions"><PermissionsSettings /></Page></Tabs.Content>
        <Tabs.Content value="browser" className="tab-enter"><Page section="browser"><BrowserSettings /></Page></Tabs.Content>
        <Tabs.Content value="computer" className="tab-enter"><Page section="computer"><ComputerSettings /></Page></Tabs.Content>
        <Tabs.Content value="git" className="tab-enter"><Page section="git"><GitSettings /></Page></Tabs.Content>
        <Tabs.Content value="search" className="tab-enter"><Page section="search"><SearchSettings /></Page></Tabs.Content>
        <Tabs.Content value="library" className="tab-enter"><Page section="library"><LibrarySettings /></Page></Tabs.Content>
        <Tabs.Content value="mcp" className="tab-enter"><Page section="mcp"><McpSettings /></Page></Tabs.Content>
        <Tabs.Content value="skills" className="tab-enter"><Page section="skills"><SkillsSettings /></Page></Tabs.Content>
        <Tabs.Content value="reverse" className="tab-enter"><Page section="reverse"><Reverse /></Page></Tabs.Content>
        <Tabs.Content value="otherApps" className="tab-enter"><Page section="otherApps"><OtherApps /></Page></Tabs.Content>
        <Tabs.Content value="audit" className="tab-enter"><Page section="audit"><AuditLogView /></Page></Tabs.Content>
        <Tabs.Content value="network" className="tab-enter"><Page section="network"><NetworkContacts /></Page></Tabs.Content>
        <Tabs.Content value="diagnostics" className="tab-enter"><Page section="diagnostics"><Diagnostics /><Benchmarks /></Page></Tabs.Content>
      </div>
    </Tabs.Root>
  );
}

export function SettingsDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initialTab?: string;
}) {
  const { open, onOpenChange } = props;
  const initial: SettingsSection = isSettingsSection(props.initialTab) ? props.initialTab : "general";
  const [queryState, setQueryState] = useState<{ key: string; value: string }>({ key: initial, value: "" });
  const query = queryState.key === initial ? queryState.value : "";
  const queryRef = useRef(query);
  useEffect(() => {
    queryRef.current = query;
  }, [query]);
  const setQuery = (value: string) => {
    queryRef.current = value;
    setQueryState({ key: initial, value });
  };
  // However it was closed (its button, Escape, or a page's link that leaves Settings), it opens
  // again with the whole list.
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (!open) setQueryState({ key: initial, value: "" });
  }

  // A page that opens Studio (Settings → Studio's Get models) leaves Settings: Studio is
  // shown under it. So does one that opens Voice, Models or a chat.
  useEffect(() => {
    if (!open) return;
    const close = () => onOpenChange(false);
    window.addEventListener("app:open-studio", close);
    window.addEventListener("app:open-voice", close);
    window.addEventListener("app:open-models", close);
    window.addEventListener("app:open-chat", close);
    return () => {
      window.removeEventListener("app:open-studio", close);
      window.removeEventListener("app:open-voice", close);
      window.removeEventListener("app:open-models", close);
      window.removeEventListener("app:open-chat", close);
    };
  }, [open, onOpenChange]);
  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content
          // Escape in a voice's name box (Voice's *Manage voices*) leaves the name as it was; it
          // does not close Settings. [0.6.0 B15.2] Escape in a non-empty search box clears it
          // instead of closing Settings; a second Escape closes Settings.
          onEscapeKeyDown={(e) => {
            if (e.target instanceof Element && e.target.closest("[data-voice-rename]")) {
              e.preventDefault();
              return;
            }
            if (e.target instanceof Element && e.target.closest("[data-settings-search]") && queryRef.current !== "") {
              e.preventDefault();
              setQuery("");
            }
          }}
          className="fixed top-1/2 left-1/2 flex h-[48rem] max-h-[86vh] [@media(max-height:28rem)]:max-h-[calc(100vh-3rem)] max-[800px]:h-[calc(100vh-1.5rem)] max-[800px]:max-h-[calc(100vh-1.5rem)] [@media(max-height:559px)]:h-[calc(100vh-1.5rem)] [@media(max-height:559px)]:max-h-[calc(100vh-1.5rem)] w-[56rem] max-w-[95vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface shadow-pop"
        >
          <div className="dialog-bar flex items-center justify-between rounded-t-2xl px-5 py-3">
            <Dialog.Title className="text-title">Settings</Dialog.Title>
            <Dialog.Close className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg" aria-label="Close settings">
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">App settings</Dialog.Description>
          <SettingsBody key={initial} initial={initial} query={query} onQuery={setQuery} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
