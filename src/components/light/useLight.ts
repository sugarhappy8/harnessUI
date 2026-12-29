import { holdsModel, switchingTo, useWaiting } from "../../store/modelChange";
import { turnChatId, useApp } from "../../store/app";
import { runningCount, useStudio } from "../../store/studio";
import { useVoice } from "../../store/voice";

/** What the light says (styles/light.css): what the model is doing right now. */
export type Light = "asleep" | "waking" | "awake" | "thinking" | "speaking" | "asking" | "making" | "failed";

/** Which wall it falls on: the home page and an empty chat, a conversation, Studio or Voice. */
export type Room = "home" | "chat" | "studio" | "voice";

/** The state of the light. It answers one word, so whoever draws with it is drawn again when the
 *  state changes and not at every piece of a reply.
 *
 *  In the chat it is about the open chat's own model, as the words there are: a chat on a model
 *  that is not in memory lies in the shade though another one is loaded (the sidebar's foot names
 *  that one). In Studio and in Voice it is about what is being made there. */
export function useLight(): Light {
  const turn = useApp((s) => {
    const chat = turnChatId(s);
    if (chat === null) return null;
    // It stands still until the person answers: nothing in the room may look like work.
    if (s.approvals.some((a) => a.chatId === chat)) return "asking" as const;
    return s.generation?.text ? ("speaking" as const) : ("thinking" as const);
  });
  const view = useStudio((s) => s.view);
  const making = useStudio((s) => s.view === "studio" && runningCount(s) > 0);
  const voicing = useVoice((s) => s.clips.some((c) => c.state === "working"));
  const switchPath = useWaiting((s) => s.path);
  const model = useApp((s) => {
    const ref = s.detail?.chat.modelRef ?? null;
    if (view !== "chat" || ref === null) return s.runtime?.state ?? "stopped";
    // A model on a server is always up.
    if (!ref.startsWith("local:")) return "ready";
    const path = ref.slice(6);
    if (switchingTo(s.runtime, path, switchPath)) return "starting";
    return holdsModel(s.runtime, path) ? (s.runtime?.state ?? "stopped") : "stopped";
  });
  if (making || (view === "voice" && voicing)) return "making";
  if (model === "starting") return "waking";
  if (turn !== null) return turn;
  if (model === "ready") return "awake";
  return model === "failed" ? "failed" : "asleep";
}

/** How far that is, 0 to 1, for the sill: a model that loads, a picture or a clip being made.
 *  `null` while nobody can say. */
export function useShare(light: Light): number | null {
  const loaded = useApp((s) => (s.runtime?.state === "starting" ? (s.runtime.progress ?? null) : null));
  const view = useStudio((s) => s.view);
  const made = useStudio((s) => Object.values(s.live).find((r) => r.status === "running")?.progress ?? null);
  const spoken = useVoice((s) => {
    const clip = s.clips.find((c) => c.state === "working");
    return clip && clip.piecesTotal > 0 ? clip.piecesDone / clip.piecesTotal : null;
  });
  if (light === "waking") return loaded;
  if (light !== "making") return null;
  return view === "voice" ? spoken : made;
}

export function useRoom(): Room {
  const view = useStudio((s) => s.view);
  const empty = useApp((s) => s.activeChatId === null || (s.detail !== null && s.detail.messages.length === 0));
  return view === "chat" ? (empty ? "home" : "chat") : view;
}
