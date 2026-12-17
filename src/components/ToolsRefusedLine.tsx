import { useApp } from "../store/app";
import { TOOLS_REFUSED } from "../lib/words";
import { PANEL_BUTTON } from "./studio/styles";
import { CHAT_COLUMN } from "./chatStyles";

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
 *
 * [0.5.0 A7.2, review] It stands until *Try tools again*, so in a window made short by a zoom (under
 * 28rem high: the smallest window at 150%) its two lines and the button above them left the
 * messages no room and pushed the message box under the window's edge. There the sentence and the
 * button are one row, as the model gate's are (E1.1): the button keeps its words, 8 px less tall,
 * and the sentence is cut with an ellipsis where it is too long for what is left; the tooltip and
 * a screen reader have it whole. At 100% no window is that short, and nothing changes. The class
 * names are written out in full: Tailwind finds them by reading the source.
 */
export function ToolsRefusedLine(props: { modelRef: string | null }) {
  const refused = useApp((s) => s.toolsRefused);
  const forget = useApp((s) => s.forgetToolsRefusal);
  const { modelRef } = props;
  if (modelRef === null || !refused.includes(modelRef)) return null;
  return (
    <div className={`mx-auto w-full ${CHAT_COLUMN} px-4 pb-1`}>
      <div
        data-tools-refused
        className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-sm text-fg-muted [@media(max-height:28rem)]:flex-nowrap"
      >
        <span
          title={TOOLS_REFUSED.line} // title: shows the whole cut-off name
          className="[@media(max-height:28rem)]:min-w-0 [@media(max-height:28rem)]:truncate"
        >
          {TOOLS_REFUSED.line}
        </span>
        <button
          type="button"
          onClick={() =>
            void forget(modelRef).then((forgotten) => {
              // The focused button goes away with the line: the message box takes the keyboard's
              // place. When the app could not forget it, the line stays and so does the focus.
              if (forgotten) window.dispatchEvent(new Event("app:focus-input"));
            })
          }
          className={`${PANEL_BUTTON} [@media(max-height:28rem)]:shrink-0 [@media(max-height:28rem)]:py-0.5`}
        >
          {TOOLS_REFUSED.again}
        </button>
      </div>
    </div>
  );
}
