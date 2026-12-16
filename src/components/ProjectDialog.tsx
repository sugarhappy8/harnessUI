// [0.6.5 C3.4b] Project create / edit dialog.
import { useEffect, useState } from "react";
import { Dialog } from "radix-ui";
import { FolderOpen, Trash2, X } from "lucide-react";
import { useApp, toErrorInfo } from "../store/app";
import { useProjects } from "../store/projects";
import { PROJECT_WORDS } from "../lib/words";
import type { ErrorInfo } from "../lib/types";
import { ErrorBanner } from "./ErrorBanner";
import { visiblePath } from "./FolderChip";
import { PinnedList } from "./context/PinnedList";
import { ProjectToolsList } from "./ToolsPanel";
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

  const modelOptions = useApp((s) => s.modelOptions);
  const refreshModelOptions = useApp((s) => s.refreshModelOptions);

  const open = dialog !== null;
  const isNew = dialog === "new";
  const project = typeof dialog === "number" ? (projects.find((p) => p.id === dialog) ?? null) : null;

  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorInfo | null>(null);

  useEffect(() => {
    setError(null);
    if (isNew) {
      setName("");
    } else if (project) {
      setName(project.name);
      void refreshModelOptions().catch(() => undefined);
    }
  }, [dialog, isNew, project?.id, project?.name, refreshModelOptions]);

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

  if (!open) return null;

  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && closeDialog()}>
      <Dialog.Portal>
        <Dialog.Overlay className={DIALOG_OVERLAY} />
        <Dialog.Content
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
                      <bdi dir="ltr" className="min-w-0 flex-1 truncate font-mono text-xs" title={visiblePath(project.folder)}>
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
                  <label htmlFor="project-default-model" className="block font-medium">
                    {PROJECT_WORDS.modelLabel}
                  </label>
                  <select
                    id="project-default-model"
                    value={project.defaultModelRef ?? ""}
                    disabled={busy}
                    onChange={(e) => void handleModelChange(e.target.value)}
                    className={`w-full ${BOX}`}
                  >
                    <option value="">{PROJECT_WORDS.modelNone}</option>
                    {modelOptions
                      .filter((m) => !m.cantOpen)
                      .map((m) => (
                        <option key={m.ref} value={m.ref}>
                          {visiblePath(m.friendlyName || m.label)}
                        </option>
                      ))}
                  </select>
                </section>

                {/* Tools for new chats */}
                <section className="space-y-1.5" aria-label={PROJECT_WORDS.toolsLabel}>
                  <h3 className="font-medium">{PROJECT_WORDS.toolsLabel}</h3>
                  <ProjectToolsList projectId={project.id} />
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
