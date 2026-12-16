import { useApp } from "../../store/app";
import { useProjects } from "../../store/projects";
import { ContextInspector } from "../context/ContextInspector";
import { PinnedList } from "../context/PinnedList";

/** The "Context" tab of the panel beside the chat: the chat's pinned instructions, then
 *  exactly what the next request would contain. */
export function ContextTab(props: { chatId: number }) {
  const projectId = useApp((s) =>
    s.detail?.chat.id === props.chatId ? (s.detail.chat.projectId ?? null) : null,
  );
  const projectName = useProjects((s) =>
    projectId !== null ? (s.projects.find((p) => p.id === projectId)?.name ?? null) : null,
  );
  return (
    <div data-chat={props.chatId}>
      <PinnedList chatId={props.chatId} projectName={projectName} />
      <ContextInspector chatId={props.chatId} />
    </div>
  );
}
