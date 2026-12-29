// [0.6.5 C3.4b, C3.10] Project create / edit dialog.
import { useEffect, useState } from "react";
import { Dialog } from "radix-ui";
import { FolderOpen, Trash2, X } from "lucide-react";
import * as ipc from "../lib/ipc";
import { useApp, toErrorInfo } from "../store/app";
import { useProjects } from "../store/projects";
import { LIBRARY_WORDS, PROJECT_WORDS } from "../lib/words";
import type { ErrorInfo, LibraryStatus } from "../lib/types";
import { ErrorBanner } from "./ErrorBanner";
import { visiblePath } from "./FolderChip";
import { PinnedList } from "./context/PinnedList";
import { ProjectToolsList } from "./ToolsPanel";
import { LibraryFolderList } from "./settings/LibrarySettings";
import { SelectField } from "./ui/SelectField";
import {
  BOX,
  DIALOG_CLOSE,
  DIALOG_OVERLAY,
  DIALOG_PANEL,
  PRIMARY_BUTTON,
  SECONDARY_BUTTON,
} from "./studio/styles";

/** Dialog for creating a new project (name first) or editing an existing project's settings. */
export function ProjectDialog() {
  const dialog = useProjects((s) => s.dialog);
  const projects = useProjects((s) => s.projects);
  const closeDialog = useProjects((s) => s.closeDialog);
  const openEditDialog = useProjects((s) => s.openEditDialog);
  const createProject = useProjects((s) => s.createProject);
  const updateProject = useProjects((s) => s.updateProject);
  const approveFolder = useProjects((s) => s.approveFolder);
  const removeFolder = useProjects((s) => s.removeFolder);
  const refreshProjects = useProjects((s) => s.refresh);

  const modelOptions = useApp((s) => s.modelOptions);
  const refreshModelOptions = useApp((s) => s.refreshModelOptions);

  const open = dialog !== null;
  const isNew = dialog === "new";
  const project = typeof dialog === "number" ? (projects.find((p) => p.id === dialog) ?? null) : null;

  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);
  const [libraryEntry, setLibraryEntry] = useState<{ libId: number; status: LibraryStatus } | null>(null);
  const [confirmSharedLibrary, setConfirmSharedLibrary] = useState(false);

  const dialogSyncKey = `${String(dialog)}:${project?.name ?? ""}`;
  const [prevDialogSyncKey, setPrevDialogSyncKey] = useState(dialogSyncKey);
  if (dialogSyncKey !== prevDialogSyncKey) {
    setPrevDialogSyncKey(dialogSyncKey);
    setError(null);
    setConfirmSharedLibrary(false);
    if (isNew) {
      setName("");
      setLibraryEntry(null);
    } else if (project) {
      setName(project.name);
    }
  }

  const projectIdForRefresh = project?.id ?? null;
  useEffect(() => {
    if (!isNew && projectIdForRefresh !== null) {
      void refreshModelOptions().catch(() => undefined);
    }
  }, [dialog, isNew, projectIdForRefresh, refreshModelOptions]);

  const projectLibraryId = project?.libraryId ?? null;
  useEffect(() => {
    let active = true;
    if (projectLibraryId === null) return;
    if (typeof ipc.libraryStatus === "function") {
      ipc
        .libraryStatus(projectLibraryId)
        .then((st) => {
          if (active) setLibraryEntry({ libId: projectLibraryId, status: st });
        })
        .catch(() => {
          if (active) setLibraryEntry(null);
        });
    }
    return () => {
      active = false;
    };
  }, [projectLibraryId]);

  const libraryStatus =
    projectLibraryId !== null && libraryEntry?.libId === projectLibraryId ? libraryEntry.status : null;

  async function refreshProjectLibrary(libId: number) {
    if (typeof ipc.libraryStatus === "function") {
      try {
        const st = await ipc.libraryStatus(libId);
        setLibraryEntry({ libId, status: st });
      } catch {
        // leave existing status
      }
    }
  }

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    setError(null);
    try {
      const created = await createProject(trimmed);
      openEditDialog(created.id);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleSaveName(e?: React.FormEvent) {
    e?.preventDefault();
    if (!project || busy) return;
    const trimmed = name.trim();
    if (!trimmed || trimmed === project.name) return;
    setBusy(true);
    setError(null);
    try {
      await updateProject(project.id, { name: trimmed });
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleModelChange(value: string) {
    if (!project || busy) return;
    setBusy(true);
    setError(null);
    try {
      await updateProject(project.id, { defaultModelRef: value ? value : null });
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleApproveFolder() {
    if (!project || busy) return;
    setBusy(true);
    setError(null);
    try {
      await approveFolder(project.id);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleRemoveFolder() {
    if (!project || busy) return;
    setBusy(true);
    setError(null);
    try {
      await removeFolder(project.id);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleUseOwnLibrary() {
    if (!project || busy || project.libraryId != null) return;
    setBusy(true);
    setError(null);
    setConfirmSharedLibrary(false);
    try {
      const updated = await updateProject(project.id, { ownLibrary: true });
      await refreshProjects();
      if (updated.libraryId != null) {
        await refreshProjectLibrary(updated.libraryId);
      }
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleSwitchBackToShared() {
    if (!project || busy || project.libraryId == null) return;
    setBusy(true);
    setError(null);
    try {
      await updateProject(project.id, { ownLibrary: false });
      await refreshProjects();
      setLibraryEntry(null);
      setConfirmSharedLibrary(false);
    } catch (err) {
      setError(toErrorInfo(err));
    } finally {
      setBusy(false);
    }
  }

  if (!open) return null;

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && closeDialog()}>
      <Dialog.Portal>
        <Dialog.Overlay className={DIALOG_OVERLAY} />
        <Dialog.Content
          // Escape in a pin being edited drops that edit; it does not close the dialog.
          onEscapeKeyDown={(e) => {
            if (e.target instanceof Element && e.target.closest("[data-pin-edit]")) e.preventDefault();
          }}
          className={`${DIALOG_PANEL} flex max-h-[85vh] w-full ${isNew ? "max-w-md" : "max-w-xl"} flex-col`}
          aria-describedby={undefined}
        >
          <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border px-5 py-3.5">
            <Dialog.Title className="truncate text-base font-semibold">
              {isNew ? PROJECT_WORDS.newProject : project ? visiblePath(project.name) : PROJECT_WORDS.editProject}
            </Dialog.Title>
            <button
              type="button"
              aria-label={PROJECT_WORDS.cancel}
              onClick={closeDialog}
              className={DIALOG_CLOSE}
            >
              <X size={16} aria-hidden />
            </button>
          </div>

          {isNew ? (
            <form onSubmit={(e) => void handleCreate(e)} className="flex min-h-0 flex-1 flex-col">
              <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-5">
                {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}
                <div className="space-y-1">
                  <label htmlFor="project-new-name" className="block text-sm font-medium">
                    {PROJECT_WORDS.nameLabel}
                  </label>
                  <input
                    id="project-new-name"
                    type="text"
                    autoFocus
                    maxLength={80}
                    value={name}
                    disabled={busy}
                    onChange={(e) => setName(e.target.value)}
                    className={`w-full ${BOX}`}
                  />
                </div>
              </div>
              <div className="flex shrink-0 justify-end gap-2 border-t border-border px-5 py-3">
                <button type="button" onClick={closeDialog} disabled={busy} className={SECONDARY_BUTTON}>
                  {PROJECT_WORDS.cancel}
                </button>
                <button type="submit" disabled={!name.trim() || busy} className={PRIMARY_BUTTON}>
                  {PROJECT_WORDS.create}
                </button>
              </div>
            </form>
          ) : project ? (
            <div className="flex min-h-0 flex-1 flex-col">
              <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-5 text-sm">
                {error && <ErrorBanner error={error} onDismiss={() => setError(null)} />}

                {/* Name */}
                <form onSubmit={(e) => void handleSaveName(e)} className="space-y-1">
                  <label htmlFor="project-edit-name" className="block font-medium">
                    {PROJECT_WORDS.nameLabel}
                  </label>
                  <div className="flex gap-2">
                    <input
                      id="project-edit-name"
                      type="text"
                      maxLength={80}
                      value={name}
                      disabled={busy}
                      onChange={(e) => setName(e.target.value)}
                      onBlur={() => void handleSaveName()}
                      className={`min-w-0 flex-1 ${BOX}`}
                    />
                    <button
                      type="submit"
                      disabled={busy || !name.trim() || name.trim() === project.name}
                      className={SECONDARY_BUTTON}
                    >
                      {PROJECT_WORDS.save}
                    </button>
                  </div>
                </form>

                {/* Folder */}
                <section className="space-y-1.5" aria-label={PROJECT_WORDS.folderLabel}>
                  <h3 className="font-medium">{PROJECT_WORDS.folderLabel}</h3>
                  {project.folder ? (
                    <div className="flex items-center gap-2 rounded-lg border border-border bg-bg px-3 py-2">
                      <FolderOpen size={14} className="shrink-0 text-fg-muted" aria-hidden />
                      <bdi
                        dir="ltr"
                        className="min-w-0 flex-1 truncate font-mono text-xs"
                        title={visiblePath(project.folder)} // title: shows the whole cut-off name
                      >
                        {visiblePath(project.folder)}
                      </bdi>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void handleApproveFolder()}
                        className="text-xs text-accent hover:underline"
                      >
                        {PROJECT_WORDS.chooseFolder}
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        aria-label={PROJECT_WORDS.removeFolder}
                        onClick={() => void handleRemoveFolder()}
                        className="text-fg-muted hover:text-danger"
                      >
                        <Trash2 size={14} aria-hidden />
                      </button>
                    </div>
                  ) : (
                    <div className="flex items-center justify-between gap-2 rounded-lg border border-border bg-bg-subtle px-3 py-2">
                      <span className="text-xs text-fg-muted">{PROJECT_WORDS.noFolder}</span>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void handleApproveFolder()}
                        className={SECONDARY_BUTTON}
                      >
                        {PROJECT_WORDS.chooseFolder}
                      </button>
                    </div>
                  )}
                </section>

                {/* Pinned instructions */}
                <section className="space-y-1.5" aria-label={PROJECT_WORDS.pinsLabel}>
                  <h3 className="font-medium">{PROJECT_WORDS.pinsLabel}</h3>
                  <PinnedList projectId={project.id} projectName={project.name} />
                </section>

                {/* Default model */}
                <section className="space-y-1.5" aria-label={PROJECT_WORDS.modelLabel}>
                  <SelectField
                    id="project-default-model"
                    label={PROJECT_WORDS.modelLabel}
                    value={project.defaultModelRef ?? "__none__"}
                    disabled={busy}
                    options={[
                      { value: "__none__", label: PROJECT_WORDS.modelNone },
                      ...modelOptions
                        .filter((m) => !m.cantOpen)
                        .map((m) => ({ value: m.ref, label: visiblePath(m.friendlyName || m.label) })),
                    ]}
                    onChange={(v) => void handleModelChange(v === "__none__" ? "" : v)}
                  />
                </section>

                {/* Tools for new chats */}
                <section className="space-y-1.5" aria-label={PROJECT_WORDS.toolsLabel}>
                  <h3 className="font-medium">{PROJECT_WORDS.toolsLabel}</h3>
                  <ProjectToolsList projectId={project.id} />
                </section>

                {/* [0.6.5 C3.10] Project library */}
                <section className="space-y-2" aria-label={PROJECT_WORDS.libraryLabel}>
                  <h3 className="font-medium">{PROJECT_WORDS.libraryLabel}</h3>
                  <div className="flex flex-wrap gap-2" role="radiogroup" aria-label={PROJECT_WORDS.libraryLabel}>
                    <button
                      type="button"
                      role="radio"
                      aria-checked={project.libraryId == null}
                      disabled={busy}
                      onClick={() => {
                        if (project.libraryId != null) setConfirmSharedLibrary(true);
                      }}
                      className={
                        "rounded-md border px-3 py-1.5 text-xs " +
                        (project.libraryId == null
                          ? "border-accent bg-accent/10 font-medium text-accent"
                          : "border-border hover:bg-bg-muted")
                      }
                    >
                      {PROJECT_WORDS.libraryShared}
                    </button>
                    <button
                      type="button"
                      role="radio"
                      aria-checked={project.libraryId != null}
                      disabled={busy}
                      onClick={() => void handleUseOwnLibrary()}
                      className={
                        "rounded-md border px-3 py-1.5 text-xs " +
                        (project.libraryId != null
                          ? "border-accent bg-accent/10 font-medium text-accent"
                          : "border-border hover:bg-bg-muted")
                      }
                    >
                      {PROJECT_WORDS.libraryOwn}
                    </button>
                  </div>
                  <p className="text-xs text-fg-muted">{PROJECT_WORDS.libraryOwnHint}</p>

                  {confirmSharedLibrary && project.libraryId != null && (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border bg-bg-subtle p-2.5 text-xs">
                      <p className="min-w-0 flex-1 text-fg">{PROJECT_WORDS.libraryOwnHint}</p>
                      <div className="flex shrink-0 gap-1.5">
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => setConfirmSharedLibrary(false)}
                          className={`${SECONDARY_BUTTON} min-h-7 text-xs`}
                        >
                          {LIBRARY_WORDS.cancel}
                        </button>
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => void handleSwitchBackToShared()}
                          className={`${PRIMARY_BUTTON} min-h-7 text-xs`}
                        >
                          {LIBRARY_WORDS.confirm}
                        </button>
                      </div>
                    </div>
                  )}

                  {project.libraryId != null && (
                    <LibraryFolderList
                      libraryId={project.libraryId}
                      folders={libraryStatus?.folders ?? []}
                      onChanged={() => refreshProjectLibrary(project.libraryId!)}
                      disabled={busy}
                    />
                  )}
                </section>

                <p className="text-xs text-fg-muted">{PROJECT_WORDS.newChatsOnlyNote}</p>
              </div>
              <div className="flex shrink-0 justify-end border-t border-border px-5 py-3">
                <button type="button" onClick={closeDialog} className={PRIMARY_BUTTON}>
                  Done
                </button>
              </div>
            </div>
          ) : null}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

