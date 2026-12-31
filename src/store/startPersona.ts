// [1.1.0 V6] Starting a persona: a saved prompt that starts a new chat with its own model,
// instructions and tools. The composer's "+" menu and "/" list start one here; so can anything
// else, such as the command palette: it takes the prompt and its words, nothing of the message box,
// and it shows the chat also when it is chosen in Studio or Voice.
import * as ipc from "../lib/ipc";
import { modelRefName } from "../lib/modelName";
import type { ErrorInfo, ModelOption, SavedPrompt } from "../lib/types";
import { PERSONA_WORDS } from "../lib/words";
import { visiblePath } from "../components/FolderChip";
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
 *   the app says so. In place of a gone one the chat takes another (`modelInstead`), named to the
 *   person with where it runs, or none; its instructions and tools are the persona's either way.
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
      say(toErrorInfo(err));
      return null;
    })
    .finally(() => underWay.delete(persona.id));
  underWay.set(persona.id, started);
  return started;
}

async function start(persona: SavedPrompt, text: string): Promise<number | null> {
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
  const gone = model !== null && chat.modelRef !== model ? goneNotice(persona.name, chat.modelRef, listed) : null;
  // Said now: the chat is there on another model, whatever has the screen or fails from here on.
  if (gone) say(gone);
  editDraft(chat.id, (d) => ({ ...d, text }));
  try {
    await useApp.getState().refreshChats();
    // Another persona was chosen, or another chat opened, while this chat was made: that one has
    // the screen. This persona's chat keeps its words, and nothing more is done.
    if (mine !== starts || useApp.getState().activeChatId !== from) return chat.id;
    await useApp.getState().openChat(chat.id);
  } catch (err) {
    if (!gone) throw err;
    // The app shows one notice at a time: this failure is added to the one about the model.
    const failed = toErrorInfo(err);
    const nextStep = `${gone.nextStep} ${failed.message} ${failed.nextStep}`;
    say({ ...gone, nextStep, details: failed.details });
    return null;
  }
  // So does one opened while the persona's was read.
  if (useApp.getState().activeChatId !== chat.id) return chat.id;
  focusMessageBox(chat.id, { caretAtEnd: true });
  if (gone) return chat.id;
  if (option?.cantOpen) say(notice(PERSONA_WORDS.modelCantOpen(persona.name), PERSONA_WORDS.modelCantOpenNext));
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
 * - For a model file of this computer, only another one, the loaded one first.
 * - [1.1.0 V7] For a model that another app on this computer served (an endpoint at this computer's
 *   address, such as Ollama), the one a new chat would take of those that run on this computer. The
 *   list says where an endpoint is while it still has another model there; with none left there,
 *   the gone one counts as one that ran elsewhere.
 *
 * With none the person picks: what they write for a model on this computer goes to no other
 * computer unasked.
 */
function modelInstead(own: string | null, listed: ModelOption[] | null): string | null {
  const state = useApp.getState();
  if (own === null) return newChatModel(state);
  const options = listed ?? state.modelOptions;
  const local = own.startsWith("local:");
  // "remote:<endpoint>:", which every model of the endpoint starts with.
  const endpoint = /^remote:\d+:/.exec(own)?.[0];
  const onThisComputer = (o: ModelOption) => o.place === "thisComputer";
  const servedHere = endpoint !== undefined && options.some((o) => o.ref.startsWith(endpoint) && onThisComputer(o));
  const allowed = (o: ModelOption) => o.ref.startsWith("local:") || (servedHere ? onThisComputer(o) : !local);
  const others = options.filter((o) => o.ref !== own && !o.cantOpen && !o.disabledReason && allowed(o));
  const has = (ref: string | null | undefined) => others.some((o) => o.ref === ref);
  const loaded = `local:${state.runtime?.modelPath}`;
  return newChatModel({
    detail: !local && has(state.detail?.chat.modelRef) ? state.detail : null,
    // The loaded one needs no list to be there when none could be read.
    runtime: has(loaded) || (listed === null && loaded !== own) ? state.runtime : null,
    modelOptions: others,
  });
}

/** What the person is told when the model of the persona called `persona` is gone: the one its chat
 *  has instead (`taken`), as the model menu names it, and where that one runs when not here. */
function goneNotice(persona: string, taken: string | null, listed: ModelOption[] | null): ErrorInfo {
  const options = listed ?? useApp.getState().modelOptions;
  const name = modelRefName(taken, options);
  if (!name) return notice(PERSONA_WORDS.modelGone(persona, null), PERSONA_WORDS.modelNoneNext);
  // A paired computer's name is in its model's ("Qwen3 8B — on Desk").
  const { source, place } = options.find((o) => o.ref === taken) ?? {};
  const where = source !== "provider" || place === "thisComputer" ? null : place === "localNetwork" ? "network" : "cloud";
  return notice(PERSONA_WORDS.modelGone(persona, visiblePath(name.text), where), PERSONA_WORDS.modelGoneNext);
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

function notice(message: string, nextStep: string): ErrorInfo {
  return { code: "persona_model", message, nextStep, details: "" };
}

function say(words: ErrorInfo) {
  useApp.getState().showError(words);
}
