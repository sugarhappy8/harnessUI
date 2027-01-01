// [0.6.5 C3.4a] Sidebar Projects block above day/month groups.
import { useState, type ReactNode } from "react";
import { AlertDialog, DropdownMenu } from "radix-ui";
import { ChevronRight, Folder, MoreHorizontal, Pencil, Plus, Trash2 } from "lucide-react";
import type { ChatSummary, Project } from "../lib/types";
import { PROJECT_WORDS } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { useProjects } from "../store/projects";
import { useStudio } from "../store/studio";
import { visiblePath } from "./FolderChip";
import { Reveal } from "./light/Reveal";
import { ICON_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { ignoreHeldKeys } from "./ui/heldKeys";
import { FOCUS_RING, OPTION, POPUP } from "./ui/styles";
import { Tip } from "./ui/Tip";

const INITIAL_VISIBLE_CHATS = 5;

/** Renders the sidebar's Projects section with collapsible projects, "+" new chat, menu, and Show all. */
export function ProjectList(props: {
  chats: readonly ChatSummary[];
  renderChatRow: (chat: ChatSummary) => ReactNode;
}) {
  const projects = useProjects((s) => s.projects);
  const allChatsByProject = useProjects((s) => s.allChatsByProject);
  const openEditDialog = useProjects((s) => s.openEditDialog);
  const updateProject = useProjects((s) => s.updateProject);
  const deleteProject = useProjects((s) => s.deleteProject);
  const newChatInProject = useProjects((s) => s.newChatInProject);
  const loadAllProjectChats = useProjects((s) => s.loadAllProjectChats);
  const showError = useApp((s) => s.showError);
  const showChat = useStudio((s) => s.showChat);

  const [expandedIds, setExpandedIds] = useState<Record<number, boolean>>({});
  const [confirmDelete, setConfirmDelete] = useState<Project | null>(null);
  const [deleting, setDeleting] = useState(false);

  if (projects.length === 0) return null;

  const fail = (err: unknown) => showError(toErrorInfo(err));

  function handleShowAll(project: Project, loadedCount: number) {
    setExpandedIds((prev) => ({ ...prev, [project.id]: true }));
    if (loadedCount < project.chats) {
      void loadAllProjectChats(project.id).catch(fail);
    }
  }

  return (
    <section aria-label={PROJECT_WORDS.projects} data-projects-section className="mb-2">
      <div aria-hidden className="px-2.5 pt-1 pb-1 text-meta font-medium">
        {PROJECT_WORDS.projects}
      </div>
      <ul className="space-y-0.5">
        {projects.map((p) => {
          const fromMain = props.chats.filter((c) => c.projectId === p.id);
          const allLoaded = allChatsByProject[p.id];
          const projectChats = allLoaded && allLoaded.length >= fromMain.length ? allLoaded : fromMain;
          // Newest first (updatedAt desc, id desc).
          const sorted = [...projectChats].sort((a, b) => b.updatedAt - a.updatedAt || b.id - a.id);
          const expanded = Boolean(expandedIds[p.id]);
          const shown = expanded ? sorted : sorted.slice(0, INITIAL_VISIBLE_CHATS);
          const totalCount = Math.max(p.chats, sorted.length);
          // The main list holds only the newest chats: an older one of this project is read with
          // Show all, which is offered while any of them is missing.
          const missing = !allLoaded && sorted.length < p.chats;
          const showsAll = expanded && !missing;
          const hasMore = missing || totalCount > INITIAL_VISIBLE_CHATS;
          const displayName = visiblePath(p.name);

          return (
            <li key={p.id} data-project-row={p.id}>
              <div className="group/proj flex items-center rounded-lg hover:bg-bg-muted/70">
                <button
                  type="button"
                  aria-expanded={!p.folded}
                  onClick={() => void updateProject(p.id, { folded: !p.folded }).catch(fail)}
                  className={`flex min-w-0 flex-1 items-center gap-1.5 rounded-lg px-2 py-1.5 text-left text-sm font-medium ${FOCUS_RING}`}
                >
                  <ChevronRight
                    size={13}
                    className={`shrink-0 text-fg-muted transition-transform ${p.folded ? "" : "rotate-90"}`}
                    aria-hidden
                  />
                  <Folder size={13} className="icon-glass shrink-0 text-accent" aria-hidden />
                  <span className="min-w-0 flex-1 truncate">{displayName}</span>
                  {p.chats > 0 && <span className="shrink-0 text-xs text-fg-muted">{p.chats}</span>}
                </button>
                <div className="flex shrink-0 items-center opacity-0 group-hover/proj:opacity-100 group-focus-within/proj:opacity-100 [@media(hover:none)]:opacity-100">
                  <Tip content={PROJECT_WORDS.newChatIn(displayName)}>
                    <button
                      type="button"
                      aria-label={PROJECT_WORDS.newChatIn(displayName)}
                      className={ICON_BUTTON}
                      onClick={() => {
                        showChat();
                        void newChatInProject(p.id).catch(fail);
                      }}
                    >
                      <Plus size={13} aria-hidden />
                    </button>
                  </Tip>
                  <DropdownMenu.Root>
                    <DropdownMenu.Trigger asChild>
                      <button
                        type="button"
                        aria-label={`Project options for ${displayName}`}
                        className={ICON_BUTTON}
                      >
                        <MoreHorizontal size={13} aria-hidden />
                      </button>
                    </DropdownMenu.Trigger>
                    <DropdownMenu.Portal>
                      <DropdownMenu.Content
                        align="end"
                        sideOffset={4}
                        // The Enter that chose a row can still be held as its dialog opens on Cancel.
                        onCloseAutoFocus={ignoreHeldKeys}
                        className={`${POPUP} min-w-40`}
                      >
                        <DropdownMenu.Item className={OPTION} onSelect={() => openEditDialog(p.id)}>
                          <Pencil size={13} className="shrink-0 text-fg-muted" aria-hidden />
                          <span>{PROJECT_WORDS.editProject}</span>
                        </DropdownMenu.Item>
                        <DropdownMenu.Item
                          className={`${OPTION} data-[highlighted]:text-danger`}
                          onSelect={() => setConfirmDelete(p)}
                        >
                          <Trash2 size={13} className="shrink-0 text-fg-muted" aria-hidden />
                          <span>{PROJECT_WORDS.deleteProject}</span>
                        </DropdownMenu.Item>
                      </DropdownMenu.Content>
                    </DropdownMenu.Portal>
                  </DropdownMenu.Root>
                </div>
              </div>

              <Reveal open={!p.folded && totalCount > 0}>
                <ul className="mt-0.5 ml-1.5 space-y-0.5 border-l border-border/60 pl-1" data-project-chats={p.id}>
                  {shown.map((c) => props.renderChatRow(c))}
                  {hasMore && (
                    <li>
                      <button
                        type="button"
                        onClick={() =>
                          showsAll
                            ? setExpandedIds((prev) => ({ ...prev, [p.id]: false }))
                            : handleShowAll(p, sorted.length)
                        }
                        className={`w-full rounded-lg px-2.5 py-1 text-left text-xs text-fg-muted hover:bg-bg-muted/70 hover:text-fg ${FOCUS_RING}`}
                      >
                        {showsAll ? PROJECT_WORDS.showLess : PROJECT_WORDS.showAll(totalCount)}
                      </button>
                    </li>
                  )}
                </ul>
              </Reveal>
            </li>
          );
        })}
      </ul>

      <AlertDialog.Root
        open={confirmDelete !== null}
        onOpenChange={(o) => {
          if (!o && !deleting) setConfirmDelete(null);
        }}
      >
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="dialog-overlay fixed inset-0 z-50" />
          <AlertDialog.Content className="fixed top-1/2 left-1/2 z-50 w-96 max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop">
            <AlertDialog.Title className="mb-2 text-title">
              {confirmDelete ? PROJECT_WORDS.deleteConfirmTitle(visiblePath(confirmDelete.name)) : ""}
            </AlertDialog.Title>
            <AlertDialog.Description className="mb-4 text-fg-muted">
              {PROJECT_WORDS.deleteConfirmBody}
            </AlertDialog.Description>
            <div className="flex justify-end gap-2">
              <AlertDialog.Cancel className={SECONDARY_BUTTON} disabled={deleting}>
                {PROJECT_WORDS.cancel}
              </AlertDialog.Cancel>
              <AlertDialog.Action
                disabled={deleting}
                className={`rounded-lg bg-danger px-3 py-1.5 text-sm font-medium text-danger-fg hover:bg-danger-hover disabled:opacity-60 ${FOCUS_RING}`}
                onClick={(e) => {
                  e.preventDefault();
                  if (!confirmDelete || deleting) return;
                  const id = confirmDelete.id;
                  setDeleting(true);
                  deleteProject(id)
                    .catch(fail)
                    .finally(() => {
                      setDeleting(false);
                      setConfirmDelete(null);
                    });
                }}
              >
                Delete
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </section>
  );
}
