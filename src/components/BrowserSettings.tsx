import { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangle, Download, Trash2, X } from "lucide-react";
import { confirmBox } from "../lib/confirm";
import * as ipc from "../lib/ipc";
import type {
  AgentBrowserProgress,
  BrowserSettings as Settings,
  BrowserStatus,
  ErrorInfo,
  OwnBrowserStatus,
} from "../lib/types";
import { formatBytes } from "../lib/format";
import { BROWSER_CHATS, OLD_BROWSER } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { ErrorBanner } from "./ErrorBanner";
import { visiblePath } from "./FolderChip";
import { SettingsCard } from "./settings/SettingsPage";
import { SwitchField } from "./ui/SwitchField";

/** "about 200 MB": the download size to the nearest 10 MB. */
function roughSize(bytes: number): string {
  return `about ${Math.round(bytes / 1e7) * 10} MB`;
}

/**
 * Whether version `have` is older than `want`. Both are dotted numbers ("157.0.8103.50"),
 * compared number by number, as the app orders its own browser folders: "99.0.1.2" is older
 * than "157.0.8103.50" and "157.0.8103.100" is newer than "157.0.8103.50", which a comparison
 * of the text gets the wrong way round. Anything that is not dotted numbers is never called
 * older, so the page says nothing rather than something wrong.
 */
function isOlderVersion(have: string, want: string): boolean {
  const numbers = (v: string) => (/^\d+(\.\d+)*$/.test(v) ? v.split(".").map(Number) : null);
  const a = numbers(have);
  const b = numbers(want);
  if (!a || !b) return false;
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    if (a[i] !== b[i]) return (a[i] ?? 0) < (b[i] ?? 0);
  }
  return a.length < b.length;
}

/** The downloaded browser's version when it is older than the one this app comes with and the
 *  app can download the new one (a Mac); otherwise `null`. */
function olderBuild(own: OwnBrowserStatus): string | null {
  return own.state === "installed" && own.offered && own.version !== null && isOlderVersion(own.version, own.pinnedVersion)
    ? own.version
    : null;
}

/**
 * Settings → Browser: which browser the agent uses and how far it may go (9.3). On a Mac
 * with no browser the agent can drive, it also offers a one-click download; whether to
 * offer it is the backend's decision (`own.offered`), not this page's.
 */
export function BrowserSettings() {
  const [status, setStatus] = useState<BrowserStatus | null>(null);
  const [strict, setStrict] = useState("");
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [progress, setProgress] = useState<AgentBrowserProgress | null>(null);
  // The person pressed "Download the new version": the download is on its way before the first
  // progress arrives, and until it ends.
  const [starting, setStarting] = useState(false);
  // The new browser has arrived: said where the old browser's line was.
  const [updated, setUpdated] = useState(false);
  // [0.6.0 E4.2] Clearing saved sign-ins from the saved browser profile folder.
  const [clearingSignins, setClearingSignins] = useState(false);
  const [signinsCleared, setSigninsCleared] = useState(false);
  // Whether the last status showed an older build. When the next one does not and a browser is
  // installed, the new one has come in.
  const wasOld = useRef(false);
  // The strict sites as last read, in the box's words: only a box that still says them follows a
  // new read, so addresses typed and not saved yet outlive any other change on this page.
  const strictRead = useRef("");

  const refresh = useCallback(() => {
    void ipc
      .browserStatus()
      .then((s) => {
        const old = olderBuild(s.own) !== null;
        if (wasOld.current && !old && s.own.state === "installed") setUpdated(true);
        wasOld.current = old;
        setStatus(s);
        const before = strictRead.current;
        const now = s.settings.strictSites.join("\n");
        strictRead.current = now;
        setStrict((typed) => (typed === before ? now : typed));
      })
      .catch((e) => setError(toErrorInfo(e)));
  }, []);
  useEffect(refresh, [refresh]);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void ipc
      .onAgentBrowserProgress((p) => {
        if (!alive) return;
        if (p.finished) {
          setProgress(null);
          setStarting(false);
          if (p.error) setError(p.error);
          refresh();
        } else {
          setProgress(p);
        }
      })
      .then((u) => {
        if (alive) unlisten = u;
        else u();
      });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, [refresh]);

  async function downloadOwn() {
    try {
      setError(null);
      await ipc.downloadAgentBrowser();
      refresh();
    } catch (e) {
      setError(toErrorInfo(e));
    }
  }

  async function updateOwn() {
    try {
      setError(null);
      setUpdated(false);
      setStarting(true);
      await ipc.downloadAgentBrowser();
      refresh();
    } catch (e) {
      setStarting(false);
      setError(toErrorInfo(e));
    }
  }

  async function removeOwn(question: string) {
    if (!(await confirmBox(question))) return;
    try {
      await ipc.removeAgentBrowser();
      refresh();
    } catch (e) {
      setError(toErrorInfo(e));
    }
  }

  async function clearSavedSignins() {
    if (!(await confirmBox(BROWSER_CHATS.clearConfirm))) return;
    setError(null);
    setSigninsCleared(false);
    setClearingSignins(true);
    try {
      await ipc.clearBrowserSignins();
      setSigninsCleared(true);
      refresh();
    } catch (e) {
      setError(toErrorInfo(e));
    } finally {
      setClearingSignins(false);
    }
  }

  async function save(next: Settings) {
    try {
      await ipc.setBrowserSettings(next);
      refresh();
    } catch (e) {
      setError(toErrorInfo(e));
    }
  }

  async function saveStrict(settings: Settings) {
    try {
      await ipc.setBrowserSettings({ ...settings, strictSites: strict.split(/\s+/).filter(Boolean) });
      // What the box says is saved: it shows the list as it was stored.
      strictRead.current = strict;
      refresh();
    } catch (e) {
      setError(toErrorInfo(e));
    }
  }

  if (!status) return error ? <ErrorBanner error={error} onDismiss={() => setError(null)} /> : null;
  const s = status.settings;
  const own = status.own;
  // While a newer build downloads, the older one is still the one installed, so the status says
  // "installed" and only the events (or the press) tell that a download is on its way.
  const downloading = own.state === "downloading" || progress !== null || starting;
  const oldFrom = olderBuild(own);
  // Offered only when nothing else can be used; an installed or half-downloaded one always
  // shows, so it can be removed.
  const showOwn = own.state !== "notInstalled" || (own.offered && !status.found && !s.path);
  const pct = progress && progress.total > 0 ? Math.min(100, (progress.done / progress.total) * 100) : 0;
  // The download's bar, with Stop: shown in place of the first download's button, and under the
  // old browser's line while the new version comes in.
  const bar = (
    <div>
      <div
        className="h-1.5 overflow-hidden rounded bg-bg-muted"
        role="progressbar"
        aria-label="Browser download"
        aria-valuenow={Math.round(pct)}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <div className="h-full bg-accent" style={{ width: `${pct}%` }} />
      </div>
      <div className="mt-1 flex items-center justify-between text-xs text-fg-muted">
        <span>
          {progress?.unpacking
            ? "Checking and unpacking…"
            : `${formatBytes(progress?.done ?? own.bytesDone)} of ${formatBytes(own.downloadBytes)}`}
        </span>
        {!progress?.unpacking && (
          <button
            type="button"
            onClick={() => void ipc.cancelAgentBrowserDownload().catch((e) => setError(toErrorInfo(e)))}
            className="flex items-center gap-1 hover:text-danger"
          >
            <X size={13} aria-hidden /> Stop
          </button>
        )}
      </div>
    </div>
  );
  return (
    <div className="space-y-4 text-sm">
      <p className="text-xs text-fg-muted">{BROWSER_CHATS.settingsLine}</p>
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <SettingsCard title="Browser used">
        {status.found ? (
          <>
            <p>{status.kind}</p>
            <p className="font-mono text-xs break-all text-fg-muted">
              <bdi dir="ltr">{visiblePath(status.found)}</bdi>
            </p>
          </>
        ) : (
          // The reason can name the browser chosen in Settings: its path with hidden characters as codes.
          <p className="text-warning">{status.unavailable && visiblePath(status.unavailable)}</p>
        )}
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() =>
              void ipc
                .chooseBrowserPath(false)
                .then(refresh)
                .catch((e) => setError(toErrorInfo(e)))
            }
            className="rounded-md border border-border bg-surface px-3 py-1 hover:bg-bg-muted"
          >
            Choose a browser…
          </button>
          {s.path && (
            <button
              type="button"
              onClick={() =>
                void ipc
                  .chooseBrowserPath(true)
                  .then(refresh)
                  .catch((e) => setError(toErrorInfo(e)))
              }
              className="px-3 py-1 text-fg-muted underline"
            >
              Use the installed one
            </button>
          )}
        </div>
      </SettingsCard>
      <SettingsCard
        headingId="saved-signins-title"
        title={BROWSER_CHATS.savedHeading}
        description={BROWSER_CHATS.savedHelp}
      >
        <div className="flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={clearingSignins}
            onClick={() => void clearSavedSignins()}
            className="inline-flex items-center gap-1.5 rounded-md border border-border bg-surface px-3 py-1 hover:bg-bg-muted disabled:opacity-60"
          >
            <Trash2 size={13} aria-hidden />
            {clearingSignins ? BROWSER_CHATS.clearing : BROWSER_CHATS.clearButton}
          </button>
          {signinsCleared && (
            <p role="status" className="text-xs text-fg-muted">
              {BROWSER_CHATS.cleared}
            </p>
          )}
        </div>
      </SettingsCard>
      {showOwn && (
        <SettingsCard headingId="own-browser-title" title="A browser for the agent">
          {own.state === "installed" ? (
            <>
              <p>Installed (version {own.version}).</p>
              <p className="text-xs text-fg-muted">
                {own.inUse
                  ? "The agent uses this browser."
                  : status.found
                    ? `Not in use: ${status.kind} is used instead.`
                    : "Not in use."}
              </p>
            </>
          ) : (
            <p>
              No browser the agent can use was found on this Mac. Safari cannot be driven by the agent. You can
              download one here.
            </p>
          )}
          {oldFrom !== null && (
            <div className="space-y-2">
              <p>{OLD_BROWSER.line(oldFrom, own.pinnedVersion)}</p>
              {downloading ? (
                <>
                  <button
                    type="button"
                    disabled
                    className="inline-flex items-center gap-1.5 rounded-md bg-accent px-3 py-1 text-accent-fg disabled:opacity-60"
                  >
                    <Download size={13} aria-hidden /> {OLD_BROWSER.downloading}
                  </button>
                  {progress !== null && bar}
                </>
              ) : (
                <button
                  type="button"
                  onClick={() => void updateOwn()}
                  className="inline-flex items-center gap-1.5 rounded-md bg-accent px-3 py-1 text-accent-fg"
                >
                  <Download size={13} aria-hidden /> {OLD_BROWSER.download}
                </button>
              )}
            </div>
          )}
          {updated && oldFrom === null && own.state === "installed" && <p role="status">{OLD_BROWSER.done}</p>}
          <p className="text-xs text-fg-muted">
            It is Google&apos;s &ldquo;Chrome for Testing&rdquo; build, used only by the agent with its own profile. It
            does not update itself. The alternative that stays up to date is to install Google Chrome or Microsoft
            Edge: the agent then uses that instead.
          </p>
          {own.state === "installed" ? (
            <button
              type="button"
              disabled={downloading}
              onClick={() => void removeOwn("Remove the agent's browser? You can download it again later.")}
              className="inline-flex items-center gap-1.5 rounded-md border border-border bg-surface px-3 py-1 hover:bg-bg-muted disabled:opacity-60"
            >
              <Trash2 size={13} aria-hidden /> Remove
            </button>
          ) : downloading ? (
            bar
          ) : (
            <div className="flex flex-wrap items-center gap-3">
              {own.offered && (
                <button
                  type="button"
                  onClick={() => void downloadOwn()}
                  className="inline-flex items-center gap-1.5 rounded-md bg-accent px-3 py-1 text-accent-fg"
                >
                  <Download size={13} aria-hidden />
                  {own.state === "partial"
                    ? `Continue the download (${formatBytes(own.bytesDone)} of ${formatBytes(own.downloadBytes)} done)`
                    : `Download a browser for the agent (${roughSize(own.downloadBytes)})`}
                </button>
              )}
              {own.state === "partial" && (
                <button
                  type="button"
                  onClick={() => void removeOwn("Delete the part that is already downloaded?")}
                  className="text-xs text-fg-muted underline"
                >
                  Delete the partial download
                </button>
              )}
            </div>
          )}
        </SettingsCard>
      )}
      <SettingsCard title="Network and connection">
        <SwitchField
          label="Allow pages on private networks (your router, a NAS, an intranet)."
          description="This computer's own addresses stay blocked, including the local model server."
          checked={s.allowPrivateNetworks}
          onChange={(checked) => void save({ ...s, allowPrivateNetworks: checked })}
        />
        <SwitchField
          label="Connect through a local port instead of a pipe, for sites that refuse automated browsers."
          description={
            s.loopbackPort ? (
              <span className="mt-1 flex items-start gap-1 text-xs text-warning">
                <AlertTriangle size={12} className="mt-0.5 shrink-0" aria-hidden />
                While the agent&apos;s browser runs, any program on this computer can connect to that port and control it.
              </span>
            ) : undefined
          }
          checked={s.loopbackPort}
          onChange={(checked) => void save({ ...s, loopbackPort: checked })}
        />
      </SettingsCard>
      <SettingsCard ariaLabel="Strict sites">
        <div className="space-y-1.5">
          <label className="font-semibold text-fg" htmlFor="strict-sites">
            Strict sites
          </label>
          <p className="text-xs text-fg-muted">
            On these sites, data a page sends in the background (not only form submissions) also asks first. One address
            per line, e.g. https://bank.example.
          </p>
        </div>
        <textarea
          id="strict-sites"
          value={strict}
          onChange={(e) => setStrict(e.target.value)}
          rows={3}
          className="w-full rounded-md border border-border bg-bg p-2 font-mono text-xs"
        />
        <button
          type="button"
          onClick={() => void saveStrict(s)}
          className="rounded-md border border-border bg-surface px-3 py-1 hover:bg-bg-muted"
        >
          Save strict sites
        </button>
      </SettingsCard>
    </div>
  );
}
