// [1.1.0 V6] Starting a persona: a saved prompt that starts a new chat with its own model,
// instructions and tools. The composer's "+" menu and "/" list start one here; so can anything
// else, such as the command palette: it takes the prompt and its words, nothing of the message box,
// and it shows the chat also when it is chosen in Studio or Voice.
import * as ipc from "../lib/ipc";
import type { Chat, ModelOption, SavedPrompt } from "../lib/types";
import { PERSONA_WORDS } from "../lib/words";
import { newChatModel, toErrorInfo, useApp } from "./app";
import { editDraft } from "./drafts";
import { isLoadedNow } from "./modelChange";
import { useStudio } from "./studio";

/** What `app:focus-input` may carry: the keyboard to the message box, the caret after its text. */
export type FocusInputDetail = { caretAtEnd: boolean };

/** The starts under way, by the persona's id. */
const underWay = new Map<string, Promise<number | null>>();
/** How many starts there have been: only the newest one takes the screen. */
let starts = 0;

/**
 * Starts `persona` as a new chat, shows and opens it and writes `text` (the prompt, its blanks
 * filled) in its message box; nothing is sent.
 *
 * - A local model it names that is not the loaded one is loaded as a pick in the model list loads
 *   it (`pickModel`): a model in use is asked about first, and Cancel keeps the chat and its words.
 * - A model that is gone, or that this version cannot open, does not keep the chat from starting:
 *   the app says so. (A gone model's persona that also chooses tools is refused by the app, which
 *   says why: only it can give a new chat those tools without changing the usual ones.)
 * - A call for a persona whose chat is still being made is the same press: one chat.
 *
 * The caller fills a prompt's blanks before. Resolves with the new chat's id once it is open (a
 * model may still be loading), or null when that failed; why is shown.
 */
export function startPersona(persona: SavedPrompt, text: string): Promise<number | null> {
  const running = underWay.get(persona.id);
  if (running) return running;
  const started = start(persona, text)
    .catch((err: unknown) => {
      useApp.getState().showError(toErrorInfo(err));
      return null;
    })
    .finally(() => underWay.delete(persona.id));
  underWay.set(persona.id, started);
  return started;
}

async function start(persona: SavedPrompt, text: string): Promise<number> {
  const mine = ++starts;
  useStudio.getState().showChat();
  // The chat on screen when it was chosen.
  const from = useApp.getState().activeChatId;
  const model = persona.modelRef || null;
  // Asked of the app now: the store's list may be old.
  const listed = model === null ? null : await ipc.listModelOptions().catch(() => null);
  const option = listed?.find((o) => o.ref === model);
  const gone = listed !== null && option === undefined;
  // The app refuses a persona whose model it does not list. Without a choice of tools the same
  // chat can be made here.
  const chat =
    gone && !Array.isArray(persona.tools)
      ? await chatWithout(persona, listed)
      : await ipc.startChatWithPrompt(persona.id, newChatModel(useApp.getState()));
  editDraft(chat.id, (d) => ({ ...d, text }));
  await useApp.getState().refreshChats();
  // Another persona was chosen, or another chat opened, while this chat was made: that one has the
  // screen. This persona's chat keeps its words, and nothing more is done.
  if (mine !== starts || useApp.getState().activeChatId !== from) return chat.id;
  await useApp.getState().openChat(chat.id);
  // So does one opened while the persona's was read.
  if (useApp.getState().activeChatId !== chat.id) return chat.id;
  focusMessageBox(chat.id, { caretAtEnd: true });
  if (gone) say(PERSONA_WORDS.modelGone(persona.name), PERSONA_WORDS.modelGoneNext);
  else if (option?.cantOpen) say(PERSONA_WORDS.modelCantOpen(persona.name), PERSONA_WORDS.modelCantOpenNext);
  else if (model?.startsWith("local:") && !isLoadedNow(useApp.getState().runtime, model.slice("local:".length))) {
    // The question it may ask takes the keyboard, which comes back to the box once it is answered.
    const back = () => focusMessageBox(chat.id, { onlyIfLost: true });
    void useApp.getState().pickModel(model, { onChatSet: back }).then(back);
  }
  return chat.id;
}

/** The chat of a persona whose model is gone: its instructions, on the model a new chat would take. */
async function chatWithout(persona: SavedPrompt, listed: ModelOption[]): Promise<Chat> {
  const state = useApp.getState();
  let model = newChatModel(state);
  // Not the gone model again, which the open chat may still name.
  if (model === persona.modelRef) model = newChatModel({ ...state, detail: null, modelOptions: listed });
  const chat = await ipc.createChat(model);
  if (persona.systemPrompt?.trim()) await ipc.setSystemPrompt(chat.id, persona.systemPrompt);
  return chat;
}

/** The keyboard goes to the message box while `chatId` is still the chat shown; with `onlyIfLost`,
 *  only when nothing else has it (a dialog that closed leaves it on the page). `caretAtEnd` puts
 *  the caret after the words: the new chat's box is mounted with them in it, and so starts with the
 *  caret before them. Given back later, the keyboard leaves the caret where it is. */
function focusMessageBox(chatId: number, opts?: { onlyIfLost?: boolean; caretAtEnd?: boolean }) {
  requestAnimationFrame(() => {
    if (useApp.getState().activeChatId !== chatId) return;
    const at = document.activeElement;
    if (opts?.onlyIfLost && at !== null && at !== document.body) return;
    const detail: FocusInputDetail = { caretAtEnd: opts?.caretAtEnd ?? false };
    window.dispatchEvent(new CustomEvent("app:focus-input", { detail }));
  });
}

function say(message: string, nextStep: string) {
  useApp.getState().showError({ code: "persona_model", message, nextStep, details: "" });
}
