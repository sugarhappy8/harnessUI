import { useCallback, useEffect, useRef, useState, type ComponentType } from "react";
import { AlertDialog, DropdownMenu } from "radix-ui";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import {
  AppWindow,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  FileText,
  Image,
  Pencil,
  RefreshCw,
  ShieldAlert,
  Trash2,
  Workflow,
} from "lucide-react";
import { ARTIFACT_EDIT, RUN_SCRIPTS } from "../../lib/words";
import * as ipc from "../../lib/ipc";
import { toErrorInfo, turnChatId, useApp } from "../../store/app";
import { isLoadedNow } from "../../store/modelChange";
import { useCopied } from "../light/Copied";
import { DoneMark } from "../light/Marks";
import { MovingLight } from "../light/MovingLight";
import { EmptyPanel } from "../light/Scene";
import { Skeleton, SkeletonLines } from "../light/Skeleton";
import { Markdown } from "../Markdown";
import * as api from "../artifacts/api";
import { ArtifactFrame, type Settled } from "../artifacts/ArtifactFrame";
import { ProblemList } from "../artifacts/ProblemList";
import { SelectionBar } from "../artifacts/SelectionBar";
import { SourceEditor, type TextRange } from "../artifacts/SourceEditor";
import { Tip } from "../ui/Tip";
import { inApp, runIsolationCheck } from "../artifacts/startup";
import { reportKey, useArtifacts, type ArtifactSelection } from "../artifacts/state";
import { runsScripts, useFrame } from "../artifacts/useFrame";
import {
  EXTENSION,
  KIND_LABEL,
  type ArtifactDetail,
  type ArtifactDto,
  type ArtifactKind,
  type Isolation,
  type Problem,
} from "../artifacts/types";
import { fileName, when } from "../artifacts/when";

const KIND_ICON: Record<ArtifactKind, ComponentType<{ size?: number; className?: string }>> = {
  markdown: FileText,
  html: AppWindow,
  svg: Image,
  mermaid: Workflow,
};

type Mode = "preview" | "source";

const SMALL_BUTTON =
  "raised rounded-lg px-2.5 py-1 text-xs font-medium disabled:opacity-50";
const ICON_BUTTON = "rounded-lg p-1.5 text-fg-muted hover:bg-bg-muted hover:text-fg disabled:opacity-40";

/**
 * Tells the tool that waits for it how a version's preview went, once. A preview that
 * settles when no tool is waiting (the user opened it) reports nothing.
 */
function report(
  id: number,
  version: number,
  problems: Problem[],
  notShown: "scripts-off" | "cannot-draw" | "held" | null,
) {
  const store = useArtifacts.getState();
  if (!store.pending[reportKey(id, version)]) return;
  store.clearReport(id, version);
  void api.reportRender(id, version, problems, notShown).catch(() => undefined);
}

/**
 * Shows a version out of sight, only to tell the waiting tool how it went. Used when the
 * panel is busy with something else: unsaved edits, or another artifact.
 */
function Reporter(props: { chatId: number; id: number; version: number; again: string }) {
  const { chatId, id, version } = props;
  const [detail, setDetail] = useState<ArtifactDetail | null>(null);
  useEffect(() => {
    let stale = false;
    api
      .getArtifact(chatId, id, version)
      .then((d) => {
        if (!stale) setDetail(d);
      })
      .catch(() => undefined);
    return () => {
      stale = true;
    };
  }, [chatId, id, version]);
  const frame = useFrame(chatId, detail?.framed ? id : null, version, props.again);
  // A page whose scripts wait for the user cannot be checked: say so at once.
  const held = frame?.running === "held";
  useEffect(() => {
    if (held) report(id, version, [], "held");
  }, [held, id, version]);
  if (!detail || !frame || !runsScripts(frame)) return null;
  return (
    <ArtifactFrame
      id={id}
      version={version}
      kind={detail.artifact.kind}
      url={frame.url}
      title=""
      scripts
      hidden
      onProblems={() => undefined}
      onSettled={(o: Settled) => report(id, version, o.problems, o.unavailable ? "cannot-draw" : null)}
    />
  );
}

/** Says that previews show without scripts, why, and offers to check again. */
function IsolationNotice(props: { isolation: Isolation }) {
  const { isolation } = props;
  if (isolation.state === "proven") return null;
  if (isolation.state !== "broken") {
    return (
      <p role="status" className="border-b border-border px-3 py-1.5 text-xs text-fg-muted">
        Checking that previews are kept apart from the app…
      </p>
    );
  }
  return (
    <div role="status" className="flex items-start gap-2 border-b border-border bg-surface px-3 py-2 text-xs">
      <ShieldAlert size={14} className="mt-0.5 shrink-0 text-warning" aria-hidden />
      <p className="min-w-0 flex-1">
        Scripts are switched off in previews on this system, so pages show without running. {isolation.reason}
      </p>
      <button type="button" className={SMALL_BUTTON} onClick={() => void runIsolationCheck()}>
        Check again
      </button>
    </div>
  );
}

/**
 * Says that a page is shown without its scripts because of when it was written, and lets
 * the user run them. [0.6.5 E5.5] Reads `previewNetworkStatus()` so systems with the
 * refusing proxy show the sealed wording while macOS 13 / unbound runs keep the warning.
 */
function HeldNotice(props: { busy: boolean; onAllow: () => void }) {
  const [sealed, setSealed] = useState(false);
  useEffect(() => {
    let alive = true;
    try {
      const fn = ipc.previewNetworkStatus;
      if (typeof fn === "function") {
        void fn()
          .then((s) => alive && setSealed(Boolean(s?.sealed)))
          .catch(() => undefined);
      }
    } catch {
      // Partial ipc mock in unrelated tests keeps default open wording.
    }
    return () => {
      alive = false;
    };
  }, []);
  return (
    <div role="status" className="flex items-start gap-2 border-b border-border bg-surface px-3 py-2 text-xs">
      <ShieldAlert size={14} className="mt-0.5 shrink-0 text-warning" aria-hidden />
      <p className="min-w-0 flex-1">{sealed ? RUN_SCRIPTS.sealed : RUN_SCRIPTS.open}</p>
      <button type="button" className={SMALL_BUTTON} disabled={props.busy} onClick={props.onAllow}>
        Run scripts
      </button>
    </div>
  );
}

/**
 * The "Artifacts" tab of the panel beside the chat: the documents, pages, pictures and
 * diagrams the model made in this chat. Each can be previewed, read and edited as source,
 * stepped through its versions, restored, exported, renamed and deleted.
 *
 * Titles, contents and the problems a preview reports all come from the model. They are
 * shown as text; a page, a picture or a diagram is shown only inside `ArtifactFrame`.
 */
export function ArtifactsTab(props: { chatId: number }) {
  const { chatId } = props;
  const showError = useApp((s) => s.showError);
  const changes = useArtifacts((s) => s.changes[chatId] ?? 0);
  const focus = useArtifacts((s) => s.focus);
  const seenFocus = useArtifacts((s) => s.focusSeen[chatId] ?? 0);
  const pending = useArtifacts((s) => s.pending);
  const isolation = useArtifacts((s) => s.isolation);
  const drafts = useArtifacts((s) => s.drafts);
  const setDraft = useArtifacts((s) => s.setDraft);
  // What this chat had open is kept in the store, not here: the tab is drawn again from
  // nothing after a look at another Panel tab or another chat, and when the Panel is closed
  // and opened.
  const remembered = useArtifacts((s) => s.opened[chatId] ?? null);
  const setSelected = useCallback(
    (sel: ArtifactSelection | null) => useArtifacts.getState().setOpened(chatId, sel),
    [chatId],
  );

  const [list, setList] = useState<ArtifactDto[] | null>(null);
  const [detail, setDetail] = useState<ArtifactDetail | null>(null);
  const [mode, setMode] = useState<Mode>("preview");
  const views = useRef<HTMLDivElement>(null);
  const [problems, setProblems] = useState<{ key: string; list: Problem[] }>({ key: "", list: [] });
  /** Counts the user's own changes here, so the list and the artifact are read again. */
  const [edits, setEdits] = useState(0);
  const [reload, setReload] = useState(0);
  /** Counts the pages whose scripts the user allowed here, so their frames are made again. */
  const [allowed, setAllowed] = useState(0);
  const runtime = useApp((s) => s.runtime);
  const chatDetail = useApp((s) => s.detail);
  const activeTurnChatId = useApp(turnChatId);
  const [selectionState, setSelectionState] = useState<{ key: string; range: TextRange } | null>(null);
  // Each with the artifact it is about: a request can show another one while it is open.
  const [renaming, setRenaming] = useState<{ id: number; text: string } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<ArtifactDto | null>(null);
  const [copied, flashCopied] = useCopied();
  const [busy, setBusy] = useState(false);

  // A request to show an artifact (the model just saved it, or "Open artifact" on a tool
  // card). Unsaved edits are never pushed aside: with a draft open in the source view,
  // the panel stays where it is and the new version is shown out of sight for its report.
  // A request is dealt with once: the store keeps the newest one this chat's panel has dealt
  // with, so that drawing the tab again does not open an old request over what the person
  // chose since (the store never clears `focus`). The store is written after the draw, below;
  // until then this draw already shows what the request asks for.
  const asked = focus && focus.chatId === chatId && focus.seq !== seenFocus ? focus : null;
  const editing = mode === "source" && remembered !== null && drafts[remembered.id] !== undefined;
  const taken = asked !== null && !editing ? asked : null;
  if (taken && mode !== "preview") setMode("preview");
  useEffect(() => {
    if (!asked) return;
    const store = useArtifacts.getState();
    store.markFocusSeen(chatId, asked.seq);
    if (!editing) store.setOpened(chatId, { id: asked.id, version: asked.version });
  }, [asked, editing, chatId]);
  const selected: ArtifactSelection | null = taken ? { id: taken.id, version: taken.version } : remembered;

  useEffect(() => {
    let stale = false;
    api
      .listArtifacts(chatId)
      .then((l) => {
        if (!stale) setList(l);
      })
      .catch((e: unknown) => showError(toErrorInfo(e)));
    return () => {
      stale = true;
    };
  }, [chatId, changes, edits, showError]);

  // The artifact this chat had open may be gone since (deleted): once the list is read and
  // does not hold it, forget it, and the first one shows. Only when the list is read, never
  // when the choice changes: a request to show an artifact the model has just made comes
  // before the list that holds it.
  useEffect(() => {
    if (list === null) return;
    const open = useArtifacts.getState().opened[chatId];
    if (open && !list.some((a) => a.id === open.id)) useArtifacts.getState().setOpened(chatId, null);
  }, [list, chatId]);

  // Nothing chosen yet: the most recently changed one.
  const first = list?.[0];
  const current: ArtifactSelection | null = selected ?? (first ? { id: first.id, version: null } : null);
  const currentId = current?.id ?? null;
  const currentVersion = current?.version ?? null;

  useEffect(() => {
    if (currentId === null) return;
    let stale = false;
    api
      .getArtifact(chatId, currentId, currentVersion)
      .then((d) => {
        if (!stale) setDetail(d);
      })
      .catch((e: unknown) => {
        if (stale) return;
        // It is gone (deleted, or its chat was): back to the list.
        setSelected(null);
        setDetail(null);
        if (toErrorInfo(e).code !== "not_found") showError(toErrorInfo(e));
      });
    return () => {
      stale = true;
    };
  }, [chatId, currentId, currentVersion, changes, edits, showError, setSelected]);

  const shown = detail && detail.artifact.id === currentId ? detail : null;
  const scripts = isolation.state === "proven";
  const inFrame = shown !== null && shown.framed && mode === "preview";
  const visibleKey = inFrame ? reportKey(shown.artifact.id, shown.version) : null;
  const waiting = Object.values(pending).filter((p) => p.chatId === chatId);
  const waitingCount = waiting.length;
  // The address of the frame on screen: a new one for every frame that is created.
  const frame = useFrame(
    chatId,
    inFrame ? shown.artifact.id : null,
    shown?.version ?? null,
    `${reload}:${allowed}:${isolation.state}`,
  );

  // A page whose scripts wait for the user cannot be checked: say so to a tool that waits.
  const heldId = frame?.running === "held" && inFrame ? shown.artifact.id : null;
  const heldVersion = shown?.version ?? null;
  useEffect(() => {
    if (heldId !== null && heldVersion !== null) report(heldId, heldVersion, [], "held");
  }, [heldId, heldVersion, waitingCount]);

  // With scripts off there is nothing to wait for: say so to the tools that wait.
  useEffect(() => {
    if (isolation.state !== "broken" || waitingCount === 0) return;
    for (const p of Object.values(useArtifacts.getState().pending)) {
      if (p.chatId === chatId) report(p.id, p.version, [], "scripts-off");
    }
  }, [chatId, isolation.state, waitingCount]);

  const act = useCallback(
    async (what: () => Promise<void>) => {
      setBusy(true);
      try {
        await what();
      } catch (e) {
        showError(toErrorInfo(e));
      } finally {
        setBusy(false);
      }
    },
    [showError],
  );

  if (list === null) {
    return (
      <div className="space-y-3 p-3">
        <p className="sr-only">Loading…</p>
        <Skeleton rests className="h-8" />
        <Skeleton rests className="h-8" />
        <SkeletonLines rests lines={5} className="px-2 pt-4" />
      </div>
    );
  }
  if (list.length === 0) {
    return (
      <EmptyPanel scene="documents" className="h-full justify-center">
        <p className="mb-2">Documents, pages and diagrams the model makes in this chat appear here.</p>
        <p>Ask for one, for example a page that converts units, a diagram of a process, or a written plan.</p>
      </EmptyPanel>
    );
  }

  const artifact = shown?.artifact ?? null;
  const draft = artifact ? drafts[artifact.id] : undefined;
  const sourceText = shown ? (draft?.text ?? shown.content) : "";
  const dirty = shown !== null && draft !== undefined && draft.text !== shown.content;
  const versionIndex = shown ? shown.versions.findIndex((v) => v.version === shown.version) : -1;
  const versionInfo = shown && versionIndex >= 0 ? shown.versions[versionIndex] : undefined;
  const older = shown && versionIndex > 0 ? shown.versions[versionIndex - 1] : undefined;
  const newer = shown && versionIndex >= 0 ? shown.versions[versionIndex + 1] : undefined;
  const frameKey = visibleKey ? `${visibleKey}:${reload}` : "";
  const shownProblems = problems.key === frameKey ? problems.list : [];

  const select = (id: number, version: number | null) => {
    setSelected({ id, version });
    setRenaming(null);
  };

  return (
    <div className="flex h-full min-h-0 flex-col" data-chat={chatId}>
      <ul aria-label="Artifacts of this chat" className="max-h-40 shrink-0 space-y-0.5 overflow-y-auto border-b border-border p-1.5">
        {list.map((a) => {
          const Icon = KIND_ICON[a.kind];
          const chosen = a.id === currentId;
          return (
            <li key={a.id}>
              <button
                type="button"
                aria-current={chosen ? "true" : undefined}
                onClick={() => select(a.id, null)}
                className={
                  "relative flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm " +
                  (chosen ? "row-lit font-medium" : "hover:bg-bg-muted/70")
                }
              >
                <Icon size={14} className="shrink-0 text-accent" aria-hidden />
                <span className="min-w-0 flex-1 truncate">{a.title}</span>
                <span className="shrink-0 text-xs font-normal text-fg-muted">
                  {KIND_LABEL[a.kind]} · {a.versions === 1 ? "1 version" : `${a.versions} versions`} ·{" "}
                  {when(a.updatedAt)}
                </span>
              </button>
            </li>
          );
        })}
      </ul>

      {!shown || !artifact ? (
        <div className="p-6">
          <p className="sr-only">Loading…</p>
          <SkeletonLines rests lines={6} />
        </div>
      ) : (
        <>
          <div className="flex shrink-0 items-center gap-1 border-b border-border px-3 py-1.5">
            {renaming?.id !== artifact.id ? (
              <>
                <h2
                  className="min-w-0 flex-1 truncate text-sm font-semibold"
                  title={artifact.title} // title: shows the whole cut-off name
                >
                  {artifact.title}
                </h2>
                <Tip content="Rename">
                  <button
                    type="button"
                    aria-label="Rename"
                    className={ICON_BUTTON}
                    onClick={() => setRenaming({ id: artifact.id, text: artifact.title })}
                  >
                    <Pencil size={14} aria-hidden />
                  </button>
                </Tip>
                <Tip content="Delete">
                  <button
                    type="button"
                    aria-label="Delete artifact"
                    className={ICON_BUTTON}
                    onClick={() => setConfirmDelete(artifact)}
                  >
                    <Trash2 size={14} aria-hidden />
                  </button>
                </Tip>
              </>
            ) : (
              <form
                className="flex min-w-0 flex-1 items-center gap-1.5"
                onSubmit={(event) => {
                  event.preventDefault();
                  const title = renaming.text.trim();
                  if (title === "" || title === artifact.title) {
                    setRenaming(null);
                    return;
                  }
                  void act(async () => {
                    await api.renameArtifact(chatId, artifact.id, title);
                    setRenaming(null);
                    setEdits((n) => n + 1);
                  });
                }}
              >
                <input
                  autoFocus
                  aria-label="Title"
                  value={renaming.text}
                  maxLength={120}
                  onChange={(event) => setRenaming({ id: artifact.id, text: event.target.value })}
                  onKeyDown={(event) => {
                    if (event.key === "Escape") {
                      event.stopPropagation();
                      setRenaming(null);
                    }
                  }}
                  className="niche min-w-0 flex-1 rounded-lg px-2 py-1 text-sm"
                />
                <button type="submit" className={SMALL_BUTTON} disabled={busy}>
                  Rename
                </button>
                <button type="button" className={SMALL_BUTTON} onClick={() => setRenaming(null)}>
                  Cancel
                </button>
              </form>
            )}
          </div>

          <div className="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1 border-b border-border px-3 py-1.5 text-xs">
            <div ref={views} role="tablist" aria-label="Artifact view" className="niche relative isolate flex rounded-lg p-0.5">
              <MovingLight within={views} watch={mode} />
              {(["preview", "source"] as const).map((m) => (
                <button
                  key={m}
                  type="button"
                  role="tab"
                  aria-selected={mode === m}
                  onClick={() => setMode(m)}
                  className={
                    "rounded-md px-2.5 py-1 font-medium " +
                    (mode === m ? "text-fg" : "text-fg-muted hover:text-fg")
                  }
                >
                  {m === "preview" ? "Preview" : "Source"}
                </button>
              ))}
            </div>

            <div className="flex items-center gap-0.5" aria-label="Versions">
              <Tip content={dirty ? "Save or discard your changes first" : "Older version"}>
                <button
                  type="button"
                  aria-label="Older version"
                  disabled={!older || dirty}
                  className={ICON_BUTTON}
                  onClick={() => older && select(artifact.id, older.version)}
                >
                  <ChevronLeft size={14} aria-hidden />
                </button>
              </Tip>
              <span className="tabular-nums whitespace-nowrap">
                Version {shown.version} of {artifact.latestVersion}
              </span>
              <Tip content={dirty ? "Save or discard your changes first" : "Newer version"}>
                <button
                  type="button"
                  aria-label="Newer version"
                  disabled={!newer || dirty}
                  className={ICON_BUTTON}
                  onClick={() => newer && select(artifact.id, newer.version)}
                >
                  <ChevronRight size={14} aria-hidden />
                </button>
              </Tip>
            </div>
            {versionInfo && (
              <span className="min-w-0 truncate text-fg-muted">
                {versionInfo.author === "model" ? "by the model" : "by you"} · {when(versionInfo.createdAt)}
                {versionInfo.note ? ` · ${versionInfo.note}` : ""}
              </span>
            )}
            {shown.version !== artifact.latestVersion && (
              <button
                type="button"
                className={SMALL_BUTTON}
                disabled={busy || dirty}
                onClick={() =>
                  void act(async () => {
                    await api.restoreArtifactVersion(chatId, artifact.id, shown.version);
                    select(artifact.id, null);
                    setEdits((n) => n + 1);
                  })
                }
              >
                Restore this version
              </button>
            )}
            <div className="flex-1" />
            {visibleKey && (
              <Tip content="Load the preview again">
                <button
                  type="button"
                  aria-label="Reload preview"
                  className={ICON_BUTTON}
                  onClick={() => setReload((n) => n + 1)}
                >
                  <RefreshCw size={14} aria-hidden />
                </button>
              </Tip>
            )}
            <DropdownMenu.Root>
              <DropdownMenu.Trigger asChild>
                <button type="button" className={`${SMALL_BUTTON} flex items-center gap-1`}>
                  Export <ChevronDown size={12} aria-hidden />
                </button>
              </DropdownMenu.Trigger>
              <DropdownMenu.Portal>
                <DropdownMenu.Content
                  align="end"
                  sideOffset={4}
                  className="z-50 min-w-44 rounded-xl border border-border bg-surface p-1.5 shadow-pop"
                >
                  <DropdownMenu.Item
                    className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
                    onSelect={() =>
                      void act(async () => {
                        const ext = EXTENSION[artifact.kind];
                        const path = await saveDialog({
                          defaultPath: fileName(artifact.title, ext),
                          filters: [{ name: KIND_LABEL[artifact.kind], extensions: [ext] }],
                        });
                        if (typeof path !== "string") return;
                        await api.exportArtifact(chatId, artifact.id, shown.version, path);
                      })
                    }
                  >
                    <Download size={14} aria-hidden /> Save to file…
                  </DropdownMenu.Item>
                  <DropdownMenu.Item
                    className="flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-bg-muted"
                    onSelect={() =>
                      void act(async () => {
                        if (inApp()) await writeText(sourceText);
                        else await navigator.clipboard.writeText(sourceText);
                        flashCopied("source");
                      })
                    }
                  >
                    <Copy size={14} aria-hidden /> Copy
                  </DropdownMenu.Item>
                </DropdownMenu.Content>
              </DropdownMenu.Portal>
            </DropdownMenu.Root>
            {copied !== null && (
              <span role="status" className="flex items-center gap-1 text-fg-muted">
                <DoneMark size={13} draw /> Copied
              </span>
            )}
          </div>

          {shown.framed && <IsolationNotice isolation={isolation} />}
          {inFrame && frame?.running === "held" && (
            <HeldNotice
              busy={busy}
              onAllow={() =>
                void act(async () => {
                  await api.allowArtifactScripts(chatId, artifact.id, shown.version);
                  setAllowed((n) => n + 1);
                })
              }
            />
          )}
          {mode === "preview" && (
            <ProblemList title={artifact.title} id={artifact.id} version={shown.version} problems={shownProblems} />
          )}

          <div className="min-h-0 flex-1">
            {mode === "source" ? (() => {
              const selKey = `${artifact.id}:${shown.version}`;
              const activeSelection = selectionState?.key === selKey ? selectionState.range : null;
              const modelRef = chatDetail?.chat.id === chatId ? (chatDetail.chat.modelRef ?? null) : null;
              const noTools =
                modelRef !== null &&
                modelRef.startsWith("local:") &&
                isLoadedNow(runtime, modelRef.slice("local:".length)) &&
                runtime?.state === "ready" &&
                !runtime.supportsTools;
              // The app writes one reply at a time: nothing is sent while any chat's is written.
              const replyBusy = activeTurnChatId !== null;
              return (
                <div className="flex h-full min-h-0 flex-col">
                  <div className="min-h-0 flex-1">
                    <SourceEditor
                      label={`Source of ${artifact.title}`}
                      value={sourceText}
                      onChange={(text) => {
                        // Shown without having been chosen: it is from now on, so that an artifact
                        // saved meanwhile does not take the place of the one being written in.
                        if (remembered === null) setSelected({ id: artifact.id, version: currentVersion });
                        setDraft(artifact.id, { base: draft?.base ?? shown.version, text });
                      }}
                      onSelectionChange={(range) =>
                        setSelectionState(range ? { key: selKey, range } : null)
                      }
                    />
                  </div>
                  <SelectionBar
                    artifact={{ id: artifact.id, title: artifact.title }}
                    source={sourceText}
                    selection={activeSelection}
                    unsaved={dirty}
                    noTools={noTools}
                    busy={busy || replyBusy}
                    onSend={(message) => {
                      setSelectionState(null);
                      void useApp.getState().send(message);
                    }}
                  />
                  <div className="flex shrink-0 flex-wrap items-center gap-2 border-t border-border px-3 py-2 text-xs">
                    <button
                      type="button"
                      disabled={!dirty || busy}
                      className="btn-primary rounded-lg px-3 py-1.5 text-xs font-medium"
                      onClick={() =>
                        void act(async () => {
                          await api.saveArtifactContent(chatId, artifact.id, sourceText, draft?.base ?? shown.version);
                          setDraft(artifact.id, null);
                          select(artifact.id, null);
                          setEdits((n) => n + 1);
                        })
                      }
                    >
                      {ARTIFACT_EDIT.save}
                    </button>
                    <button
                      type="button"
                      disabled={draft === undefined || busy}
                      className={SMALL_BUTTON}
                      onClick={() => setDraft(artifact.id, null)}
                    >
                      {ARTIFACT_EDIT.discard}
                    </button>
                    <span id="artifact-editor-keys" className="min-w-0 flex-1 text-fg-muted">
                      {dirty && draft && draft.base !== artifact.latestVersion
                        ? `Your changes started from version ${draft.base}; the newest is version ${artifact.latestVersion}. `
                        : ""}
                      {ARTIFACT_EDIT.keysHint}
                    </span>
                  </div>
                </div>
              );
            })() : shown.framed ? (
              frame ? (
                <ArtifactFrame
                  id={artifact.id}
                  version={shown.version}
                  kind={artifact.kind}
                  url={frame.url}
                  title={`Preview of ${artifact.title}`}
                  scripts={runsScripts(frame)}
                  reload={reload}
                  onProblems={(list) => setProblems({ key: frameKey, list })}
                  onSettled={(o) =>
                    report(artifact.id, shown.version, o.problems, o.unavailable ? "cannot-draw" : null)
                  }
                />
              ) : (
                <p className="p-6 text-sm text-fg-muted">Loading…</p>
              )
            ) : (
              <div className="chat-text h-full overflow-y-auto p-4">
                <Markdown text={shown.content} />
              </div>
            )}
          </div>
        </>
      )}

      {/* Versions a tool is waiting to hear about that the panel is not showing right now. */}
      {scripts &&
        waiting
          .filter((p) => reportKey(p.id, p.version) !== visibleKey)
          .map((p) => (
            <Reporter
              key={reportKey(p.id, p.version)}
              chatId={chatId}
              id={p.id}
              version={p.version}
              again={isolation.state}
            />
          ))}

      <AlertDialog.Root open={confirmDelete !== null} onOpenChange={(open) => !open && setConfirmDelete(null)}>
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="dialog-overlay fixed inset-0" />
          <AlertDialog.Content className="fixed top-1/2 left-1/2 w-96 max-w-[90vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop">
            <AlertDialog.Title className="mb-2 text-title">Delete this artifact?</AlertDialog.Title>
            <AlertDialog.Description className="mb-4 text-sm text-fg-muted">
              {confirmDelete
                ? `"${confirmDelete.title}" and ${confirmDelete.versions === 1 ? "its one version" : `its ${confirmDelete.versions} versions`} are removed from this computer. This cannot be undone.`
                : ""}
            </AlertDialog.Description>
            <div className="flex justify-end gap-2">
              <AlertDialog.Cancel className="raised rounded-lg px-3 py-1.5 text-sm">Cancel</AlertDialog.Cancel>
              <AlertDialog.Action
                className="rounded-lg bg-danger px-3 py-1.5 text-sm text-danger-fg hover:bg-danger-hover"
                onClick={() => {
                  if (!confirmDelete) return;
                  const { id } = confirmDelete;
                  void act(async () => {
                    await api.deleteArtifact(chatId, id);
                    setDraft(id, null);
                    // Another one shown meanwhile stays.
                    if (useArtifacts.getState().opened[chatId]?.id === id) setSelected(null);
                    setDetail((d) => (d?.artifact.id === id ? null : d));
                    setEdits((n) => n + 1);
                  });
                }}
              >
                Delete artifact
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </div>
  );
}
