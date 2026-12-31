// [1.1.0 V6] Starting a persona: a saved prompt that starts a new chat with its own model,
// instructions and tools. The composer's "+" menu and "/" list start one here; so can anything
// else, such as the command palette: it takes the prompt and its words, nothing of the message box,
// and it shows the chat also when it is chosen in Studio or Voice.
import * as ipc from "../lib/ipc";
import type { ModelOption, SavedPrompt } from "../lib/types";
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
 *   the app says so. In place of a gone one the chat takes another (`modelInstead`), or none; its
 *   instructions and tools are the persona's either way.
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
  const chat = await ipc.startChatWithPrompt(persona.id, modelInstead(model, listed));
  // The app looks the model up again as it makes the chat: its answer says which one was taken.
  const gone = model !== null && chat.modelRef !== model;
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

/**
 * The model a persona's chat takes when it has none of its own (the one a new chat would take now),
 * or when `own` is gone:
 *
 * - Only one that is `listed` now, that is not dimmed there and can be opened: the open chat and the
 *   store's list may still name other models that are gone. The store's list stands in for a list
 *   that could not be read.
 * - For a model that ran elsewhere, the one a new chat would take of those.
 * - For a model of this computer, only another one here, the loaded one first. With none the person
 *   picks: what they write for a local model goes to no other computer unasked.
 */
function modelInstead(own: string | null, listed: ModelOption[] | null): string | null {
  const state = useApp.getState();
  if (own === null) return newChatModel(state);
  const local = own.startsWith("local:");
  const others = (listed ?? state.modelOptions).filter(
    (o) => o.ref !== own && !o.cantOpen && !o.disabledReason && (!local || o.ref.startsWith("local:")),
  );
  const has = (ref: string | null | undefined) => others.some((o) => o.ref === ref);
  const loaded = `local:${state.runtime?.modelPath}`;
  return newChatModel({
    detail: !local && has(state.detail?.chat.modelRef) ? state.detail : null,
    // The loaded one needs no list to be there when none could be read.
    runtime: has(loaded) || (listed === null && loaded !== own) ? state.runtime : null,
    modelOptions: others,
  });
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
