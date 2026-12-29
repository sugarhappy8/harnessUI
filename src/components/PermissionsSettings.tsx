import { useEffect, useState } from "react";
import { FolderPlus, Trash2, TriangleAlert } from "lucide-react";
import * as ipc from "../lib/ipc";
import type { ApprovedFolder, AuditRow, ErrorInfo, HotkeyStatus } from "../lib/types";
import { AUDIT_REDACTED, AUDIT_RETENTION, CONFINE, PROJECT_WORDS, SETTINGS_PLAIN_WORDS } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { useTerminalConfinement } from "../store/terminalConfinement";
import { useApprovalMode, type ApprovalModeName } from "../lib/approvalMode";
import { APPROVAL_MODES, MODE_LOOK } from "./AllowAllButton";
import { ErrorBanner } from "./ErrorBanner";
import { visiblePath } from "./FolderChip";
import { EmptyPanel } from "./light/Scene";
import { PageNotice } from "./settings/parts";
import { AdvancedFold, SettingsCard } from "./settings/SettingsPage";
import { LINE_BUTTON } from "./settings/styles";
import { ConfirmDialog } from "./studio/ConfirmDialog";
import { RadioField } from "./ui/RadioField";
import { SelectField } from "./ui/SelectField";
import { SwitchField } from "./ui/SwitchField";
import { FOCUS_RING } from "./ui/styles";

/** Approved folders for every chat, and the stop hotkey. */
export function PermissionsSettings() {
  const [folders, setFolders] = useState<ApprovedFolder[]>([]);
  const [hotkey, setHotkey] = useState<HotkeyStatus | null>(null);
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<ErrorInfo | null>(null);

  useEffect(() => {
    let alive = true;
    Promise.all([ipc.listApprovedFolders(null), ipc.stopHotkeyStatus()])
      .then(([f, h]) => {
        if (!alive) return;
        setFolders(f);
        setHotkey(h);
        setDraft(h.accelerator);
      })
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);

  async function add() {
    try {
      const f = await ipc.approveFolder(null);
      if (f) setFolders(await ipc.listApprovedFolders(null));
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function remove(folder: ApprovedFolder) {
    try {
      if (folder.projectId != null) {
        await ipc.removeProjectFolder(folder.projectId);
      } else {
        await ipc.removeApprovedFolder(folder.id);
      }
      setFolders(await ipc.listApprovedFolders(null));
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function saveHotkey() {
    try {
      setHotkey(await ipc.setStopHotkey(draft));
    } catch (err) {
      setError(toErrorInfo(err));
      setHotkey(await ipc.stopHotkeyStatus());
    }
  }

  return (
    <div className="space-y-4 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <DefaultApprovalMode onError={setError} />
      <SettingsCard
        title="Folders tools may use in every chat"
        description="File tools can only read and write inside approved folders. To approve a folder for one chat only, open Tools in that chat and use Folders for this chat. The app's own data and program folders are never reachable."
        action={
          <button
            type="button"
            onClick={() => void add()}
            className={LINE_BUTTON}
          >
            <FolderPlus size={14} aria-hidden className="text-accent" /> Approve a folder…
          </button>
        }
      >
        <ul className="space-y-1.5">
          {folders.map((f) => (
            <li key={f.id} className="niche flex items-center gap-2 rounded-lg px-3 py-2">
              <bdi
                dir="ltr"
                className="min-w-0 flex-1 truncate font-mono text-xs"
                title={visiblePath(f.path)} // title: shows the whole cut-off name
              >
                {visiblePath(f.path)}
              </bdi>
              {f.projectId != null && (
                <span className="shrink-0 niche rounded-full px-2 py-0.5 text-xs text-fg-muted">
                  {PROJECT_WORDS.projectTag(visiblePath(f.projectName ?? ""))}
                </span>
              )}
              <button
                type="button"
                aria-label={`Remove ${visiblePath(f.path)}`}
                onClick={() => void remove(f)}
                className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-danger"
              >
                <Trash2 size={13} aria-hidden />
              </button>
            </li>
          ))}
          {folders.length === 0 && <li className="text-xs text-fg-muted">No folders approved for all chats.</li>}
        </ul>
      </SettingsCard>
      <SettingsCard
        title="Stop hotkey"
        description="Stops whatever the model is doing, even when this window is in the background. Format: Control+Alt+Backspace."
      >
        {hotkey && !hotkey.registered && (
          <PageNotice icon={TriangleAlert} tone="warning">
            <p className="pt-1 text-xs">
              The stop hotkey is not active: {hotkey.error ?? "it could not be registered"}. Choose a
              different combination.
            </p>
          </PageNotice>
        )}
        <div className="flex flex-wrap gap-2">
          <label className="sr-only" htmlFor="hotkey">
            Stop hotkey
          </label>
          <input
            id="hotkey"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            className="w-64 niche rounded-lg px-2.5 py-1.5 font-mono text-xs"
          />
          <button
            type="button"
            onClick={() => void saveHotkey()}
            className="raised rounded-lg px-3 py-1.5"
          >
            Save
          </button>
        </div>
      </SettingsCard>
      <TerminalConfinementSection onError={setError} />
      <AdvancedFold>
        <TerminalPassThrough onError={setError} />
      </AdvancedFold>
    </div>
  );
}

/**
 * The mode every chat starts in: Ask first (where a new install starts), Allow all or Full
 * access. A choice saves at once.
 */
function DefaultApprovalMode(props: { onError: (e: ErrorInfo) => void }) {
  const { onError } = props;
  const mode = useApprovalMode((s) => s.defaultMode);
  useEffect(() => {
    let alive = true;
    useApprovalMode
      .getState()
      .loadDefault()
      .catch((e) => alive && onError(toErrorInfo(e)));
    return () => {
      alive = false;
    };
  }, [onError]);
  async function save(next: ApprovalModeName) {
    try {
      await useApprovalMode.getState().setDefault(next);
    } catch (e) {
      onError(toErrorInfo(e));
    }
  }
  function choose(next: ApprovalModeName) {
    if (next === mode) return;
    void save(next);
  }
  return (
    <SettingsCard
      title="Approvals"
      description="Every chat starts in the mode you choose here, and changing it also changes chats you switched by hand. To change one chat only, use the shield button in the chat's header."
    >
      <RadioField<ApprovalModeName>
        label="Every chat starts in"
        hideLabel
        value={mode}
        onChange={choose}
        options={APPROVAL_MODES.map((m) => ({
          value: m.mode,
          label: m.label,
          description: m.description,
          activeClassName: m.mode !== "ask" ? MODE_LOOK[m.mode].text : undefined,
        }))}
      />
    </SettingsCard>
  );
}

/**
 * [0.6.5 E3.6] Global switch to run terminal commands unconfined (macOS). On systems without
 * OS confinement, shows one plain line instead of the switch.
 */
function TerminalConfinementSection(props: { onError: (e: ErrorInfo) => void }) {
  const { onError } = props;
  const available = useTerminalConfinement((s) => s.available);
  const unconfined = useTerminalConfinement((s) => s.unconfined);
  const loaded = useTerminalConfinement((s) => s.loaded);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    void useTerminalConfinement.getState().load();
  }, []);

  async function toggle(next: boolean) {
    setSaving(true);
    try {
      await useTerminalConfinement.getState().setUnconfined(next);
    } catch (e) {
      onError(toErrorInfo(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div data-terminal-confinement>
      <SettingsCard title="Terminal confinement">
        {!loaded ? null : available ? (
          <div className="space-y-2">
            <SwitchField
              checked={unconfined}
              disabled={saving}
              onChange={(next) => void toggle(next)}
              label={CONFINE.switchLabel}
              description={CONFINE.switchHelp}
            />
            <p className="text-xs text-fg-muted">{CONFINE.readsNote}</p>
          </div>
        ) : (
          <p className="text-xs text-fg-muted">{CONFINE.notOnThisSystem}</p>
        )}
      </SettingsCard>
    </div>
  );
}

/** Variables the terminal passes through although their names look secret (9.3). */
function TerminalPassThrough(props: { onError: (e: ErrorInfo) => void }) {
  const [text, setText] = useState("");
  const [saved, setSaved] = useState(false);
  useEffect(() => {
    void ipc
      .getTerminalPassThrough()
      .then((names) => setText(names.join(" ")))
      .catch(() => undefined);
  }, []);
  async function save() {
    try {
      const names = await ipc.setTerminalPassThrough(text.split(/[\s,]+/).filter(Boolean));
      setText(names.join(" "));
      setSaved(true);
      setTimeout(() => setSaved(false), 1500);
    } catch (e) {
      props.onError(toErrorInfo(e));
    }
  }
  return (
    <section className="space-y-2">
      <h3 className="text-section">{SETTINGS_PLAIN_WORDS.terminalEnv.title}</h3>
      <div className="flex gap-2">
        <label className="sr-only" htmlFor="pass-through">
          {SETTINGS_PLAIN_WORDS.terminalEnv.field}
        </label>
        <input
          id="pass-through"
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="e.g. NPM_TOKEN"
          className="w-80 niche rounded-lg px-2 py-1 font-mono text-xs"
        />
        <button type="button" onClick={() => void save()} className="raised rounded-lg px-3 py-1.5">
          {saved ? "Saved" : "Save"}
        </button>
      </div>
      <p className="text-xs text-fg-muted">{SETTINGS_PLAIN_WORDS.terminalEnv.help}</p>
    </section>
  );
}

const DECISIONS = [
  ["__any__", "Any decision"],
  ["allow_once", "Allowed once"],
  ["allow_for_chat", "Allowed for the chat"],
  ["allowed_by_grant", "Allowed by an earlier grant"],
  ["allowed_by_mode", "Allowed by Allow all or Full access"],
  ["allowed_without_prompt", "Allowed without asking"],
  ["denied", "Denied"],
  ["cancelled", "Cancelled"],
  ["refused_by_policy", "Refused by policy"],
] as const;

/** The note on an audit row of an action that ran because the chat was in Full access.
 *  The stored decision is `allowed_by_mode`, as for Allow all (FULL_ACCESS_NOTE in
 *  src-tauri/src/approvals.rs; keep the two in step). */
export const FULL_ACCESS_NOTE = "Full access";

/** [0.7.0 C14] Note on an audit row auto-allowed during a scheduled turn. */
export const SCHEDULE_NOTE = "Scheduled task";

/** Whether the row's note only names the mode that let the call through. */
function noteNamesMode(decision: string, note: string | null): boolean {
  return (
    (decision === "allowed_by_mode" && note === FULL_ACCESS_NOTE) ||
    (decision === "allowed_without_prompt" && note === SCHEDULE_NOTE)
  );
}

/** How a stored decision reads in the table. */
export function decisionLabel(decision: string, note: string | null = null): string {
  if (decision === "allowed_by_mode") {
    return noteNamesMode(decision, note) ? "allowed by Full access" : "allowed by Allow all";
  }
  if (decision === "allowed_without_prompt" && note === SCHEDULE_NOTE) {
    return AUDIT_RETENTION.scheduledDecision;
  }
  return decision.replaceAll("_", " ");
}

const RETENTION_OPTIONS = [
  { value: "forever", label: AUDIT_RETENTION.forever },
  { value: "30", label: AUDIT_RETENTION.days(30) },
  { value: "90", label: AUDIT_RETENTION.days(90) },
  { value: "365", label: AUDIT_RETENTION.days(365) },
];

/** Every tool call with its decision and result (13.7), plus E2.6 retention & erase controls. */
export function AuditLogView() {
  const [rows, setRows] = useState<AuditRow[]>([]);
  const [tool, setTool] = useState("");
  const [decision, setDecision] = useState("");
  const [keepDays, setKeepDays] = useState<string>("forever");
  const [eraseOpen, setEraseOpen] = useState(false);
  const [statusNote, setStatusNote] = useState<string | null>(null);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    ipc
      .listAudit({ tool: tool || null, decision: decision || null, limit: 500 })
      .then((r) => alive && setRows(r))
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, [tool, decision]);

  useEffect(() => {
    let alive = true;
    try {
      const fn = ipc.getAuditKeepDays;
      if (typeof fn !== "function") return;
      Promise.resolve(fn())
        .then((d) => alive && setKeepDays(d == null ? "forever" : String(d)))
        .catch(() => undefined);
    } catch {
      return;
    }
    return () => {
      alive = false;
    };
  }, []);

  async function onRetentionChange(next: string) {
    const days = next === "forever" ? null : Number(next);
    try {
      const savedDays = await ipc.setAuditKeepDays(days);
      setKeepDays(savedDays == null ? "forever" : String(savedDays));
      setRows(await ipc.listAudit({ tool: tool || null, decision: decision || null, limit: 500 }));
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function confirmErase() {
    setEraseOpen(false);
    try {
      const count = await ipc.eraseAuditHistory();
      setRows([]);
      setStatusNote(AUDIT_RETENTION.erased(count));
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  async function exportAs(format: "jsonl" | "csv") {
    try {
      const path = await ipc.exportAudit({ tool: tool || null, decision: decision || null }, format);
      if (path) setSaved(path);
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  return (
    <div className="groove space-y-3 pt-5 text-sm">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <SelectField
            label={AUDIT_RETENTION.keepLabel}
            value={keepDays}
            options={RETENTION_OPTIONS}
            onChange={(v) => void onRetentionChange(v)}
          />
        </div>
        <button
          type="button"
          onClick={() => setEraseOpen(true)}
          className={`${LINE_BUTTON} text-danger`}
        >
          {AUDIT_RETENTION.eraseButton}
        </button>
      </div>
      {statusNote && (
        <p role="status" className="text-xs text-fg-muted">
          {statusNote}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <label className="sr-only" htmlFor="audit-tool">
          Tool
        </label>
        <input
          id="audit-tool"
          value={tool}
          placeholder="Filter by tool"
          onChange={(e) => setTool(e.target.value)}
          className={`niche min-h-8 min-w-40 max-w-64 flex-1 rounded-lg px-2.5 py-1 text-sm ${FOCUS_RING}`}
        />
        <SelectField
          label="Decision"
          hideLabel
          value={decision === "" ? "__any__" : decision}
          options={DECISIONS.map(([value, label]) => ({ value, label }))}
          onChange={(v) => setDecision(v === "__any__" ? "" : v)}
        />
        <div className="ml-auto flex gap-2 text-xs">
          <button type="button" className={LINE_BUTTON} onClick={() => void exportAs("jsonl")}>
            Export JSON Lines
          </button>
          <button type="button" className={LINE_BUTTON} onClick={() => void exportAs("csv")}>
            Export CSV
          </button>
        </div>
      </div>
      {saved && <p className="text-xs text-fg-muted">Saved to {saved}</p>}
      <div className="slab max-h-[min(32rem,60vh)] overflow-auto rounded-xl px-1.5 pb-1">
        <table className="w-full text-left text-xs">
          <thead className="sticky top-0 z-10 bg-surface text-fg-muted">
            <tr>
              <th className="border-b border-border px-2 py-1.5 font-medium">Time</th>
              <th className="border-b border-border px-2 py-1.5 font-medium">Tool</th>
              <th className="border-b border-border px-2 py-1.5 font-medium">What</th>
              <th className="border-b border-border px-2 py-1.5 font-medium">Decision</th>
              <th className="border-b border-border px-2 py-1.5 font-medium">Result</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.id} className="border-b border-border/60 align-top last:border-b-0">
                <td className="px-2 py-1.5 whitespace-nowrap">{new Date(r.ts).toLocaleString()}</td>
                <td className="px-2 py-1.5">{r.tool}</td>
                <td
                  className={
                    r.redacted
                      ? "max-w-xs truncate px-2 py-1.5 italic text-fg-muted"
                      : "max-w-xs truncate px-2 py-1.5"
                  }
                  title={r.redacted ? AUDIT_REDACTED.tooltip : r.preview} // title: shows the whole cut-off name
                >
                  {r.redacted ? AUDIT_REDACTED.label : r.preview}
                </td>
                <td className="px-2 py-1.5">
                  {decisionLabel(r.decision, r.note)}
                  {r.note && !noteNamesMode(r.decision, r.note) ? ` (“${r.note}”)` : ""}
                </td>
                <td className="px-2 py-1.5">{r.result_status ?? "—"}</td>
              </tr>
            ))}
            {rows.length === 0 && (
              <tr>
                <td colSpan={5}>
                  <EmptyPanel scene="tools" size="sm" className="py-8">
                    No tool calls yet.
                  </EmptyPanel>
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
      <ConfirmDialog
        open={eraseOpen}
        onOpenChange={setEraseOpen}
        title={AUDIT_RETENTION.eraseTitle}
        body={AUDIT_RETENTION.eraseBody}
        cancelLabel="Cancel"
        actionLabel={AUDIT_RETENTION.eraseConfirm}
        destructive
        onConfirm={() => void confirmErase()}
      />
    </div>
  );
}
