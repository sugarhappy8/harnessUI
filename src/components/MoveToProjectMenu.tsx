// [0.6.5 C3.4a] Chat row button and menu to move a chat into or out of a project,
// with confirmation when the target project has an approved folder.
import { useState } from "react";
import { AlertDialog, DropdownMenu } from "radix-ui";
import { Check, FolderInput, X } from "lucide-react";
import type { ChatSummary, Project } from "../lib/types";
import { PROJECT_WORDS } from "../lib/words";
import { toErrorInfo, useApp } from "../store/app";
import { useProjects } from "../store/projects";
import { visiblePath } from "./FolderChip";
import { ICON_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { ignoreHeldKeys } from "./ui/heldKeys";
import { OPTION, POPUP } from "./ui/styles";
import { Tip } from "./ui/Tip";

/** Row icon button opening a menu of projects to move `chat` into or out of. */
export function MoveToProjectMenu(props: { chat: ChatSummary }) {
  const projects = useProjects((s) => s.projects);
  const moveChat = useProjects((s) => s.moveChat);
  const showError = useApp((s) => s.showError);
  const [confirmProject, setConfirmProject] = useState<Project | null>(null);
  const [moving, setMoving] = useState(false);

  if (projects.length === 0) return null;

  async function doMove(projectId: number | null) {
    setMoving(true);
    try {
      await moveChat(props.chat.id, projectId);
    } catch (err) {
      showError(toErrorInfo(err));
    } finally {
      setMoving(false);
      setConfirmProject(null);
    }
  }

  function handleSelect(project: Project) {
    if (props.chat.projectId === project.id) return;
    if (project.folder) {
      setConfirmProject(project);
      return;
    }
    void doMove(project.id);
  }

  return (
    <>
      <DropdownMenu.Root>
        <Tip content={PROJECT_WORDS.moveToProject}>
          <DropdownMenu.Trigger asChild>
            <button
              type="button"
              data-chat-move={props.chat.id}
              aria-label={`${PROJECT_WORDS.moveToProject} ${props.chat.title}`}
              className={ICON_BUTTON}
            >
              <FolderInput size={13} aria-hidden />
            </button>
          </DropdownMenu.Trigger>
        </Tip>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="end"
            sideOffset={4}
            // [1.1.0 V5] The key that chose a project can still be held as its question opens on Cancel.
            onCloseAutoFocus={ignoreHeldKeys}
            className={`${POPUP} min-w-44 max-h-64 overflow-y-auto`}
          >
            <DropdownMenu.Label className="px-2 py-1 text-xs text-fg-muted">
              {PROJECT_WORDS.moveToProject}
            </DropdownMenu.Label>
            {projects.map((p) => {
              const current = props.chat.projectId === p.id;
              return (
                <DropdownMenu.Item
                  key={p.id}
                  className={OPTION}
                  disabled={current || moving}
                  onSelect={() => handleSelect(p)}
                >
                  <span className="min-w-0 flex-1 truncate">{visiblePath(p.name)}</span>
                  {current && <Check size={13} className="shrink-0 text-accent" aria-hidden />}
                </DropdownMenu.Item>
              );
            })}
            {props.chat.projectId != null && (
              <>
                <DropdownMenu.Separator className="my-1 h-px bg-border" />
                <DropdownMenu.Item
                  className={OPTION}
                  disabled={moving}
                  onSelect={() => void doMove(null)}
                >
                  <X size={13} className="shrink-0 text-fg-muted" aria-hidden />
                  <span>{PROJECT_WORDS.removeFromProject}</span>
                </DropdownMenu.Item>
              </>
            )}
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>

      <AlertDialog.Root
        open={confirmProject !== null}
        onOpenChange={(o) => {
          if (!o && !moving) setConfirmProject(null);
        }}
      >
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="dialog-overlay fixed inset-0 z-50" />
          <AlertDialog.Content className="fixed top-1/2 left-1/2 z-50 w-96 max-w-[92vw] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 text-sm shadow-pop">
            <AlertDialog.Title className="mb-2 text-title">
              {confirmProject ? PROJECT_WORDS.moveFolderConfirmTitle(visiblePath(confirmProject.name)) : ""}
            </AlertDialog.Title>
            <AlertDialog.Description className="mb-4 text-fg-muted">
              {confirmProject?.folder ? PROJECT_WORDS.moveFolderConfirmBody(visiblePath(confirmProject.folder)) : ""}
            </AlertDialog.Description>
            <div className="flex justify-end gap-2">
              <AlertDialog.Cancel className={SECONDARY_BUTTON} disabled={moving}>
                {PROJECT_WORDS.cancel}
              </AlertDialog.Cancel>
              <AlertDialog.Action
                disabled={moving}
                className={PRIMARY_BUTTON}
                onClick={(e) => {
                  e.preventDefault();
                  if (confirmProject) void doMove(confirmProject.id);
                }}
              >
                Move
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </>
  );
}
