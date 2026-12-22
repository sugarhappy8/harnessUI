// Voice's store (0.3.0). Which section the main window shows is `view` in ./studio (the chat,
// Studio or Voice); this store holds what Voice itself shows.
//
// Task W1, the shell: what Voice has saved (the installed and the suggested models, the person's
// voices, the preferences, the engine's status and the newest clips), read when Voice is first
// shown (`load`) and again each time it is shown (`reread`); the three Voice events and the
// app's downloads, followed for as long as the app runs (`followVoice`, which App starts); the
// model Voice speaks with, the voice chosen and the text typed; whether Get models is open; and
// one action for every command of the Voice contract (../components/voice/api.ts).
//
// Task W2, making clips: the first run's one rule (`isFirstRun`, and the model the store chooses
// when one is installed and none chosen, whichever read found it); which voice a model can
// speak with (`voiceToUse`, `voiceProblem`, and `voicesUnsure` while a cloning model's voices
// are not known, with `gettingVoices` while they are got); *Make again*; the playback speed,
// kept for the session; and the one sound that plays at a time (`playbackStarted`,
// `playbackEnded`, `stopAllPlayback`).
//
// Task W3, making a voice: its name's rules (`nameProblem`), the model a new voice is tried with
// (`cloningModel`), its two dialogs (*Make a voice* and the person's voices, one open at a time),
// and *Use this voice* (`chooseOwnVoice`).
//
// Task W5, getting models: the repository whose page Get models' detail panel shows (`detail`),
// the pages read this session (`repos`, the newest read kept), why the page shown could not be
// read (`detailError`, said in the panel), which model a repository's finished download
// installed, and whether *Add a model file* is open.
//
// Where a failure goes. An action rejects with what went wrong, and whoever called it shows it:
// `fail` puts it on the section's banner (`error`), and a dialog may show it beside what was
// pressed instead. What the store starts by itself (the models read again after an event, the
// first model used saved as the default) goes to the banner. Nothing fails silently.
import { create } from "zustand";
import * as api from "../components/voice/api";
import type {
  Consent,
  NewVoice,
  ReferenceAnalysis,
  ReferencePart,
  Voice,
  VoiceChoice,
  VoiceClip,
  VoiceClipDeleted,
  VoiceClipsPage,
  VoiceDownloadGroup,
  VoiceEngineStatus,
  VoiceFilesInspection,
  VoiceFolderOwner,
  VoiceModel,
  VoiceModels,
  VoicePrefs,
  VoicePrefsPatch,
  VoiceRepoDetail,
  VoiceSearchResult,
} from "../components/voice/types";
import * as ipc from "../lib/ipc";
import { listenInEffect } from "../lib/listen";
import type { ErrorInfo } from "../lib/types";
import { VOICE } from "../lib/words";
import { toErrorInfo } from "./app";
import { followDownloads, useDownloads } from "./downloads";
import { useStudio } from "./studio";

export type VoiceFullView = null | "getModels" | "transcribe" | "books";

export interface VoiceState {
  /** Whether what Voice has saved was read (when Voice is first shown). */
  loaded: boolean;
  /** The installed models and the catalog's suggested ones; `null` until read. */
  models: VoiceModels | null;
  /** The voices the person made. */
  voices: Voice[];
  /** Settings → Voice; `null` until read. */
  prefs: VoicePrefs | null;
  /** [0.7.0 D8.3b] Ownership state of the active Voice folder; `null` until checked. */
  folderOwner: VoiceFolderOwner | null;
  /** The voice engine's newest status; `null` until read. */
  engine: VoiceEngineStatus | null;
  /** The engine's failure the person dismissed on the banner (Task WW1, R1-2): it stays away,
   *  however often the same status is read again, until the engine leaves the failed state. */
  engineDismissed: VoiceEngineStatus | null;
  /** The clips read so far and those reported since, newest first, each at its newest state. */
  clips: VoiceClip[];
  /** The cursor of the page of older clips; `null` when there is none. */
  next: string | null;
  /** What the section's banner says went wrong, until it is dismissed. */
  error: ErrorInfo | null;
  /** [0.7.0 C12/C21] Active full-page view inside Voice, or `null` for the clips + composer. */
  fullView: VoiceFullView;
  /** Whether Get models is open (a full view, in place of the clips and the text box). */
  getModelsOpen: boolean;
  /** The model Voice speaks with; `null` only while none is installed, which shows the first
   *  run (`isFirstRun`). Whenever the models are read with one installed and none chosen (or
   *  the chosen one gone), one is chosen: the preferences' default model when it is installed,
   *  else the first installed one. So a model that finishes installing ends the first run,
   *  whether Voice was shown then or is shown again later. A model that arrives while another
   *  is chosen changes nothing: its card offers *Use it*. */
  modelId: string | null;
  /** The voice chosen; it starts at the preferences' default voice. */
  voice: VoiceChoice;
  /** The text typed in the text box. */
  text: string;
  /** How fast clips play: 0.75, 1, 1.25 or 1.5. Kept for the session, not in the preferences. */
  speed: number;
  /** The clip Create last started here; the view brings its card into sight. */
  startedClip: string | null;
  /** What the latest clip delete did with a sound file it did not remove (Task RW1): not in the
   *  Voice folder (a clip made in an earlier one keeps its file there), or not removable; `null`
   *  once it was removed, or there was none, and again when a clip is started. Said under the
   *  clips, since the clip's card is gone. */
  deletedSound: Extract<VoiceClipDeleted["sound"], "notFound" | "notRemoved"> | null;
  /** The models being loaded once so their voices are known (`prepareModel`), by id, for as
   *  long as that takes: the voice picker and Create say so meanwhile. */
  gettingVoices: string[];
  /** The voice models' downloads that finished while Voice followed them, by download group id,
   *  newest first: their cards say "Ready" with *Use it* until the model is used. */
  doneDownloads: string[];
  /** Whether *Make a voice* is open (Task W3). */
  makeVoiceOpen: boolean;
  /** Whether the person's voices are open (the voice picker's *Manage voices*). */
  voicesOpen: boolean;
  /** The repository whose page Get models' detail panel shows (Task W5); `null` while none is. */
  detail: string | null;
  /** The repositories' pages read this session, by repository: one opened again shows at once
   *  as it was read, while it is read again. */
  repos: Record<string, VoiceRepoDetail>;
  /** Why the page shown could not be read, by its latest read; `null` while it was, or is on its
   *  way. Said in the panel, never on the section's banner. */
  detailError: ErrorInfo | null;
  /** Whether *Add a model file* is open. */
  addFilesOpen: boolean;
  /** Why Voice was opened on its way to a model (Task W4: a reply read aloud with no voice model
   *  yet), said over the first run and Get models while no model is chosen; `null` otherwise.
   *  Set by `explainGetModels`, for the opening that follows only (0.3.0 VP2). */
  getModelsWhy: string | null;

  /** Reads everything Voice has saved, in five reads; rejects, with nothing marked read, when
   *  one fails (the view asks again the next time Voice is shown, or on *Try again*). */
  load(): Promise<void>;
  /** Reads the models, the voices, the preferences, the engine's status and the newest clips
   *  again (the clips are followed by their event, which a clip may have ended without). */
  reread(): Promise<void>;
  /** Puts what went wrong on the section's banner. */
  fail(e: unknown): void;
  dismissError(): void;
  showFullView(view: VoiceFullView): void;
  showGetModels(open: boolean): void;
  refreshFolderOwner(): Promise<void>;
  takeOverFolder(): Promise<void>;
  /** Says `why` Voice is being opened (on its way to a model): kept for the opening of Voice that
   *  follows (or while Voice is shown already), let go once Voice is left, and never said when
   *  Voice is opened another way (0.3.0 VP2). */
  explainGetModels(why: string): void;
  /** *Use it*, and a model picked in the model sheet: installed model `id` is the one Voice
   *  speaks with, and Get models closes. While the preferences have no default model that is
   *  installed, it becomes the default too, so reading aloud in a chat has a model without a
   *  visit to Settings. A built-in voice the model does not have gives way to its default
   *  voice. A model whose voices are not known yet is loaded once, so they are (design 6.2:
   *  choosing such a model starts the engine). A model the store chose itself is not loaded by
   *  the store: the view has a cloning one's voices got once Voice is shown. */
  pickModel(id: string): void;
  setVoice(voice: VoiceChoice): void;
  setText(text: string): void;
  setSpeed(speed: number): void;
  /** Opens or closes *Make a voice*; opening it closes the person's voices (one dialog at a
   *  time: *Make a voice* is offered from inside that list too). */
  showMakeVoice(open: boolean): void;
  /** Opens or closes the person's voices; opening them closes *Make a voice*. */
  showVoices(open: boolean): void;
  /** Opens repository `repo`'s page in Get models' detail panel: what was read of it this
   *  session shows at once, and it is read again (`refreshRepo`). */
  openRepo(repo: string): Promise<void>;
  /** Reads repository `repo`'s page again. Only the newest read asked is kept (an older answer
   *  never takes a newer one's place); one that fails is said in the panel while the page is
   *  shown (`detailError`), and the page read before stays. Never rejects. */
  refreshRepo(repo: string): Promise<void>;
  /** Closes the detail panel. */
  closeRepo(): void;
  /** Opens or closes *Add a model file*. */
  showAddFiles(open: boolean): void;
  /** *Use this voice*: voice `voiceId` of the person's is the one chosen. When the chosen model
   *  cannot clone, a model that does is chosen with it (`cloningModel`); with none installed the
   *  model stays, and the composer says why it cannot use the voice. */
  chooseOwnVoice(voiceId: string): void;
  /** *Make again*: puts `clip`'s text, model and voice back in the composer, and starts nothing.
   *  Says which of the two could be put back: a model that is gone leaves the one chosen, and a
   *  voice that cannot be found leaves the model's default voice chosen (none at all for a
   *  model that has none: Create then says to pick one). */
  makeAgain(clip: VoiceClip): { model: boolean; voice: boolean };
  /** A clip's state from its event or a command's answer; of two copies of a clip, only the one
   *  with the higher `seq` is kept. */
  applyClip(clip: VoiceClip): void;
  /** The engine's status from its event. */
  applyEngine(status: VoiceEngineStatus): void;
  /** The engine's failure put away from the banner (`engineDismissed`). */
  dismissEngine(): void;

  // ---- one action per command ----
  /** `voice_models`, read again. */
  refreshModels(): Promise<void>;
  /** Download on a suggested model's card: starts it, reads the downloads and the models again
   *  so the card shows it, and returns the download group's id. */
  downloadSuggested(catalogId: string): Promise<string>;
  /** Loads a model once so its voices are known; it takes its place among the installed ones
   *  (its voices are never left unknown: a loaded model that names none has none). Asked again
   *  while the answer is on its way, it is that same ask; `gettingVoices` lists it meanwhile. */
  prepareModel(id: string): Promise<VoiceModel>;
  deleteModel(id: string): Promise<void>;
  refreshEngine(): Promise<void>;
  stopEngine(): Promise<void>;
  refreshPrefs(): Promise<void>;
  /** Changes only the fields `patch` sends. */
  setPrefs(patch: VoicePrefsPatch): Promise<void>;
  consent(): Promise<Consent>;
  refreshVoices(): Promise<void>;
  analyzeReference(paths: string[]): Promise<ReferenceAnalysis>;
  previewReference(paths: string[], parts: ReferencePart[]): Promise<ArrayBuffer>;
  /** How many seconds of `parts` the reference keeps once the silence at its two ends is
   *  trimmed (Task RW3). */
  measureReference(paths: string[], parts: ReferencePart[]): Promise<number>;
  /** *Make a voice* closed without a voice saved: the backend lets go of the sound it read
   *  from the recordings (Task RW4). */
  forgetReference(): Promise<void>;
  createVoice(voice: NewVoice): Promise<Voice>;
  renameVoice(id: string, name: string): Promise<Voice>;
  /** Deletes a voice; when it was the one chosen, the model's own voice is. */
  deleteVoice(id: string): Promise<void>;
  voiceReference(id: string): Promise<ArrayBuffer>;
  /** Create: the new clip joins the clips at the top, and is `startedClip`. */
  startClip(text: string, modelId: string, voice: VoiceChoice): Promise<VoiceClip>;
  cancelClip(id: string): Promise<void>;
  /** *Show older*: the page of clips after the ones held; nothing when there is none. */
  loadMoreClips(): Promise<void>;
  /** Deletes a clip; what became of a sound file it did not remove is `deletedSound`. */
  deleteClip(id: string): Promise<void>;
  /** Lets `deletedSound` go: the clips page closed (Task RW3). */
  forgetDeletedSound(): void;
  clipBytes(id: string): Promise<ArrayBuffer>;
  /** [0.7.0 C11] Fetches finished piece `index` bytes while a clip is still working. */
  clipPieceBytes(id: string, index: number): Promise<ArrayBuffer>;
  saveClipAs(id: string, path: string): Promise<void>;
  speak(requestId: string, text: string, modelId: string | null, voice: VoiceChoice | null): Promise<ArrayBuffer>;
  cancelSpeak(requestId: string | null): Promise<void>;
  search(text: string): Promise<VoiceSearchResult[]>;
  repo(repo: string): Promise<VoiceRepoDetail>;
  /** Starts a repository's download, reads the downloads again, and returns the group's id. */
  downloadRepo(repo: string, revision: string, backbone: string, mmproj: string): Promise<string>;
  inspectFiles(paths: string[]): Promise<VoiceFilesInspection>;
  /** Adds a model from two files; it joins the installed ones. */
  addFiles(backbone: string, mmproj: string, mode: "copy" | "inPlace"): Promise<VoiceModel>;
}

/** Newest first, as `voice_clips` pages them: by when each was made, then by id. */
function newestFirst(a: VoiceClip, b: VoiceClip): number {
  if (a.createdAt !== b.createdAt) return a.createdAt < b.createdAt ? 1 : -1;
  return a.id < b.id ? 1 : a.id > b.id ? -1 : 0;
}

/** Whether the backend forgot `clip`: one cancelled before any piece was made is deleted, and its
 *  last event says it stopped with `piecesDone` 0 (clips.rs `finish`). The list holds it still,
 *  so a copy read before, with a lower `seq`, cannot bring it back; it shows no card. */
export function forgotten(clip: VoiceClip): boolean {
  return clip.state === "stopped" && clip.piecesDone === 0;
}

/** Whether `clip` waits its turn (Task WW1, R2-09): the backend makes one clip at a time, first
 *  in first out, so a clip being made with no piece done yet, while an older one is being made
 *  too, is not being spoken: it waits for the clip before it. */
export function waitsItsTurn(clips: readonly VoiceClip[], clip: VoiceClip): boolean {
  if (clip.state !== "working" || clip.piecesDone > 0) return false;
  const made = Date.parse(clip.createdAt);
  return clips.some((c) => c.id !== clip.id && c.state === "working" && Date.parse(c.createdAt) < made);
}

/** `clips` with each of `more` put in: a clip not held yet joins in its place, and one held is
 *  replaced only by a copy with a higher `seq` (or the same, with `readAgain`: a clip the
 *  backend labels again keeps its seq). Task WW3: a clip held is replaced in its own place, and
 *  every other clip keeps its object, so a clip's event (one each piece spoken) neither sorts the
 *  whole list again nor draws any card but its own; the list is sorted only when one joins. */
function withClips(clips: VoiceClip[], more: VoiceClip[], readAgain = false): VoiceClip[] {
  const at = new Map(clips.map((c, i) => [c.id, i]));
  let out: VoiceClip[] | null = null;
  let joined = false;
  for (const clip of more) {
    const i = at.get(clip.id);
    const held = i === undefined ? undefined : (out ?? clips)[i];
    if (held && (readAgain ? clip.seq < held.seq : clip.seq <= held.seq)) continue;
    out ??= [...clips];
    if (i !== undefined && held && held.createdAt === clip.createdAt) out[i] = clip;
    else if (i !== undefined) {
      out[i] = clip;
      joined = true;
    } else {
      at.set(clip.id, out.length);
      out.push(clip);
      joined = true;
    }
  }
  if (out === null) return clips;
  return joined ? out.sort(newestFirst) : out;
}

/** Whether model `id` is installed. */
function isInstalled(models: VoiceModels | null, id: string | null): boolean {
  return id !== null && (models?.installed.some((m) => m.id === id) ?? false);
}

/** The model to start on: the preferences' default when it is installed, else the first
 *  installed one; `null` when nothing is installed. */
function startingModel(models: VoiceModels | null, prefs: VoicePrefs | null): string | null {
  if (prefs && isInstalled(models, prefs.defaultModelId)) return prefs.defaultModelId;
  return models?.installed[0]?.id ?? null;
}

/** The first run's rule, in one place: "Get a voice model" shows while no model is chosen and
 *  none is installed. With one installed and none chosen the store chooses one as it reads the
 *  models (`modelId`), so the two never disagree: the composer is there exactly when a model
 *  is chosen. Task WW1 (R2-01): clips held (a card each: not `forgotten`), or an older page of
 *  them, are no first run, though no model is left (the only one deleted, whose box says its
 *  clips stay): the clips stay in sight under a short strip that says to get a model. */
export function isFirstRun(s: Pick<VoiceState, "modelId" | "models" | "clips" | "next">): boolean {
  return noModelLeft(s) && s.next === null && !s.clips.some((c) => !forgotten(c));
}

/** No model chosen and none installed: nothing to make a clip with, so there is no composer
 *  (the first run, or clips kept with no model left: Task WW1). */
export function noModelLeft(s: Pick<VoiceState, "modelId" | "models">): boolean {
  return s.modelId === null && (s.models?.installed.length ?? 0) === 0;
}

/** `voice` as it stands once `model` is the one chosen: a built-in voice the model is not known
 *  to have gives way to the model's default voice. A voice of the person's stays (the composer
 *  says when the model cannot use it). */
function voiceFor(voice: VoiceChoice, model: VoiceModel | undefined): VoiceChoice {
  if (voice.kind !== "builtIn") return voice;
  return model?.voices?.includes(voice.name) ? voice : { kind: "default" };
}

/**
 * The voice Create sends for `model`, from the voice chosen. The models differ in their own
 * voices (as the real engine has them): many named ones (Kokoro), one named "default"
 * (Chatterbox), none at all with cloning (Qwen3-TTS), or one with no name and no cloning
 * (Soprano). `{ kind: "default" }` is the model's default voice. A model with one voice and no
 * cloning speaks with that voice whatever was chosen before: there is nothing to pick. A voice
 * of the person's that is gone is no voice chosen, and a built-in voice the model is known not
 * to have is its default voice (a model never loaded is taken at the choice's word).
 */
export function voiceToUse(voice: VoiceChoice, voices: readonly Voice[], model: VoiceModel | null): VoiceChoice {
  if (model !== null && !model.clones && model.voices !== null && model.voices.length === 0) return { kind: "default" };
  if (voice.kind === "own" && !voices.some((v) => v.id === voice.voiceId)) return { kind: "default" };
  if (voice.kind === "builtIn" && model !== null && model.voices !== null && !model.voices.includes(voice.name)) {
    return { kind: "default" };
  }
  return voice;
}

/**
 * Whether what `model` would speak with cannot be told yet: a model that clones and was never
 * loaded may have a voice of its own or none, and with none only a voice of the person's will
 * do. So with no voice of the person's chosen, its voices are got before anything is made
 * (the view has them got as it shows such a model; Create waits for them). A model that does
 * not clone always has a voice of its own.
 */
export function voicesUnsure(voice: VoiceChoice, voices: readonly Voice[], model: VoiceModel | null): boolean {
  return model !== null && model.clones && model.voices === null && voiceToUse(voice, voices, model).kind !== "own";
}

/**
 * Why `model` cannot speak with the voice chosen; `null` when it can. "notCloning": a voice of
 * the person's with a model that does not clone. "pickVoice": a model that clones and has no
 * voice of its own, with none of the person's chosen: its default is no choice (it would speak
 * in a voice that changes with every clip). A model never loaded is refused nothing for its
 * voices: they are not known until it is loaded once.
 */
export function voiceProblem(
  voice: VoiceChoice,
  voices: readonly Voice[],
  model: VoiceModel,
): "notCloning" | "pickVoice" | null {
  const used = voiceToUse(voice, voices, model);
  if (used.kind === "own") return model.clones ? null : "notCloning";
  return model.clones && model.voices !== null && model.voices.length === 0 ? "pickVoice" : null;
}

/** The voice to start with: the preferences' default voice, unless it is a built-in voice the
 *  chosen model is known not to have (a model never loaded is taken at the preferences' word). */
function startingVoice(prefs: VoicePrefs, model: VoiceModel | undefined): VoiceChoice {
  const voice = prefs.defaultVoice;
  if (voice.kind !== "builtIn" || !model || model.voices === null) return voice;
  return model.voices.includes(voice.name) ? voice : { kind: "default" };
}

/** The label the backend gives a clip whose voice of the person's was deleted. */
const DELETED_VOICE = "voice deleted";

/** The voice `clip`'s label names, among the person's voices and `model`'s built-in ones (the
 *  model the composer then holds): "Mira", "af_heart", or the first of "Mira, Tom" that is
 *  found. A clip made with its model's own voice is named by that voice or by the model.
 *  `null` when it cannot be found ("voice deleted", or a voice renamed since). The clip
 *  records the voice by its label only. A model whose voices are not known yet (never loaded)
 *  is taken at the label's word: one name that is no voice of the person's is its built-in
 *  voice, kept by that name. */
function voiceOfClip(clip: VoiceClip, voices: Voice[], model: VoiceModel | undefined): VoiceChoice | null {
  const label = clip.voiceLabel;
  const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();
  for (const name of [label, ...label.split(",")]) {
    const own = voices.find((v) => same(v.name, name));
    if (own) return { kind: "own", voiceId: own.id };
    const builtIn = model?.voices?.find((v) => same(v, name));
    if (builtIn !== undefined) return { kind: "builtIn", name: builtIn };
  }
  if (label.trim() === "" || same(label, clip.modelName)) return { kind: "default" };
  if (model !== undefined && model.voices === null && !label.includes(",") && !same(label, DELETED_VOICE)) {
    return { kind: "builtIn", name: label.trim() };
  }
  return null;
}

/** The longest a voice's name may be, in characters as a person counts them. */
export const NAME_MAX = 40;

/** The longest a clip's text may be, in characters as the backend counts them (one for each
 *  code point: an emoji counts as one). Longer text is refused, so Create says so first. */
export const CLIP_MAX_CHARS = 20_000;

/** The most characters of typed text a search for voice models sends (the backend cuts the
 *  rest, `VOICE_SEARCH_TEXT_MOST`), so the search box takes no more (Task FW2). */
export const SEARCH_MAX_CHARS = 200;

/** A made voice's reference (the backend's, in the Voice contract): at least 5 and at most 15
 *  seconds of speech, in at most 15 parts. */
export const REFERENCE_LEAST_SECONDS = 5;
export const REFERENCE_MOST_SECONDS = 15;
export const REFERENCE_MOST_PARTS = 15;

/** What is wrong with `name` as a voice's name; `null` when nothing is. A name is 1 to
 *  `NAME_MAX` characters once the spaces around it are left out, has no colon, `:` or the
 *  full-width `：` (it is used in "Name:" lines, and the backend refuses both), and is no
 *  other voice's in any case or Unicode form. `except` is the voice being renamed: its own
 *  name is not taken. An emoji counts as one character. */
export function nameProblem(
  name: string,
  voices: readonly Voice[],
  except?: string,
):
  | { kind: "empty" }
  | { kind: "colon" }
  | { kind: "long"; length: number }
  | { kind: "taken"; name: string }
  | null {
  // In one Unicode form (NFC), as the backend keeps names: an accent typed apart from its
  // letter is the same name, and one character (Task RW3).
  const trimmed = name.trim().normalize("NFC");
  if (trimmed === "") return { kind: "empty" };
  if (/[:\uFF1A]/.test(trimmed)) return { kind: "colon" };
  const length = [...trimmed].length;
  if (length > NAME_MAX) return { kind: "long", length };
  const lower = trimmed.toLowerCase();
  const taken = voices.find((v) => v.id !== except && v.name.trim().normalize("NFC").toLowerCase() === lower);
  return taken ? { kind: "taken", name: taken.name } : null;
}

/** The model a new voice is tried with, and *Use this voice* turns to: the chosen model when it
 *  clones, else the preferences' default model when it is installed and clones, else the first
 *  installed model that clones; `null` when none does. */
export function cloningModel(s: Pick<VoiceState, "models" | "modelId" | "prefs">): VoiceModel | null {
  const installed = s.models?.installed ?? [];
  const chosen = installed.find((m) => m.id === s.modelId);
  if (chosen?.clones) return chosen;
  const preferred = installed.find((m) => m.id === s.prefs?.defaultModelId);
  if (preferred?.clones) return preferred;
  return installed.find((m) => m.clones) ?? null;
}

/** Whether `group` downloads a voice model: the backend says which (`voiceModelId`), or a
 *  suggested model names it as its download. */
function isVoiceDownload(group: VoiceDownloadGroup, models: VoiceModels | null): boolean {
  return group.voiceModelId != null || (models?.suggested.some((s) => s.downloadGroup === group.id) ?? false);
}

/** Counts what the engine and the models reads were asked and told, so an answer that comes
 *  after something newer never takes its place: an engine status read before an event, or a
 *  models list asked for before a later one. */
let engineHeard = 0;
let modelsAsked = 0;

/** Counts the repositories' pages asked for, so only the newest read asked is kept. */
let repoAsked = 0;

/** The first read while it is on its way: asked for again meanwhile (React's development mode
 *  runs the view's effect twice), it is that same read, never a second one beside it. */
let loading: Promise<void> | null = null;

/** Each model being loaded for its voices, by id, while the answer is on its way (the store's
 *  `gettingVoices` lists the same ids, for the screen). */
const preparing = new Map<string, Promise<VoiceModel>>();

/** What pauses the one sound Voice plays now; `null` while nothing plays. */
let playing: (() => void) | null = null;

/** A sound starts: whatever played is paused first, so one sound plays at a time. `stop` is
 *  what pauses this one. A clip's player calls it; reading aloud in a chat can too. */
export function playbackStarted(stop: () => void): void {
  const before = playing;
  playing = stop;
  if (before !== null && before !== stop) before();
}

/** That sound paused or ended by itself, or its player went: nothing is left to pause. */
export function playbackEnded(stop: () => void): void {
  if (playing === stop) playing = null;
}

/** Pauses whatever Voice plays now; nothing when nothing plays. For whoever else is about to
 *  make sound (reading aloud in a chat). */
export function stopAllPlayback(): void {
  const stop = playing;
  playing = null;
  stop?.();
}

/** Whether `getModelsWhy` waits for the opening of Voice that `explainGetModels` asked for. */
let whyArmed = false;

/** The ids of the downloads that installed model `id`, among the app's download groups. */
function downloadsOf(id: string | null): Set<string> {
  if (id === null) return new Set();
  return new Set(
    useDownloads
      .getState()
      .groups.filter((g: VoiceDownloadGroup) => g.voiceModelId === id)
      .map((g) => g.id),
  );
}

export const useVoice = create<VoiceState>()((set, get) => {
  /** While the preferences have no default model that is installed, model `id` becomes the
   *  default, so reading aloud in a chat has a model without a visit to Settings. A save that
   *  fails is said on the banner; the model is used all the same. */
  function saveDefault(id: string, prefs: VoicePrefs | null, models: VoiceModels | null): void {
    if (prefs !== null && !isInstalled(models, prefs.defaultModelId)) {
      get().setPrefs({ defaultModelId: id }).catch(get().fail);
    }
  }

  /** Reads the models; only the newest read asked is kept. The first run's rule (`isFirstRun`)
   *  is kept here, for every read alike (the first, Voice shown again, an event, a download
   *  that ended, a model deleted): the chosen model stays while it is installed; with none
   *  chosen, or the chosen one gone, the starting model is chosen, and is the default while
   *  there is none. */
  async function readModels(): Promise<void> {
    const asked = ++modelsAsked;
    let models = await api.voiceModels();
    if (asked !== modelsAsked) return;
    // A model listed before and not now was deleted: what said it was installed is let go.
    const listed = new Set(models.installed.map((m) => m.id));
    forget((get().models?.installed ?? []).map((m) => m.id).filter((id) => !listed.has(id)));
    // A model's voices, once a load found them, stay known: a read asked before the load ended
    // may still say they are not.
    const held = new Map(get().models?.installed.map((m) => [m.id, m]));
    const installed = models.installed.map((m) => {
      const was = held.get(m.id);
      return m.voices === null && was && was.voices !== null ? { ...m, voices: was.voices, defaultVoice: was.defaultVoice } : m;
    });
    models = { ...models, installed };
    const before = get().modelId;
    const modelId = isInstalled(models, before) ? before : startingModel(models, get().prefs);
    // Chosen here (the first download on the first run), its download has nothing left to
    // offer: its card is not to say *Use it* for what has happened already.
    const used = modelId !== before ? downloadsOf(modelId) : new Set<string>();
    set((s) => ({
      models,
      modelId,
      voice: modelId === before ? s.voice : voiceFor(s.voice, models.installed.find((m) => m.id === modelId)),
      doneDownloads: used.size === 0 ? s.doneDownloads : s.doneDownloads.filter((g) => !used.has(g)),
    }));
    if (modelId !== null && modelId !== before) saveDefault(modelId, get().prefs, models);
  }

  /** Models `gone` were deleted (0.3.0 VP2): a page read before no longer says it is installed,
   *  and their finished downloads have nothing left to offer (no "Ready" for a model that is no
   *  longer here). */
  function forget(gone: readonly string[]): void {
    if (gone.length === 0) return;
    const drop = new Set(gone.flatMap((id) => [...downloadsOf(id)]));
    // A pair names the model installed from it (Task WW1); one gone names none.
    const named = (page: VoiceRepoDetail) => page.pairs.some((p) => p.installedId !== null && gone.includes(p.installedId));
    set((s) => {
      const pages = Object.entries(s.repos);
      const stale = pages.some(([, page]) => named(page));
      return {
        repos: stale
          ? Object.fromEntries(
              pages.map(([repo, page]) => [
                repo,
                named(page)
                  ? { ...page, pairs: page.pairs.map((p) => (p.installedId !== null && gone.includes(p.installedId) ? { ...p, installedId: null } : p)) }
                  : page,
              ]),
            )
          : s.repos,
        doneDownloads: drop.size === 0 ? s.doneDownloads : s.doneDownloads.filter((g) => !drop.has(g)),
      };
    });
  }

  /** Reads the engine's status, unless its event said something newer meanwhile. */
  async function readEngine(): Promise<void> {
    const asked = engineHeard;
    const engine = await api.voiceEngineStatus();
    if (asked === engineHeard) set(withEngine(engine));
  }

  /** What follows a voice's delete (`deleteVoice`), whatever the backend said; it never throws.
   *  `deleted`: the backend said it was. After a refusal the voices are read again, to know
   *  whether the voice is gone all the same (its recording could not be removed); a read that
   *  fails leaves the list as it was. */
  async function afterVoiceDelete(id: string, deleted: boolean): Promise<void> {
    let gone = deleted;
    if (!deleted) {
      try {
        const voices = await api.voiceVoices();
        gone = !voices.some((v) => v.id === id);
      } catch (e) {
        console.warn("Voice: the voices could not be read again", e);
      }
    }
    if (!gone) return;
    set((s) => ({
      voices: s.voices.filter((v) => v.id !== id),
      voice: s.voice.kind === "own" && s.voice.voiceId === id ? { kind: "default" } : s.voice,
    }));
    // Task X1: the backend labels a clip spoken in a voice that is gone "voice deleted" as it
    // reads it, so the clips held are read again, as many pages as hold them. The voice is
    // deleted whatever this read does; a read that fails is said on the banner. Task FW2: only
    // the clips held take what is read, and the place the person had in the list (`next`)
    // stays, so the delete adds no clip and Show older reads on from where they were.
    try {
      const held = get().clips.length;
      const read: VoiceClip[] = [];
      let next: string | null = null;
      do {
        const page: VoiceClipsPage = await api.voiceClips(next);
        read.push(...page.clips);
        next = page.next;
      } while (next !== null && read.length < held);
      set((s) => {
        const ids = new Set(s.clips.map((c) => c.id));
        return { clips: withClips(s.clips, read.filter((c) => ids.has(c.id)), true) };
      });
    } catch (e) {
      get().fail(e);
    }
  }

  /** The engine's status as it is set: a status out of the failed state lets the dismissed
   *  failure go, so the engine's next failure is said. */
  function withEngine(engine: VoiceEngineStatus): Pick<VoiceState, "engine" | "engineDismissed"> {
    return { engine, engineDismissed: engine.state === "failed" ? get().engineDismissed : null };
  }

  /** The first read: everything Voice has saved, in five reads. */
  async function readAll(): Promise<void> {
    const [voices, prefs, page] = await Promise.all([
      api.voiceVoices(),
      api.voicePrefs(),
      api.voiceClips(null),
      readEngine(),
    ]);
    // The preferences first: the model to start on is theirs.
    set({ voices, prefs });
    // A model the store chose before this first read (Talk read the models while Voice was not
    // open, and could not read the preferences) is kept, as it is installed; with no default
    // saved yet it becomes the default, as the first run's rule says (re-review N-1). A default
    // the person saved is never written over.
    const chosen = get().modelId;
    await readModels();
    const now = get();
    if (chosen !== null && now.modelId === chosen && prefs.defaultModelId === null) saveDefault(chosen, prefs, now.models);
    set((s) => ({
      loaded: true,
      voice: startingVoice(prefs, s.models?.installed.find((m) => m.id === s.modelId)),
      // What `voice-clip` said while the page was on its way is newer.
      clips: withClips(s.clips, page.clips),
      next: page.next,
    }));
  }

  /** Reads the downloads after one was started; a read that fails only leaves a trace (the
   *  download started all the same, and its events follow). */
  async function readDownloads(): Promise<void> {
    await useDownloads
      .getState()
      .read()
      .catch((e: unknown) => console.warn("Voice: the downloads could not be read", e));
  }

  return {
    loaded: false,
    models: null,
    voices: [],
    prefs: null,
    folderOwner: null,
    engine: null,
    engineDismissed: null,
    clips: [],
    next: null,
    error: null,
    fullView: null,
    getModelsOpen: false,
    modelId: null,
    voice: { kind: "default" },
    text: "",
    speed: 1,
    startedClip: null,
    deletedSound: null,
    gettingVoices: [],
    doneDownloads: [],
    makeVoiceOpen: false,
    voicesOpen: false,
    detail: null,
    repos: {},
    detailError: null,
    addFilesOpen: false,
    getModelsWhy: null,

    load: () => {
      loading ??= readAll()
        .then(() => {
          void get().refreshFolderOwner();
        })
        .finally(() => {
          loading = null;
        });
      return loading;
    },
    reread: async () => {
      const [voices, prefs, page] = await Promise.all([api.voiceVoices(), api.voicePrefs(), api.voiceClips(null), readEngine()]);
      // The newest clips as they are now (Task WW3, R3-26): one that ended while its event was
      // not heard is shown as it ended. The older pages read so far stay as they were read.
      set((s) => ({ voices, prefs, clips: withClips(s.clips, page.clips) }));
      await readModels();
      void get().refreshFolderOwner();
    },
    fail: (e) => set({ error: toErrorInfo(e) }),
    dismissError: () => set({ error: null }),
    showFullView: (fullView) =>
      set(
        fullView === "getModels"
          ? { fullView, getModelsOpen: true }
          : { fullView, getModelsOpen: false, detail: null, detailError: null },
      ),
    // Closed, Get models takes its detail panel with it.
    showGetModels: (open) => get().showFullView(open ? "getModels" : null),
    refreshFolderOwner: async () => {
      try {
        const folderOwner = await api.voiceFolderOwner();
        set({ folderOwner: folderOwner ?? null });
      } catch (e) {
        console.warn("Voice: folder ownership could not be checked", e);
      }
    },
    takeOverFolder: async () => {
      await api.useVoiceFolderHere();
      await get().refreshFolderOwner();
    },
    explainGetModels: (why) => {
      whyArmed = useStudio.getState().view !== "voice";
      set({ getModelsWhy: why });
    },
    pickModel: (id) => {
      const its = downloadsOf(id);
      set((s) => ({
        modelId: id,
        fullView: null,
        getModelsOpen: false,
        getModelsWhy: null,
        detail: null,
        detailError: null,
        doneDownloads: s.doneDownloads.filter((g) => !its.has(g)),
        voice: voiceFor(s.voice, s.models?.installed.find((m) => m.id === id)),
      }));
      saveDefault(id, get().prefs, get().models);
      // The person chose it: its voices are got now, when they are not known yet.
      if (get().models?.installed.find((m) => m.id === id)?.voices === null) {
        get().prepareModel(id).catch(get().fail);
      }
    },
    setVoice: (voice) => set({ voice }),
    setText: (text) => set({ text }),
    setSpeed: (speed) => set({ speed }),
    showMakeVoice: (open) => set(open ? { makeVoiceOpen: true, voicesOpen: false } : { makeVoiceOpen: false }),
    showVoices: (open) => set(open ? { voicesOpen: true, makeVoiceOpen: false } : { voicesOpen: false }),
    openRepo: (repo) => {
      set({ detail: repo, detailError: null });
      return get().refreshRepo(repo);
    },
    refreshRepo: async (repo) => {
      const asked = ++repoAsked;
      try {
        const page = await api.voiceRepo(repo);
        if (asked !== repoAsked) return;
        set((s) => ({ repos: { ...s.repos, [repo]: page }, detailError: s.detail === repo ? null : s.detailError }));
      } catch (e: unknown) {
        if (asked !== repoAsked) return;
        // Said where the page is shown; a page no longer shown has no one waiting for it.
        if (get().detail === repo) set({ detailError: toErrorInfo(e) });
        else console.warn("Voice: a repository's page could not be read", e);
      }
    },
    closeRepo: () => set({ detail: null, detailError: null }),
    showAddFiles: (open) => set({ addFilesOpen: open }),
    chooseOwnVoice: (voiceId) => {
      const s = get();
      const chosen = s.models?.installed.find((m) => m.id === s.modelId);
      const cloner = cloningModel(s);
      if (!chosen?.clones && cloner !== null) s.pickModel(cloner.id);
      set({ voice: { kind: "own", voiceId } });
    },
    makeAgain: (clip) => {
      const s = get();
      const installed = s.models?.installed ?? [];
      const theirs = installed.find((m) => m.id === clip.modelId);
      if (theirs && theirs.id !== s.modelId) s.pickModel(theirs.id);
      const voice = voiceOfClip(clip, s.voices, theirs ?? installed.find((m) => m.id === get().modelId));
      set({ text: clip.text, voice: voice ?? { kind: "default" } });
      return { model: theirs !== undefined, voice: voice !== null };
    },
    applyClip: (clip) => set((s) => ({ clips: withClips(s.clips, [clip]) })),
    applyEngine: (engine) => {
      engineHeard += 1;
      set(withEngine(engine));
    },
    dismissEngine: () => set((s) => ({ engineDismissed: s.engine })),

    refreshModels: () => readModels(),
    downloadSuggested: async (catalogId) => {
      const group = await api.voiceDownloadSuggested(catalogId);
      await readDownloads();
      await readModels().catch((e: unknown) => console.warn("Voice: the models could not be read again", e));
      return group;
    },
    prepareModel: (id) => {
      const asked = preparing.get(id);
      if (asked && get().gettingVoices.includes(id)) return asked;
      const answer: Promise<VoiceModel> = api
        .voiceModelPrepare(id)
        .then((loaded) => {
          // Loaded, its voices are known: one that still names none has none.
          const model: VoiceModel = loaded.voices === null ? { ...loaded, voices: [] } : loaded;
          set((s) => ({
            models: s.models && { ...s.models, installed: s.models.installed.map((m) => (m.id === model.id ? model : m)) },
          }));
          return model;
        })
        .finally(() => {
          // Only its own ask: a later one for the same model has taken its place.
          if (preparing.get(id) !== answer) return;
          preparing.delete(id);
          set((s) => ({ gettingVoices: s.gettingVoices.filter((m) => m !== id) }));
        });
      preparing.set(id, answer);
      set((s) => ({ gettingVoices: s.gettingVoices.includes(id) ? s.gettingVoices : [...s.gettingVoices, id] }));
      return answer;
    },
    deleteModel: async (id) => {
      await api.voiceModelDelete(id);
      forget([id]);
      await readModels();
    },
    refreshEngine: () => readEngine(),
    stopEngine: () => api.voiceEngineStop(),
    refreshPrefs: async () => set({ prefs: await api.voicePrefs() }),
    setPrefs: async (patch) => {
      const before = get().prefs?.folder;
      const prefs = await api.voiceSetPrefs(patch);
      // Another Voice folder: a line about a sound file not in the one before is no longer true.
      set(prefs.folder === before ? { prefs } : { prefs, deletedSound: null });
      if (prefs.folder !== before) void get().refreshFolderOwner();
    },
    consent: () => api.voiceConsent(),
    refreshVoices: async () => set({ voices: await api.voiceVoices() }),
    analyzeReference: (paths) => api.voiceReferenceAnalyze(paths),
    previewReference: (paths, parts) => api.voiceReferencePreview(paths, parts),
    measureReference: async (paths, parts) => api.voiceReferenceMeasure(paths, parts),
    forgetReference: async () => {
      await api.voiceReferenceForget();
    },
    createVoice: async (voice) => {
      const made = await api.voiceCreateVoice(voice);
      set((s) => ({ voices: [...s.voices.filter((v) => v.id !== made.id), made] }));
      return made;
    },
    renameVoice: async (id, name) => {
      const renamed = await api.voiceRenameVoice(id, name);
      set((s) => ({ voices: s.voices.map((v) => (v.id === renamed.id ? renamed : v)) }));
      return renamed;
    },
    deleteVoice: async (id) => {
      // Task WW1 (R2-34): the backend deletes the voice's row first and only then removes its
      // recording, so a refusal can come once the voice is gone ("The voice is deleted, but its
      // recording could not be removed."). Whatever the call says, the voices are then set as
      // they are (read again after a refusal), the voice leaves every list once it is gone, and
      // the clips are read again; the refusal is passed on, for the list to say.
      let deleted = false;
      try {
        await api.voiceDeleteVoice(id);
        deleted = true;
      } finally {
        await afterVoiceDelete(id, deleted);
      }
    },
    voiceReference: (id) => api.voiceVoiceReference(id),
    startClip: async (text, modelId, voice) => {
      const clip = await api.voiceClipStart(text, modelId, voice);
      get().applyClip(clip);
      set({ startedClip: clip.id, deletedSound: null });
      return clip;
    },
    cancelClip: (id) => api.voiceClipCancel(id),
    loadMoreClips: async () => {
      const before = get().next;
      if (before === null) return;
      const page = await api.voiceClips(before);
      set((s) => ({ clips: withClips(s.clips, page.clips), next: page.next }));
    },
    deleteClip: async (id) => {
      const { sound } = await api.voiceClipDelete(id);
      const kept = sound === "notFound" || sound === "notRemoved" ? sound : null;
      set((s) => ({ clips: s.clips.filter((c) => c.id !== id), deletedSound: kept }));
    },
    forgetDeletedSound: () => set({ deletedSound: null }),
    clipBytes: (id) => api.voiceClipBytes(id),
    clipPieceBytes: (id, index) => api.voiceClipPieceBytes(id, index),
    saveClipAs: (id, path) => api.voiceClipSaveAs(id, path),
    speak: (requestId, text, modelId, voice) => api.voiceSpeak(requestId, text, modelId, voice),
    cancelSpeak: (requestId) => api.voiceSpeakCancel(requestId),
    search: (text) => api.voiceSearch(text),
    repo: (repo) => api.voiceRepo(repo),
    downloadRepo: async (repo, revision, backbone, mmproj) => {
      const group = await api.voiceDownloadRepo(repo, revision, backbone, mmproj);
      await readDownloads();
      return group;
    },
    inspectFiles: (paths) => api.voiceInspectFiles(paths),
    addFiles: async (backbone, mmproj, mode) => {
      const model = await api.voiceAddFiles(backbone, mmproj, mode);
      await readModels().catch((e: unknown) => console.warn("Voice: the models could not be read again", e));
      return model;
    },
  };
});

// Why Voice was opened is said for that opening only (0.3.0 VP2): Voice left, or opened by
// anything but the opening `explainGetModels` asked for, lets it go.
useStudio.subscribe((now, before) => {
  if (now.view === before.view) return;
  const kept = now.view === "voice" && whyArmed;
  whyArmed = false;
  if (!kept && useVoice.getState().getModelsWhy !== null) useVoice.setState({ getModelsWhy: null });
});

/** Follows Voice's backend: `voice-engine`, `voice-clip` and `voice-models-changed` (which reads
 *  the preferences and the models again), and the app's downloads through the store Studio follows them with
 *  (./downloads): each `download-progress` keeps the download groups up, which a suggested
 *  model's card reads, and a voice model's download that is done joins `doneDownloads` (and, for
 *  a repository whose page was read, marks the page's pair installed: Task W5); done or
 *  cancelled, the models are read again. App starts it as the app starts, as it starts Studio's
 *  (`followStudio`), outside Voice's boundary (Task WW3, R3-26): a crash in Voice stops no event,
 *  and a clip that ends meanwhile is shown as it ended once Voice draws again. Events that come
 *  before Voice is first read are kept: the first read's clips join them (`load`). Returns the
 *  function that stops following; outside the app it follows nothing. */
export function followVoice(): () => void {
  if (!ipc.isTauri()) return () => undefined;
  let stopped = false;
  const again = () => {
    const s = useVoice.getState();
    if (s.loaded) s.refreshModels().catch(s.fail);
    // Read already without Voice opened (Talk's needs, a download it started: 0.4.1 I-2): read
    // again, so what waits on them (Talk starting by itself) sees the model arrive. Not Voice's
    // read, so a failure is no banner. With nothing read yet, Voice's first read lists them.
    else if (s.models !== null) s.refreshModels().catch((e: unknown) => console.warn("Voice: the models could not be read again", e));
  };
  const stops = [
    listenInEffect(() =>
      api.onVoiceEngine((status) => {
        if (!stopped) useVoice.getState().applyEngine(status);
      }),
    ),
    listenInEffect(() =>
      api.onVoiceClip((clip) => {
        if (!stopped) useVoice.getState().applyClip(clip);
      }),
    ),
    listenInEffect(() =>
      api.onVoiceModelsChanged(() => {
        if (stopped) return;
        // Task RW1: a voice or model deleted is taken out of the preferences that named it, and
        // this event says so: they are read again first, so the models are read against them.
        const s = useVoice.getState();
        if (s.loaded) s.refreshPrefs().then(again, s.fail);
      }),
    ),
    followDownloads((group) => {
      if (stopped || (group.status !== "done" && group.status !== "cancelled")) return;
      const s = useVoice.getState();
      if (!isVoiceDownload(group, s.models)) return;
      const installed = (group as VoiceDownloadGroup).voiceModelId;
      // Kept until its model is used; a model already in use (chosen as the models were read
      // before this event came) has nothing left to offer.
      if (group.status === "done" && !s.doneDownloads.includes(group.id) && (installed == null || installed !== s.modelId)) {
        useVoice.setState({ doneDownloads: [group.id, ...s.doneDownloads] });
      }
      // A repository's page read before says which model its download installed, on the pair
      // it downloaded (Task WW1: the group names its two files).
      const page = s.repos[group.repo];
      const { voiceBackbone, voiceMmproj } = group as VoiceDownloadGroup;
      if (group.status === "done" && installed != null && page !== undefined) {
        const pairs = page.pairs.map((p) => (p.backbone === voiceBackbone && p.mmproj === voiceMmproj ? { ...p, installedId: installed } : p));
        useVoice.setState({ repos: { ...s.repos, [group.repo]: { ...page, pairs } } });
      }
      again();
    }),
  ];
  return () => {
    stopped = true;
    for (const stop of stops) stop();
  };
}

/** Why the engine failed, for the section's banner, unless the person dismissed that failure
 *  (Task WW1, R1-2): the same failure read again (Voice shown again, Get models opened or
 *  closed) stays away; another one, or one after the engine ran or started again, is said. */
export function engineFailure(s: Pick<VoiceState, "engine" | "engineDismissed">): ErrorInfo | null {
  const { engine, engineDismissed: put } = s;
  if (engine === null || engine.state !== "failed" || engine.error === null) return null;
  const same =
    put !== null &&
    put.modelId === engine.modelId &&
    put.error !== null &&
    put.error.code === engine.error.code &&
    put.error.message === engine.error.message &&
    put.error.nextStep === engine.error.nextStep &&
    put.error.details === engine.error.details;
  return same ? null : engine.error;
}

/** The line that says why Voice runs on the processor (design 6.2), while the engine runs (or
 *  is starting) with a reason; `null` otherwise: stopped, nothing runs anywhere, and a reason
 *  this version has no words for is never shown as a code. */
export function processorNote(engine: VoiceEngineStatus | null): string | null {
  if (engine === null || engine.note === null) return null;
  if (engine.state !== "ready" && engine.state !== "starting") return null;
  return (VOICE.processorNote as Record<string, string>)[engine.note] ?? null;
}
