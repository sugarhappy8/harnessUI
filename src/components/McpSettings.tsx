import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, ChevronRight, Plus, RotateCw, Trash2 } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { confirmBox } from "../lib/confirm";
import * as ipc from "../lib/ipc";
import { listenInEffect } from "../lib/listen";
import type { McpImportPreview, McpServerDto, McpSignInEvent, ToolDto } from "../lib/types";
import { MCP_SIGN_IN } from "../lib/words";
import { toErrorInfo } from "../store/app";
import { ErrorBanner } from "./ErrorBanner";
import { visiblePath } from "./FolderChip";
import { CheckboxField } from "./ui/CheckboxField";
import { SwitchField } from "./ui/SwitchField";
import { Tip } from "./ui/Tip";
import { FOCUS_RING } from "./ui/styles";
import { EmptyPanel } from "./light/Scene";
import { ICON_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON, SMALL_BUTTON } from "./studio/styles";
import { StatusPill, type PillTone } from "./settings/parts";
import { SettingsCard } from "./settings/SettingsPage";
import { LINE_BUTTON } from "./settings/styles";
import type { ErrorInfo } from "../lib/types";

/** What to install when a server's runtime is missing (section 15). */
function missingRuntimeHint(reason: string): { label: string; url: string } | null {
  if (reason.includes("Node.js")) return { label: "Install Node.js", url: "https://nodejs.org/en/download" };
  if (reason.includes("uv (Python)")) return { label: "Install uv", url: "https://docs.astral.sh/uv/getting-started/installation/" };
  if (reason.includes("Docker")) return { label: "Install Docker Desktop", url: "https://www.docker.com/products/docker-desktop/" };
  return null;
}

function stateText(s: McpServerDto): { text: string; tone: PillTone } {
  switch (s.state.type) {
    case "ready":
      return { text: s.signedIn ? MCP_SIGN_IN.signedIn : MCP_SIGN_IN.running, tone: "success" };
    case "starting":
      return { text: MCP_SIGN_IN.starting, tone: "plain" };
    case "needsSignIn":
      return { text: MCP_SIGN_IN.needsSignIn, tone: "warning" };
    case "failed":
      return { text: MCP_SIGN_IN.failed, tone: "danger" };
    default:
      return { text: s.enabled ? MCP_SIGN_IN.stopped : MCP_SIGN_IN.off, tone: "plain" };
  }
}

/** One external tool's switches (D6, D10). */
function ToolRow(props: { tool: ToolDto; onChange: () => void; onError: (e: ErrorInfo) => void }) {
  const t = props.tool;
  async function save(enabled: boolean, allowAnyArgs: boolean, alwaysAsk: boolean) {
    try {
      await ipc.setMcpToolPref(t.server, t.original, enabled, allowAnyArgs, alwaysAsk);
      props.onChange();
    } catch (e) {
      props.onError(toErrorInfo(e));
    }
  }
  return (
    <li className="py-2.5 first:pt-1 last:pb-1">
      <div className="flex items-start gap-2">
        <div className="mt-0.5">
          <CheckboxField
            label={`Offer ${t.original} to the model`}
            hideLabel
            checked={t.available}
            disabled={t.schemaError !== null}
            onChange={(checked) => void save(checked, t.allowAnyArgs, t.alwaysAsk)}
          />
        </div>
        <div className="min-w-0 flex-1">
          <div className="font-mono text-xs">
            {t.original}
            {t.destructive && <span className="ml-2 text-warning">destructive</span>}
            {t.changed && <span className="ml-2 text-warning">changed since you last reviewed it</span>}
          </div>
          <p className="text-xs whitespace-pre-wrap text-fg-muted">{t.description}</p>
          {t.schemaError && <p className="text-xs text-danger">Disabled: {t.schemaError}</p>}
          <div className="mt-1 flex flex-wrap gap-4 text-xs">
            <CheckboxField
              label={<span className="text-xs">Allow any arguments when allowed for a chat</span>}
              checked={t.allowAnyArgs}
              onChange={(checked) => void save(t.available, checked, t.alwaysAsk)}
            />
            <CheckboxField
              label={<span className="text-xs">Always ask</span>}
              checked={t.alwaysAsk}
              onChange={(checked) => void save(t.available, t.allowAnyArgs, checked)}
            />
          </div>
        </div>
        <span className="text-xs text-fg-muted">~{t.tokenEstimate} tokens</span>
      </div>
    </li>
  );
}

function ServerRow(props: {
  server: McpServerDto;
  signInEvent?: McpSignInEvent | null;
  onChange: () => void;
  onError: (e: ErrorInfo) => void;
}) {
  const s = props.server;
  const ev = props.signInEvent ?? null;
  const [open, setOpen] = useState(false);
  const [tools, setTools] = useState<ToolDto[]>([]);
  const [authBusy, setAuthBusy] = useState(false);
  const st = stateText(s);
  const loadTools = useCallback(() => {
    if (!s.builtin) void ipc.listServerTools(s.name).then(setTools).catch(() => setTools([]));
  }, [s.builtin, s.name]);
  useEffect(() => {
    if (open) loadTools();
  }, [open, loadTools, s.toolCount]);

  const act = (f: () => Promise<void>) => () =>
    void f()
      .then(props.onChange)
      .catch((e) => props.onError(toErrorInfo(e)));

  const waiting = ev?.state === "waiting";
  const showSignIn = !s.builtin && s.kind === "http" && s.id !== null && s.state.type === "needsSignIn" && !waiting;
  const showSignOut = !s.builtin && s.kind === "http" && s.id !== null && Boolean(s.signedIn) && !waiting;

  return (
    <li className="slab overflow-clip rounded-xl">
      <div className="flex flex-wrap items-center gap-2 px-3 py-2">
        <button type="button" aria-expanded={open} aria-label="Show details" onClick={() => setOpen(!open)} className={ICON_BUTTON}>
          <ChevronRight size={14} aria-hidden className={`transition-transform duration-150 ${open ? "rotate-90" : ""}`} />
        </button>
        <div className="min-w-0 flex-1">
          <div className="font-medium">
            {s.name} {s.builtin && <span className="text-xs font-normal text-fg-muted">built in</span>}
          </div>
          {/* The program and its arguments with hidden and right-to-left characters as codes. */}
          <div
            className="truncate font-mono text-xs text-fg-muted"
            title={visiblePath(s.summary)} // title: shows the whole cut-off name
          >
            <bdi dir="ltr">{visiblePath(s.summary)}</bdi>
          </div>
        </div>
        <StatusPill tone={st.tone}>{st.text}</StatusPill>
        <span className="text-xs text-fg-muted">{s.toolCount} tools</span>
        {showSignIn && (
          <button
            type="button"
            disabled={authBusy}
            onClick={() => {
              if (s.id === null) return;
              setAuthBusy(true);
              void ipc
                .mcpSignIn(s.id)
                .catch((e) => props.onError(toErrorInfo(e)))
                .finally(() => setAuthBusy(false));
            }}
            className={`${PRIMARY_BUTTON} text-xs`}
          >
            {MCP_SIGN_IN.signIn}
          </button>
        )}
        {waiting && s.id !== null && (
          <button
            type="button"
            onClick={() => void ipc.mcpCancelSignIn(s.id!).catch((e) => props.onError(toErrorInfo(e)))}
            className={`${SECONDARY_BUTTON} text-xs`}
          >
            {MCP_SIGN_IN.cancel}
          </button>
        )}
        {showSignOut && (
          <button
            type="button"
            disabled={authBusy}
            onClick={() => {
              if (s.id === null) return;
              setAuthBusy(true);
              void ipc
                .mcpSignOut(s.id)
                .then(props.onChange)
                .catch((e) => props.onError(toErrorInfo(e)))
                .finally(() => setAuthBusy(false));
            }}
            className={`${SECONDARY_BUTTON} text-xs`}
          >
            {MCP_SIGN_IN.signOut}
          </button>
        )}
        {!s.builtin && (
          <>
            <SwitchField
              label={<span className="sr-only">{s.enabled ? `Turn ${s.name} off` : `Turn ${s.name} on`}</span>}
              checked={s.enabled}
              onChange={(checked) => act(() => ipc.setMcpServerEnabled(s.name, checked))()}
            />
            <Tip content="Restart">
              {/* A server that is switched off has nothing running to restart. */}
              <button
                type="button"
                aria-label="Restart"
                disabled={!s.enabled}
                onClick={act(() => ipc.restartMcpServer(s.name))}
                className={ICON_BUTTON}
              >
                <RotateCw size={14} aria-hidden />
              </button>
            </Tip>
            <Tip content="Remove">
              <button
                type="button"
                aria-label="Remove"
                className={ICON_BUTTON}
                onClick={act(async () => {
                  if (await confirmBox(`Remove ${s.name}? Its saved secrets are deleted from the keychain.`))
                    await ipc.removeMcpServer(s.name);
                })}
              >
                <Trash2 size={14} aria-hidden />
              </button>
            </Tip>
          </>
        )}
      </div>
      {waiting && (
        <div role="status" className="groove enter-fade px-3.5 py-2 text-xs text-fg-muted">
          {ev?.host ? `${MCP_SIGN_IN.signInAt(ev.host)} ${MCP_SIGN_IN.waiting}` : MCP_SIGN_IN.waiting}
        </div>
      )}
      {ev && ev.state === "timedOut" && (
        <div role="status" className="groove enter-fade bg-warning/10 px-3.5 py-2 text-xs text-warning">
          {MCP_SIGN_IN.timedOut}
        </div>
      )}
      {ev && ev.state === "failed" && ev.error && (
        <div role="alert" className="groove enter-fade bg-danger/10 px-3.5 py-2 text-xs text-danger">
          {ev.error}
        </div>
      )}
      {open && (
        <div className="groove enter-fade space-y-2 px-3.5 py-3 text-sm">
          {s.state.type === "failed" && (
            <div className="space-y-1">
              <p className="text-danger whitespace-pre-wrap">{s.state.reason}</p>
              {(() => {
                const hint = missingRuntimeHint(s.state.reason);
                return hint ? (
                  <p className="text-xs">
                    <button type="button" className="text-accent underline" onClick={() => void openUrl(hint.url)}>
                      {hint.label}
                    </button>
                    , then restart the server.
                  </p>
                ) : null;
              })()}
            </div>
          )}
          {s.protocolVersion && <p className="text-xs text-fg-muted">Protocol {s.protocolVersion}</p>}
          {!s.builtin && (
            <>
              <p className="text-xs text-fg-muted">
                Tools of a new server start off. Turn on the ones you want offered to the model; each chat can still
                switch them off.
              </p>
              <ul className="divide-y divide-border/60">
                {tools.map((t) => (
                  <ToolRow key={t.exposed} tool={t} onChange={loadTools} onError={props.onError} />
                ))}
              </ul>
            </>
          )}
          {s.stderrTail.length > 0 && (
            <details className="group/fold">
              <summary className={`flex w-fit cursor-pointer list-none items-center gap-1 rounded text-xs text-fg-muted select-none hover:text-fg [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}>
                <ChevronRight size={13} aria-hidden className="shrink-0 transition-transform group-open/fold:rotate-90" />
                Server log (last lines)
              </summary>
              <pre className="niche mt-1.5 max-h-48 overflow-auto rounded-lg p-2.5 font-mono text-xs whitespace-pre-wrap">
                {s.stderrTail.join("\n")}
              </pre>
            </details>
          )}
        </div>
      )}
    </li>
  );
}

/** Pasting a config: preview, the "runs as you" warning, then add (9.2, 13.4). */
function AddServers(props: { onDone: () => void; onError: (e: ErrorInfo) => void }) {
  const [json, setJson] = useState("");
  const [preview, setPreview] = useState<McpImportPreview[] | null>(null);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [moveCredentials, setMoveCredentials] = useState(true);
  const [ack, setAck] = useState(false);

  async function check() {
    try {
      const p = await ipc.previewMcpConfig(json);
      setPreview(p);
      setChosen(new Set(p.filter((x) => !x.exists).map((x) => x.name)));
      setAck(false);
    } catch (e) {
      props.onError(toErrorInfo(e));
    }
  }

  async function add() {
    try {
      await ipc.addMcpServers(json, [...chosen], moveCredentials);
      setJson("");
      setPreview(null);
      props.onDone();
    } catch (e) {
      props.onError(toErrorInfo(e));
    }
  }

  return (
    <div className="slab enter space-y-3 rounded-2xl p-4">
      <label className="block text-sm font-medium" htmlFor="mcp-json">
        Paste a configuration (mcpServers or servers JSON, as used by Claude Desktop, Cursor or VS Code)
      </label>
      <textarea
        id="mcp-json"
        value={json}
        onChange={(e) => (setJson(e.target.value), setPreview(null))}
        rows={6}
        spellCheck={false}
        className="w-full niche rounded-lg px-2.5 py-2 font-mono text-xs"
        placeholder='{ "mcpServers": { "example": { "command": "npx", "args": ["-y", "some-mcp-server"] } } }'
      />
      {!preview && (
        <button
          type="button"
          disabled={!json.trim()}
          onClick={() => void check()}
          className="rounded-lg btn-primary px-3 py-1.5 text-sm font-medium"
        >
          Check
        </button>
      )}
      {preview && (
        <div className="space-y-2">
          <ul className="space-y-1">
            {preview.map((p) => (
              <li key={p.name} className="niche rounded-lg p-2.5 text-sm">
                <CheckboxField
                  alignTop
                  disabled={p.exists}
                  checked={chosen.has(p.name)}
                  onChange={(checked) => {
                    const next = new Set(chosen);
                    if (checked) next.add(p.name);
                    else next.delete(p.name);
                    setChosen(next);
                  }}
                  label={
                    <span className="block min-w-0">
                      <span className="font-medium">{p.name}</span>{" "}
                      <span className="text-xs text-fg-muted">{p.kind}</span>
                      {p.exists && <span className="ml-2 text-xs text-warning">a server with this name exists</span>}
                      <bdi dir="ltr" className="block font-mono text-xs break-all text-fg-muted">
                        {visiblePath(p.summary)}
                      </bdi>
                      {p.findings.length > 0 && (
                        <span className="block text-xs text-warning">
                          Looks like credentials: {p.findings.map((f) => f.what).join("; ")}
                        </span>
                      )}
                      {(p.envKeys.length > 0 || p.headerKeys.length > 0) && (
                        <span className="block text-xs text-fg-muted">
                          Saved in the system keychain: {[...p.envKeys, ...p.headerKeys].join(", ")}
                        </span>
                      )}
                    </span>
                  }
                />
              </li>
            ))}
          </ul>
          {preview.some((p) => p.findings.length > 0) && (
            <SwitchField
              label="Move the credentials found above to the system keychain (recommended)"
              checked={moveCredentials}
              onChange={setMoveCredentials}
            />
          )}
          <div className="flex items-start gap-2 rounded-lg bg-warning/10 p-3 text-sm">
            <AlertTriangle size={16} className="mt-0.5 shrink-0 text-warning" aria-hidden />
            <CheckboxField
              alignTop
              checked={ack}
              onChange={setAck}
              label="A local server runs as a program on this computer with your permissions: it can read and change your files and use your network, whatever the model asks. A remote server receives what the model sends it. Only add servers you trust."
            />
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              disabled={!ack || chosen.size === 0}
              onClick={() => void add()}
              className="rounded-lg btn-primary px-3 py-1.5 text-sm font-medium"
            >
              Add {chosen.size === 1 ? "server" : `${chosen.size} servers`}
            </button>
            <button type="button" onClick={() => setPreview(null)} className={SMALL_BUTTON}>
              Back
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

/** [0.0.6] Setting: the owner's saved servers renamed at start because a built-in server now has their name. */
const RENAMED_SERVERS = "mcpRenamedServers";

interface RenamedServer {
  from: string;
  to: string;
  /** Some of its tools that were on are off now: their new names could not be told for sure. */
  toolsOff?: boolean;
}

/** Says once which saved servers have a new name, until the owner closes the note. */
function RenamedNote() {
  const [renamed, setRenamed] = useState<RenamedServer[]>([]);
  useEffect(() => {
    void ipc
      .getSetting<RenamedServer[]>(RENAMED_SERVERS)
      .then((v) => setRenamed(Array.isArray(v) ? v : []))
      .catch(() => setRenamed([]));
  }, []);
  if (renamed.length === 0) return null;
  const close = () => {
    setRenamed([]);
    void ipc.setSetting(RENAMED_SERVERS, []).catch(() => undefined);
  };
  return (
    <div role="status" className="slab enter flex items-start gap-2 rounded-xl p-3 text-sm">
      <div className="min-w-0 flex-1 space-y-1">
        {renamed.map((r) => (
          <p key={`${r.from}\n${r.to}`}>
            Your server "{r.from}" is now called "{r.to}", because the app now has a built-in server with that name.
            {r.toolsOff
              ? " It works as before, with the same settings, but some of its tools were switched off because their names changed too. Switch them on again in a chat's Tools panel."
              : " It works as before, with the same settings."}
          </p>
        ))}
      </div>
      <button type="button" onClick={close} className="raised rounded-lg px-2.5 py-1 text-xs">
        OK
      </button>
    </div>
  );
}

export function McpSettings() {
  const [servers, setServers] = useState<McpServerDto[]>([]);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [signInByServer, setSignInByServer] = useState<Record<number, McpSignInEvent>>({});

  const refresh = useCallback(() => {
    void ipc
      .listMcpServers()
      .then(setServers)
      .catch((e) => setError(toErrorInfo(e)));
  }, []);

  useEffect(() => {
    refresh();
    // [0.0.7 P6] Stopped even when it starts after this cleanup ran.
    const stopMcp = listenInEffect(() => ipc.onMcpChanged(refresh));
    const stopSignIn =
      typeof ipc.onMcpSignIn === "function"
        ? listenInEffect(() =>
            ipc.onMcpSignIn((ev) => {
              setSignInByServer((prev) => ({ ...prev, [ev.serverId]: ev }));
              if (ev.state === "signedIn") refresh();
            }),
          )
        : () => undefined;
    return () => {
      stopMcp();
      stopSignIn();
    };
  }, [refresh]);

  return (
    <div className="space-y-4">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <RenamedNote />
      {adding && (
        <AddServers
          onDone={() => {
            setAdding(false);
            refresh();
          }}
          onError={setError}
        />
      )}
      <SettingsCard
        title="Connected servers"
        description="External MCP servers give the model extra tools. New tools start turned off until you enable them."
        action={
          !adding ? (
            <button
              type="button"
              onClick={() => setAdding(true)}
              className={LINE_BUTTON}
            >
              <Plus size={14} aria-hidden className="text-accent" /> Add servers
            </button>
          ) : undefined
        }
      >
        {servers.length === 0 ? (
          <EmptyPanel scene="tools" size="sm">
            No MCP servers configured yet.
          </EmptyPanel>
        ) : (
          <ul className="space-y-2">
            {servers.map((s) => (
              <ServerRow
                key={s.name}
                server={s}
                signInEvent={s.id !== null ? (signInByServer[s.id] ?? null) : null}
                onChange={refresh}
                onError={setError}
              />
            ))}
          </ul>
        )}
      </SettingsCard>
    </div>
  );
}
