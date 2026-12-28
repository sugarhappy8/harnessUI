import { useCallback, useEffect, useRef, useState } from "react";
import { Cloud, Pencil, Plus, Trash2 } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import * as ipc from "../../lib/ipc";
import type { ErrorInfo, Provider, ProviderKind } from "../../lib/types";
import { SETTINGS_PLAIN_WORDS, tokensWithWords } from "../../lib/words";
import { toErrorInfo, useApp } from "../../store/app";
import { ErrorBanner } from "../ErrorBanner";
import { SelectField } from "../ui/SelectField";
import { SwitchField } from "../ui/SwitchField";
import { Tip } from "../ui/Tip";
import { AdvancedFold, SettingsCard } from "./SettingsPage";
import {
  COMPANY_CHOICES,
  CONTEXT_CHOICES,
  ENDPOINT_CHOICES,
  SERVER_CHOICES,
  abilitiesOf,
  choiceFor,
  hostOf,
  originOf,
  switchChoice,
} from "./endpointPresets";

// Settings → Endpoints: the servers and cloud AI companies the app can chat through. [0.0.7
// P5] Ready-made choices for Anthropic, OpenAI, OpenRouter and abliteration.ai (pick one,
// paste the key), a context size for each endpoint, Edit, and a "Cloud" mark on an endpoint
// on the internet. The backend checks every value again when it is saved: it refuses an API
// key over plain http:// to a server on the internet, and a saved key for a new address.
// [0.1.0] Each card says what its endpoint can do ("Chat · Pictures · Video"): OpenRouter and
// OpenAI also make pictures (and OpenRouter video) in Studio.

interface Form {
  /** The endpoint being edited; `null` for a new one. */
  id: number | null;
  kind: ProviderKind;
  name: string;
  baseUrl: string;
  apiKey: string;
  /** The endpoint has a key saved. An empty box keeps it while the address keeps its
   *  scheme, host and port; a key is never sent to a new address. */
  keySaved: boolean;
  /** The address the saved key is for. */
  savedUrl: string | null;
  /** "Remove the saved key" is ticked. */
  removeKey: boolean;
  /** `null`: Automatic. */
  contextLength: number | null;
}

/** The saved key stays with the endpoint as the form now stands. */
function keyStays(form: Form): boolean {
  if (!form.keySaved || form.removeKey || form.savedUrl === null) return false;
  const saved = originOf(form.savedUrl);
  return saved !== null && saved === originOf(form.baseUrl);
}

function newForm(): Form {
  const first = ENDPOINT_CHOICES[0]!;
  return {
    id: null,
    kind: first.kind,
    name: first.name,
    baseUrl: first.baseUrl,
    apiKey: "",
    keySaved: false,
    savedUrl: null,
    removeKey: false,
    contextLength: null,
  };
}

function editForm(p: Provider): Form {
  return {
    id: p.id,
    kind: p.kind,
    name: p.name,
    baseUrl: p.baseUrl,
    apiKey: "",
    keySaved: p.hasApiKey,
    savedUrl: p.baseUrl,
    removeKey: false,
    contextLength: p.contextLength ?? null,
  };
}

/** The tooltip of an endpoint's "Cloud" mark. */
export function cloudTitle(baseUrl: string): string {
  return `Chats with this endpoint's models go to ${hostOf(baseUrl)}.`;
}

export function Endpoints() {
  const [providers, setProviders] = useState<Provider[]>([]);
  const [form, setForm] = useState<Form | null>(null);
  const [status, setStatus] = useState<Record<number, string>>({});
  const [error, setError] = useState<ErrorInfo | null>(null);
  const refreshModelOptions = useApp((s) => s.refreshModelOptions);
  // A save on its way: a second press of Save would add the new endpoint twice.
  const savingRef = useRef(false);
  // The list was read, so a row that is not in it is new.
  const listedRef = useRef(false);
  // Counts the new forms opened: a save answered late leaves a later one alone.
  const newFormRef = useRef(0);
  const [saving, setSaving] = useState(false);

  /** Reads the list again; `null` when it could not be read. */
  const load = useCallback(async () => {
    try {
      const listed = await ipc.listProviders();
      setProviders(listed);
      listedRef.current = true;
      return listed;
    } catch (err) {
      setError(toErrorInfo(err));
      return null;
    }
  }, []);
  useEffect(() => {
    let alive = true;
    ipc
      .listProviders()
      .then((p) => {
        if (!alive) return;
        setProviders(p);
        listedRef.current = true;
      })
      .catch((err) => alive && setError(toErrorInfo(err)));
    return () => {
      alive = false;
    };
  }, []);

  async function test(id: number) {
    setStatus((s) => ({ ...s, [id]: "Checking…" }));
    try {
      const models = await ipc.testProvider(id);
      setStatus((s) => ({ ...s, [id]: `Connected · ${models.length} model(s)` }));
      await refreshModelOptions();
    } catch (err) {
      setStatus((s) => ({ ...s, [id]: toErrorInfo(err).message }));
    }
  }

  async function save() {
    if (!form || savingRef.current) return;
    savingRef.current = true;
    setSaving(true);
    setError(null);
    const known = listedRef.current ? new Set(providers.map((p) => p.id)) : null;
    const opened = newFormRef.current;
    let id: number;
    try {
      const saved = await ipc.saveProvider({
        id: form.id,
        name: form.name.trim() || choiceFor(form.kind).name,
        kind: form.kind,
        baseUrl: form.baseUrl.trim(),
        apiKey: form.apiKey.trim() || null,
        // Removed on request, or left behind when the address moved without a new key.
        clearApiKey: form.keySaved && form.apiKey.trim() === "" && !keyStays(form),
        contextLength: form.contextLength,
      });
      setForm(null);
      id = saved.id;
    } catch (err) {
      setError(toErrorInfo(err));
      // A key the keychain refused leaves the rest of the endpoint saved: the list shows it, and
      // Save pressed again goes on with a new one there rather than adding it once more.
      const listed = await load();
      const url = form.baseUrl.trim().replace(/\/+$/u, "");
      const added =
        form.id === null && known
          ? listed?.find((p) => !known.has(p.id) && p.kind === form.kind && p.baseUrl === url)
          : undefined;
      if (added && newFormRef.current === opened) {
        setForm((now) =>
          now?.id === null ? { ...now, id: added.id, keySaved: added.hasApiKey, savedUrl: added.baseUrl } : now,
        );
      }
      return;
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
    await load();
    try {
      // The open chat's "Cloud" mark and Thinking switch follow the edited endpoint. Before the
      // test below, which can last until the network gives up: another chat may be open by then.
      const { activeChatId, openChat } = useApp.getState();
      if (activeChatId != null) await openChat(activeChatId);
    } catch (err) {
      setError(toErrorInfo(err));
    }
    // Lists its models for the model picker at once, and says whether the key works.
    await test(id);
  }

  async function remove(id: number) {
    setError(null);
    try {
      await ipc.deleteProvider(id);
      await load();
      await refreshModelOptions();
    } catch (err) {
      setError(toErrorInfo(err));
    }
  }

  function openPage(url: string) {
    openUrl(url).catch((err) =>
      setError({
        ...toErrorInfo(err),
        message: "The page could not be opened in your browser.",
        nextStep: `Go to ${url} in your browser.`,
      }),
    );
  }

  const choice = form ? choiceFor(form.kind) : null;
  const company = choice?.company;
  const stays = form ? keyStays(form) : false;
  const keyMoved = !!form && form.keySaved && !form.removeKey && !stays;
  const automatic = company?.defaultContext ?? null;
  const contextOptions =
    form?.contextLength != null && !CONTEXT_CHOICES.includes(form.contextLength)
      ? [...CONTEXT_CHOICES, form.contextLength].sort((a, b) => a - b)
      : CONTEXT_CHOICES;

  return (
    <div className="space-y-4">
      {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
      <SettingsCard
        title="Connected endpoints"
        description="API keys are kept in your system keychain and sent only to their endpoint."
        action={
          !form ? (
            <button
              type="button"
              onClick={() => {
                newFormRef.current += 1;
                setForm(newForm());
              }}
              className="inline-flex items-center gap-1.5 rounded-md border border-border bg-surface px-2.5 py-1 text-xs font-medium text-accent hover:bg-bg-muted"
            >
              <Plus size={14} aria-hidden /> Add an endpoint
            </button>
          ) : undefined
        }
      >
        {providers.length === 0 && !form ? (
          <p className="text-xs text-fg-muted">
            No endpoints added yet. Add a cloud AI company or local server such as Ollama or LM Studio.
          </p>
        ) : (
          <ul className="space-y-2">
            {providers.map((p) => {
              const isComputer = p.computer === true || p.kind === "computer";
              if (isComputer) {
                return (
                  <li
                    key={p.id}
                    data-endpoint-computer
                    className="flex items-center gap-2 rounded-lg border border-border bg-surface/60 px-3 py-2.5 text-sm"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="flex flex-wrap items-center gap-1.5 font-medium">
                        {p.name}
                        <span className="rounded-full border border-border bg-bg-muted/50 px-2 py-0.5 text-xs font-normal text-fg-muted">
                          My computers
                        </span>
                      </p>
                      <p className="text-xs text-fg-muted">Managed in Settings → My computers.</p>
                    </div>
                  </li>
                );
              }
              return (
                <li
                  key={p.id}
                  className="flex items-center gap-2 rounded-lg border border-border bg-surface px-3 py-2.5 text-sm"
                >
                  <div className="min-w-0 flex-1">
                    <p className="flex flex-wrap items-center gap-1.5 font-medium">
                      {p.name}
                      {p.cloud && (
                        <Tip content={cloudTitle(p.baseUrl)}>
                          <span
                            data-cloud-mark
                            tabIndex={0}
                            className="flex items-center gap-1 rounded-full border border-border bg-bg-muted/40 px-2 py-0.5 text-xs font-normal text-fg-muted"
                          >
                            <Cloud size={12} aria-hidden />
                            Cloud
                            <span className="sr-only">: {cloudTitle(p.baseUrl)}</span>
                          </span>
                        </Tip>
                      )}
                      <span data-abilities className="text-xs font-normal text-fg-muted">
                        {abilitiesOf(p.kind)}
                      </span>
                    </p>
                    <p className="truncate text-xs text-fg-muted">
                      {p.baseUrl}
                      {p.hasApiKey ? " · API key saved" : ""}
                      {p.contextLength != null ? ` · at most ${tokensWithWords(p.contextLength)}` : ""}
                    </p>
                    {status[p.id] && <p className="mt-0.5 text-xs">{status[p.id]}</p>}
                  </div>
                  <button
                    type="button"
                    className="rounded-md border border-border px-2.5 py-1 text-xs hover:bg-bg-muted"
                    onClick={() => void test(p.id)}
                  >
                    Test
                  </button>
                  <Tip content="Edit">
                    <button
                      type="button"
                      aria-label={`Edit ${p.name}`}
                      onClick={() => setForm(editForm(p))}
                      className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg"
                    >
                      <Pencil size={14} aria-hidden />
                    </button>
                  </Tip>
                  <Tip content={`Remove ${p.name}`}>
                    <button
                      type="button"
                      aria-label={`Remove ${p.name}`}
                      onClick={() => void remove(p.id)}
                      className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-danger"
                    >
                      <Trash2 size={14} aria-hidden />
                    </button>
                  </Tip>
                </li>
              );
            })}
          </ul>
        )}
        {form && choice && (
          <form
            aria-label={form.id === null ? "New endpoint" : `Edit ${form.name}`}
            className="grid grid-cols-[7rem_1fr] items-center gap-2.5 rounded-lg border border-border bg-surface p-3.5 text-sm"
            onSubmit={(e) => {
              e.preventDefault();
              void save();
            }}
          >
            <span className="text-sm">Company or server</span>
            <SelectField<ProviderKind>
              label="Company or server"
              hideLabel
              value={form.kind}
              options={[
                ...COMPANY_CHOICES.map((c) => ({ value: c.kind, label: c.label })),
                ...SERVER_CHOICES.map((c) => ({ value: c.kind, label: c.label })),
              ]}
              groups={[
                { label: "AI companies (with your API key)", values: COMPANY_CHOICES.map((c) => c.kind) },
                { label: "Servers", values: SERVER_CHOICES.map((c) => c.kind) },
              ]}
              onChange={(kind) => setForm({ ...form, kind, ...switchChoice(form, form.kind, kind) })}
            />
            {company && (
              <p data-company-note className="col-span-2 text-xs text-fg-muted">
                Chats that use its models go to {company.name}: your messages, the files you attach
                and what tools return. Get an API key at{" "}
                <button type="button" className="underline" onClick={() => openPage(company.keyUrl)}>
                  {company.keyPage}
                </button>
                .
              </p>
            )}
            <label htmlFor="p-name">Name</label>
            <input
              id="p-name"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              className="rounded-md border border-border bg-bg px-2.5 py-1.5"
            />
            <label htmlFor="p-url">Address</label>
            <input
              id="p-url"
              required
              value={form.baseUrl}
              onChange={(e) => setForm({ ...form, baseUrl: e.target.value })}
              className="rounded-md border border-border bg-bg px-2.5 py-1.5 font-mono text-xs"
            />
            <label htmlFor="p-key">API key</label>
            <input
              id="p-key"
              type="password"
              autoComplete="off"
              required={!!company && !stays}
              value={form.apiKey}
              placeholder={stays ? "saved (leave empty to keep it)" : company ? "paste your key" : "optional"}
              aria-describedby={keyMoved ? "p-key-moved" : undefined}
              onChange={(e) => setForm({ ...form, apiKey: e.target.value })}
              className="rounded-md border border-border bg-bg px-2.5 py-1.5"
            />
            {keyMoved && (
              <p id="p-key-moved" className="col-span-2 text-xs text-fg-muted">
                The saved key is for {hostOf(form.savedUrl ?? "")} and is not sent to a new address.
                {company ? " Paste the key for this address." : " Paste a key if this server needs one."}
              </p>
            )}
            {form.keySaved && (
              <div className="col-span-2">
                <SwitchField
                  label="Remove the saved key"
                  checked={form.removeKey}
                  onChange={(removeKey) => setForm({ ...form, removeKey })}
                />
              </div>
            )}
            <span className="text-sm">Context size</span>
            <SelectField
              label="Context size"
              hideLabel
              value={form.contextLength === null ? "__auto__" : String(form.contextLength)}
              options={[
                { value: "__auto__", label: "Automatic" },
                ...contextOptions.map((n) => ({
                  value: String(n),
                  label: `at most ${tokensWithWords(n)}`,
                })),
              ]}
              onChange={(v) => setForm({ ...form, contextLength: v === "__auto__" ? null : Number(v) })}
            />
            <p id="p-ctx-help" className="col-span-2 text-xs text-fg-muted">
              How much of a chat the app sends with each message at most.{" "}
              {company && automatic !== null
                ? `Automatic: what the server reports for each model, at most ${tokensWithWords(automatic)}${
                    company.contextNote ? ` (${company.contextNote})` : ""
                  }. A long chat sends up to this much with every message, and the company charges for each token.`
                : "Automatic: what the server reports for each model, or else the size chosen under Advanced for servers that report none."}
              {company && automatic !== null && form.contextLength !== null && form.contextLength > automatic
                ? " A larger size uses much more of your credit with every message of a long chat."
                : ""}
            </p>
            <div className="col-span-2 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setForm(null)}
                className="rounded-md border border-border px-3 py-1 hover:bg-bg-muted"
              >
                Cancel
              </button>
              <button type="submit" disabled={saving} className="btn-primary rounded-md px-3.5 py-1 font-medium disabled:opacity-50">
                Save
              </button>
            </div>
          </form>
        )}
      </SettingsCard>
      <AdvancedFold>
        <RemoteContext onError={setError} />
      </AdvancedFold>
    </div>
  );
}

const REMOTE_CTX_OPTIONS = [2048, 4096, 8192, 16384, 32768];
const REMOTE_CTX_DEFAULT = 4096;

/** Context size for an endpoint whose model reports none (8.4; setting "remoteContextLength"). */
function RemoteContext(props: { onError: (e: ErrorInfo) => void }) {
  const [ctx, setCtx] = useState<number | null>(null);
  const { onError } = props;
  useEffect(() => {
    let alive = true;
    ipc
      .getSetting<unknown>("remoteContextLength")
      .then((v) => {
        if (!alive) return;
        // Missing or invalid means the default, as on the Rust side.
        setCtx(typeof v === "number" && Number.isInteger(v) && v > 0 ? v : REMOTE_CTX_DEFAULT);
      })
      .catch((err) => {
        if (!alive) return;
        setCtx(REMOTE_CTX_DEFAULT);
        onError(toErrorInfo(err));
      });
    return () => {
      alive = false;
    };
  }, [onError]);
  if (ctx === null) return null;
  const options = REMOTE_CTX_OPTIONS.includes(ctx)
    ? REMOTE_CTX_OPTIONS
    : [...REMOTE_CTX_OPTIONS, ctx].sort((a, b) => a - b);
  async function save(n: number) {
    const before = ctx;
    setCtx(n);
    try {
      await ipc.setSetting("remoteContextLength", n);
    } catch (err) {
      setCtx(before);
      onError(toErrorInfo(err));
    }
  }
  return (
    <section className="space-y-2 text-sm">
      <SelectField
        label={SETTINGS_PLAIN_WORDS.remoteCtx.label}
        value={String(ctx)}
        options={options.map((n) => ({
          value: String(n),
          label: SETTINGS_PLAIN_WORDS.remoteCtx.option(tokensWithWords(n), n === REMOTE_CTX_DEFAULT),
        }))}
        onChange={(v) => void save(Number(v))}
      />
      <p id="remote-ctx-help" className="text-xs text-fg-muted">
        {SETTINGS_PLAIN_WORDS.remoteCtx.help}
      </p>
    </section>
  );
}
