import { useApp } from "../store/app";
import { TOOLS_REFUSED } from "../lib/words";
import { PANEL_BUTTON } from "./studio/styles";

/**
 * [0.5.0 A7] Above the message box while the server of the chat's model has turned down the tools
 * from the person's connected servers. The app remembers that until it quits, so the model's next
 * replies do not ask again and fail (they start with the app's own tools), and this line says so.
 * *Try tools again* makes the next reply ask with the tools once more.
 *
 * It is about the model, not about a reply: it stays while the chat is on that model, with the
 * chat's other notices above the message box (never in the header, which is one row at 720 px).
 * Nothing shows for a model the app has no refusal of, a model on this computer, or a chat with no
 * model yet.
 */
export function ToolsRefusedLine(props: { modelRef: string | null }) {
  const refused = useApp((s) => s.toolsRefused);
  const forget = useApp((s) => s.forgetToolsRefusal);
  const { modelRef } = props;
  if (modelRef === null || !refused.includes(modelRef)) return null;
  return (
    <div className="mx-auto w-full max-w-4xl px-4 pb-1">
      <div data-tools-refused className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-sm text-fg-muted">
        <span>{TOOLS_REFUSED.line}</span>
        <button
          type="button"
          onClick={() =>
            void forget(modelRef).then((forgotten) => {
              // The focused button goes away with the line: the message box takes the keyboard's
              // place. When the app could not forget it, the line stays and so does the focus.
              if (forgotten) window.dispatchEvent(new Event("app:focus-input"));
            })
          }
          className={PANEL_BUTTON}
        >
          {TOOLS_REFUSED.again}
        </button>
      </div>
    </div>
  );
}
