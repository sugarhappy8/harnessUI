// Plain words for Studio navigation, generation composer, cards, gallery, viewer, and settings.
import type {
  Company,
  GpuPolicy,
  LocalFit,
  MediaKind,
  RefRole,
} from "../../components/studio/types";
import { formatBytes } from "../format";
import { shortcut } from "../shortcut";
import { licenceWord } from "./hardware";
import { LOCAL_MARK, andList } from "./runtime";

/** Studio's place in the app: the sidebar button and the shortcut sheet. */
export const STUDIO_NAV = {
  name: "Studio",
  /** [0.5.0 B20.3] The tab's tooltip, with its key as this computer writes it: "Studio (Ctrl+G)",
   *  or "Studio (⌘G)" on a Mac. */
  titleFor: (mac: boolean) => `Studio (${shortcut("Mod+G", mac)})`,
} as const;

/** [0.5.0 B20.5] The Studio tab while pictures or videos are being made. */
export function studioWorkingTip(working: number): string {
  return working === 1 ? "1 picture or video being made" : `${working} pictures or videos being made`;
}

export function studioTabTip(working: number, mac: boolean): string {
  return working > 0 ? `${STUDIO_NAV.titleFor(mac)} · ${studioWorkingTip(working)}` : STUDIO_NAV.titleFor(mac);
}

/** The sidebar button's name, with how many runs are working ("Studio, 1 picture or video being made"). */
export function studioButtonLabel(working: number): string {
  return working > 0 ? `${STUDIO_NAV.name}, ${studioWorkingTip(working)}` : STUDIO_NAV.name;
}

/** What an added media reference is, as the note after a model switch names it: one, then several. */
const PICTURE_NOUNS: Record<RefRole, readonly [string, string]> = {
  reference: ["added picture", "added pictures"],
  startFrame: ["start frame", "start frames"],
  endFrame: ["end frame", "end frames"],
  source: ["picture to change", "pictures to change"],
  mask: ["mask", "masks"],
  control: ["control picture", "control pictures"],
  refVideo: ["reference video", "reference videos"],
  refAudio: ["reference audio", "reference audio clips"],
  controlVideo: ["motion video", "motion videos"],
  drivingAudio: ["driving audio", "driving audio clips"],
};

/** How a setting and its value read inside Studio's sentences and chips (Tasks B4 and B6). */
export const SETTING_WORDS = {
  /** A name or a word value in the middle of a sentence: its first letter lower-cased ("Extra
   *  high" → "extra high"), unless its first word has a capital past its first letter, as a
   *  name in capitals does ("PNG", "WebP" and "CFG scale" stay as they are). */
  midSentence(text: string): string {
    const first = text.split(" ", 1)[0] ?? "";
    if (/[A-Z]/.test(first.slice(1))) return text;
    return text.charAt(0).toLowerCase() + text.slice(1);
  },
  /** A number with its field's unit: "80%", "120 ms". */
  withUnit: (value: string, unit: string) => (unit === "%" ? `${value}%` : `${value} ${unit}`),
  /** A setting known only by its key: "foo_bar" → "foo bar". */
  keyName: (key: string) => key.replaceAll("_", " "),
} as const;

/**
 * The note after switching models (Task B4): one sentence for each setting that did not carry
 * over as it was. `name` is a field's name in the middle of a sentence ("seed", "how many"),
 * `label` its name as the field shows it ("Shape"), and values are as their fields show them.
 */
export const CARRY_WORDS = {
  became: (label: string, was: string, now: string) => `${label} ${was} became ${now}.`,
  noSetting: (model: string, name: string) => `${model} has no ${name} setting, so it was removed.`,
  notOffered: (model: string, name: string, value: string) => `${model} does not offer ${name} ${value}, so it was removed.`,
  notAccepted: (model: string, key: string) => `${model} does not accept ${key}, so it was removed.`,
  /** A list or an object as a value in a sentence (never its raw text). */
  items: (n: number) => (n === 1 ? "1 item" : `${n} items`),
  aValue: "a value",
  /** A LoRA attached that was made for another type of model than the new one. */
  loraNotFor: (name: string, type: string) => `The LoRA ${name} was made for ${type} models, so it was removed.`,
  /** The LoRAs attached, by name, for a model that takes none. */
  noLoras: (model: string, names: readonly string[]) =>
    `${model} takes no LoRAs, so ${andList(names)} ${names.length === 1 ? "was" : "were"} removed.`,
  noLorasCount: (model: string, n: number) =>
    `${model} takes no LoRAs, so ${n === 1 ? "1 LoRA was" : `${n} LoRAs were`} removed.`,
  /** The LoRAs past the new model's limit, by name. */
  lorasPastLimit: (model: string, max: number, names: readonly string[]) =>
    `${model} takes up to ${max === 1 ? "1 LoRA" : `${max} LoRAs`}, so ${andList(names)} ${names.length === 1 ? "was" : "were"} removed.`,
  lorasPastLimitCount: (model: string, max: number, n: number) =>
    `${model} takes up to ${max === 1 ? "1 LoRA" : `${max} LoRAs`}, so ${n === 1 ? "1 was" : `${n} were`} removed.`,
  /** Added pictures past the new model's limit for their role (`fit` may be 0). */
  leftOut(model: string, role: RefRole, fit: number, dropped: number): string {
    const [one, many] = PICTURE_NOUNS[role];
    const was = dropped === 1 ? "1 was" : `${dropped} were`;
    if (fit === 0) return dropped === 1 ? `${model} takes no ${one}, so it was left out.` : `${model} takes no ${many}, so ${was} left out.`;
    return fit === 1 ? `Only 1 ${one} fits, so ${was} left out.` : `Only ${fit} ${many} fit, so ${was} left out.`;
  },
} as const;

/** Studio's tabs. */
export const STUDIO_TABS: Record<MediaKind, string> = { image: "Pictures", video: "Video" };

/** 0.8.0: Studio's Remix tab label alongside Pictures and Video. */
export const STUDIO_REMIX_TAB = "Remix";

/** Studio's top bar and its menu (Task B2; the prompt box's words are `STUDIO_COMPOSER`'s). */
export const STUDIO_BAR = {
  /** The button beside Studio's name that shows or hides the chat list (Ctrl/⌘ B too). */
  chatList: "Show or hide the chat list",
  tabs: "Pictures, video, or remix",
  search: "Search",
  searchPlaceholder: "Search…",
  starred: "Starred",
  grid: "Grid",
  menu: "Studio menu",
  updateLists: "Update model lists",
  updatingLists: "Updating model lists…",
  /** Cloud spending today, after the amount ("$0.84 today"). */
  spentToday: (amount: string) => `${amount} today`,
  spentTitle: "Spent on cloud models today. Runs on this computer are free.",
} as const;


/** Buttons that more than one Studio screen shows. */
export const STUDIO_ACTIONS = {
  openEndpoints: "Open Endpoints",
  getTheList: "Get the list",
  notNow: "Not now",
  /** A local model's parts checked, and what is missing or damaged fetched again. */
  downloadAgain: "Download again",
} as const;

/** The Studio engine's download size and the short name of its licence: "30 MB, MIT". The
 *  size is `formatBytes`'s, as every size Studio shows (Task U7). */
export function engineSizeWords(bytes: number, licenseName: string): string {
  return `${formatBytes(bytes)}, ${licenceWord(licenseName)}`;
}

/** The Studio engine's download, where it is missing (Tasks B8, B10 and B13): its size and the
 *  short name of its licence, "Download the Studio engine (30 MB, MIT)". */
export function engineDownloadWords(bytes: number, licenseName: string): string {
  return `Download the Studio engine (${engineSizeWords(bytes, licenseName)})`;
}

/** The Studio engine's line (Settings → Studio and Get models' footer, Tasks B10 and
 *  B13): built in on a Mac; on Windows a pack that comes with the first model, is missing,
 *  downloads or is installed. */
export const ENGINE_LINE = {
  builtIn: "Studio engine: built in",
  /** No local model yet: the pack downloads with the first one ("30 MB, MIT"). */
  withFirstModel: (size: string) => `Studio engine: comes with your first model (${size})`,
  missing: "Studio engine: missing",
  partial: "Studio engine: partly downloaded",
  installed: (build: string) => `Studio engine: installed · build ${build}`,
  /** How much of the pack is here; amounts are `formatBytes`'s ("13 MB of 30 MB"). */
  downloading: (done: string | null, total: string | null) =>
    done !== null && total !== null ? `Studio engine: downloading · ${done} of ${total}` : "Studio engine: downloading…",
  unpacking: "Studio engine: unpacking…",
  /** Linux without a development engine. */
  unavailable: "Studio engine: not available on this computer",
  /** Between the installed line and *Remove*. */
  separator: "·",
  remove: "Remove",
  removeTitle: "Remove the Studio engine?",
  /** Under the question; `size` is its download ("30 MB"). */
  removeBody: (size: string) =>
    `Pictures and videos cannot be made on this computer until it is downloaded again (${size}). Your models and results stay.`,
  cancel: "Cancel",
  // [1.1.0 V8] The button that stops the engine's download (it reads "Cancel").
  cancelDownload: "Cancel downloading the Studio engine",
} as const;

/** A recommended local model that fits, and its whole download: "FLUX.2 klein 4B fits this
 *  computer (5.3 GB)." */
export function fitsThisComputer(name: string, bytes: number): string {
  return `${name} fits this computer (${formatBytes(bytes)}).`;
}

/** Studio's empty states (Task B2), local first; the backup and cloud lines name the companies
 *  that make the tab's kind (OpenAI makes no video). */
export const STUDIO_EMPTY = {
  getLocal: "Make pictures and videos on this computer: free, and nothing is sent.",
  /** The second, smaller line under `getLocal` when no saved endpoint makes the tab's kind. */
  backup: {
    image: "No good graphics card? Cloud models are the backup: OpenRouter or OpenAI.",
    video: "Or make videos with OpenRouter: add it in Settings → Endpoints.",
  } satisfies Record<MediaKind, string>,
  /** No local model fits, and no saved endpoint makes the tab's kind. */
  cloud: {
    image:
      "This computer cannot run local models well. Cloud models run on a company's computers instead: add OpenRouter or OpenAI.",
    video:
      "This computer cannot run local video models well. OpenRouter makes videos in the cloud: add it in Settings → Endpoints.",
  } satisfies Record<MediaKind, string>,
  /** A saved endpoint makes the tab's kind but has no key, so none of its models can be used. */
  noKey: (name: string) => `${name} has no key, so Studio cannot use its models. Add a key in Settings → Endpoints.`,
  /** A saved endpoint makes the tab's kind, but its saved lists have no such model Studio can use. */
  noModel: (name: string, kind: MediaKind) =>
    `${name}'s saved lists have no ${kind === "image" ? "picture" : "video"} model Studio can use. Update model lists from the menu, or add another endpoint in Settings → Endpoints.`,
} as const;

/** The one-time suggestion while nothing is installed locally. */
export const STUDIO_SUGGESTION = {
  text: (name: string) => `Studio works on this computer. ${name} fits here: free and private.`,
  size: (bytes: number) => `One download of ${formatBytes(bytes)}.`,
} as const;

/** An endpoint whose lists are not saved yet ("Get OpenRouter's picture and video models"). */
export function getListWords(name: string, company: Company): string {
  return company === "openai" ? `Get ${name}'s picture models` : `Get ${name}'s picture and video models`;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** A day as Studio's menu names it: "17 Nov", with the year when it is not this year. */
export function studioDay(at: number, now: number = Date.now()): string {
  const day = new Date(at);
  const short = `${day.getDate()} ${MONTHS[day.getMonth()]}`;
  return day.getFullYear() === new Date(now).getFullYear() ? short : `${short} ${day.getFullYear()}`;
}

/** A day and time as Settings → Studio names it, always with the year: "17 Nov 2026 09:00". */
export function studioDateTime(at: number): string {
  const day = new Date(at);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${day.getDate()} ${MONTHS[day.getMonth()]} ${day.getFullYear()} ${two(day.getHours())}:${two(day.getMinutes())}`;
}

/** When an endpoint's model lists were saved: "OpenRouter's lists updated 17 Nov". */
export function listsUpdatedWords(name: string, fetchedAt: number | null, now: number = Date.now()): string {
  return fetchedAt === null ? `${name}'s lists: none saved yet` : `${name}'s lists updated ${studioDay(fetchedAt, now)}`;
}

/** A local model's fit word (Task B3): "Fits", "Slow here", "Fits after the chat model is
 *  unloaded", or "May not fit" (a warning, never a refusal: `LOCAL_WARNING` says why). */
export const LOCAL_FIT_WORDS: Record<LocalFit["word"], string> = {
  fits: "Fits",
  slow: "Slow here",
  afterUnload: "Fits after the chat model is unloaded",
  notHere: "May not fit",
};

/** [0.5.0 B20.2] A local model's fit in one word, beside its dot; the tip keeps the sentence. */
export const LOCAL_FIT_SHORT: Record<LocalFit["word"], string> = {
  fits: "Fits",
  slow: "Slow",
  afterUnload: "Tight",
  notHere: "May not fit",
};

/** How long a local run takes (Task B3; `eta.ts` works out the figure): "about 4 min a picture",
 *  "(first guess)" until it was measured on this computer. */
export const STUDIO_TIME = {
  about: (time: string) => `about ${time}`,
  seconds: (n: number) => `${n} s`,
  minutes: (n: number) => `${n} min`,
  hours: (n: number) => `${n} h`,
  firstGuess: "(first guess)",
  perPicture: "a picture",
  /** After the time, with the clip's length as its Length field names it ("2 s"). */
  perClip: (length: string) => `for a ${length} clip`,
  aClip: "a clip",
  /** Nothing measured here and no first guess. */
  notYet: "time shown after your first run here",
} as const;

/** A cloud model's price as the picker hints it (Task B3); amounts are `formatUsd`'s. */
export const STUDIO_PRICE = {
  perPicture: (usd: string) => `${usd} a picture`,
  fromPerPicture: (usd: string) => `from ${usd} a picture`,
  perSecond: (usd: string) => `${usd} a second`,
  rangePerSecond: (low: string, high: string) => `${low}–${high} a second`,
  /** An OpenRouter picture model whose price was not asked for yet. */
  whenPicked: "price shown when picked",
  unknown: "price unknown",
  free: "free",
} as const;

/** Studio's model picker (Task B3), as the model sheet and the side panel's price line keep
 *  it (Task U4). */
export const STUDIO_PICKER = {
  choose: "Choose a model",
  localTag: "free · private · nothing is sent",
  /** Where an endpoint's prompt goes, on its group in the model sheet. */
  goesTo: (host: string) => `Your prompt and added pictures go to ${host}.`,
  noKey: "Add a key in Settings → Endpoints",
  noLocalYet: (name: string, bytes: number) => `No local models yet. ${fitsThisComputer(name, bytes)}`,
  /** Nothing installed, and no local model of either kind known to fit this computer. */
  noLocalHere: "No local model is installed, and none is known to fit this computer; the cloud models below are the backup.",
  /** No local model of the tab's kind fits this computer, though one of the other kind does. */
  noKindHere: {
    image: "No picture model fits this computer yet; the cloud models below are the backup.",
    video: "No video model fits this computer yet; the cloud models below are the backup.",
  } satisfies Record<MediaKind, string>,
  nothingMatches: "No models match.",
  getPrice: "Get the price",
  /** An endpoint of the tab's kind whose lists are not saved yet: "OpenRouter: Get the list". */
  getList: (name: string) => `${name}: ${STUDIO_ACTIONS.getTheList}`,
} as const;

/** The model sheet (Task U4, design 10.2): the composer's model chip opens it. */
export const MODEL_SHEET = {
  title: "Choose a model",
  search: "Search models",
  /** The name of the All · On this computer · Cloud chips. */
  filters: "Show",
  all: "All",
  local: "On this computer",
  cloud: "Cloud",
  recent: "Recent",
  /** [0.5.0 B20.2] Only `priceLine` uses this for a cloud model whose price is fetched once picked. */
  priceBeforeRun: "Price shown before you run",
  canEdit: "Can change a picture",
  transparent: "Transparent background",
  notes: "About this model",
  getMore: "Get more models",
  /** The LoRAs the draft attaches to the model: "1 LoRA", "2 LoRAs". */
  loraCount: (n: number) => (n === 1 ? "1 LoRA" : `${n} LoRAs`),
  needsSetup: "Needs setting up",
} as const;

/** Studio's right panel and its fields (Task B5). */
export const STUDIO_FIELDS = {
  /** An unset field: not sent, so the company decides. */
  automatic: "Automatic (company default)",
  /** An unset field of a model on this computer. */
  automaticHere: "Automatic",
  reset: (label: string) => `Reset ${label}`,
  /** An unset seed: Studio picks one for each run. */
  random: "Random",
  /** A chip with its time here: "2 s · about 3 min". */
  withTime: (value: string, time: string) => `${value} · ${time}`,
  customSize: "Custom size",
  width: "Width",
  height: "Height",
  /** Why a custom size is not sent yet, checked as it is typed. */
  size: {
    both: "Enter a width and a height.",
    multipleOf: (n: number) => `Both sides must be multiples of ${n}.`,
    ratio: (low: string, high: string) => `The shape must be between ${low} and ${high}.`,
    longestSide: (n: number) => `The longer side can be at most ${n}.`,
    tooSmall: "This size is too small for this model.",
    tooLarge: "This size is too large for this model.",
  },
  /** Characters left in a text field. */
  charsLeft: (n: number) => `${n} left`,
  advanced: "Advanced",
  advancedChanged: (n: number) => `Advanced · ${n} changed`,
  /** Choosing a transparent background changed the file type. */
  transparentNote: (type: string) => `Transparent needs PNG or WebP, so the file type is now ${type}.`,
  putNoteAway: "Put the note away",
  /** The seed's dice (Task B6). */
  newSeed: "New seed",
  /** The seed's lock: it stays as it is for the next run. */
  keepIt: "Keep it",
  /** A field's help button, whose tooltip holds the help (Task U8). */
  about: (label: string) => `About ${label}`,
} as const;

/** The Advanced drawer (Task B6, design Wireframe 2): the chips under the prompt, Reset all, an
 *  OpenRouter picture's routing, Extra fields (JSON) and the exact request or command. */
export const STUDIO_ADVANCED = {
  resetAll: "Reset all",
  /** A changed setting's chip: "background: transparent" (`name` and `value` mid-sentence). */
  chip: (name: string, value: string) => `${name}: ${value}`,
  /** A seed's chip: "seed 81723". */
  seedChip: (name: string, value: string) => `${name} ${value}`,
  /** A switch's value in a chip. */
  on: "on",
  off: "off",
  removeChip: (chip: string) => `Remove ${chip}`,
  /** The chips row's name for a screen reader. */
  chips: "Changed settings",
  company: "Company that runs it",
  /** The company list's first choice: no routing is sent. */
  openRouterChooses: "OpenRouter chooses",
  /** A company saved in a setup that the model's answer no longer lists (its tag is still sent). */
  unlistedCompany: "A company no longer listed",
  allowAnother: "Allow another company if that one is busy",
  zdr: "Only companies that keep no data",
  /** Extra fields (JSON) with nothing set. */
  noneSet: "none set",
  editJson: "Edit JSON",
  save: "Save",
  cancel: "Cancel",
  /** The names the model's Extra field takes, as written in JSON. */
  accepts: (names: string[]) => `This model accepts: ${names.join(", ")}`,
  /** An OpenRouter picture model whose price, and with it its Extra field, was not asked for. */
  pickToSee: "Pick the model to see its extra settings.",
  notJson: "This is not valid JSON.",
  notObject: 'Write the extra fields as one JSON object, like {"moderation": "low"}.',
  notAccepted: (key: string) => `This model does not accept ${key}.`,
  /** A name the model takes as one of its own fields. */
  typed: (key: string) => `Set ${key} with its own field above.`,
  seeRequest: "See the exact request",
  seeCommand: "See the exact command",
  /** Under the exact request: "key removed · goes to openrouter.ai". */
  goesTo: (host: string) => `key removed · goes to ${host}`,
  /** The exact command's prompt, which the engine reads from a file. */
  promptFile: (prompt: string) => `Prompt (passed in prompt.txt): ${prompt}`,
  negativeFile: (text: string) => `Negative prompt (passed in negative.txt): ${text}`,
  runsHere: "Runs on this computer; nothing is sent.",
} as const;

/** My setups (Task B6): a model and all its settings saved under a name. */
export const STUDIO_SETUPS = {
  label: "My setups",
  none: "None",
  saveAs: "Save as setup…",
  name: "Setup name",
  save: "Save setup",
  cancel: "Cancel",
  /** The same limit and words as the backend's (`errors::TOO_MANY_SETUPS`). */
  tooMany: "Keep at most 50 setups.",
  noName: "Give the setup a name.",
  noModel: "Choose a model first.",
  /** The setup's model is gone, and `model` of its family is used in its place. */
  replaced: (endpoint: string, model: string) => `${endpoint} no longer offers this setup's model, so ${model} is used.`,
  gone: (endpoint: string) => `${endpoint} no longer offers this setup's model.`,
  goneHere: "This setup's model is no longer on this computer.",
  endpointGone: "This setup's endpoint was removed in Settings → Endpoints.",
} as const;

/** Under the Model field: where the chosen model runs. */
export const STUDIO_PLACE = {
  here: (device: string) => `${LOCAL_MARK.name} · ${device}`,
  cloud: (name: string) => `via ${name} · Cloud`,
} as const;

/** The strip's and input zones' file chooser. */
const CHOOSE_PICTURE = "Choose a picture";
const CHOOSE_VIDEO = "Choose a video";
const CHOOSE_AUDIO = "Choose an audio clip";

/** What a media reference added to the prompt is for, and hints for specialized inputs. */
export const INPUT_ROLE = {
  label: {
    reference: "Reference",
    startFrame: "Start frame",
    endFrame: "End frame",
    source: "Picture to change",
    mask: "Mask",
    control: "Control picture",
    refVideo: "Reference video",
    refAudio: "Reference audio",
    controlVideo: "Motion video",
    drivingAudio: "Driving audio",
  } satisfies Record<RefRole, string>,
  hint: {
    mask: "A black-and-white picture: white areas are changed, black areas are kept.",
    control: "An edge map for Canny models, a depth map for Depth models.",
    refVideo: "A short video clip whose motion, camera, or subject style guides the new shot.",
    refAudio: "A voice, soundtrack, or sound effect clip for the video to match.",
    controlVideo: "A source video whose motion or layout is remixed into a new scene.",
    drivingAudio: "Voice or music that drives lip-sync and performance in the video.",
  },
} as const;

/** Added pictures and media clips: the composer's strip, its input zones and the role chips (Task B5;
 *  the composer's own words are `STUDIO_COMPOSER`'s). */
export const STUDIO_REFS = {
  choose: CHOOSE_PICTURE,
  chooseVideo: CHOOSE_VIDEO,
  chooseAudio: CHOOSE_AUDIO,
  /** The file chooser of an input zone, named by its field: "Start frame: Choose a picture". */
  chooseFor: (label: string, media: "image" | "video" | "audio" = "image") =>
    `${label}: ${media === "video" ? CHOOSE_VIDEO : media === "audio" ? CHOOSE_AUDIO : CHOOSE_PICTURE}`,
  role: INPUT_ROLE.label,
  roleMenu: "What this reference is for",
  picture: (n: number) => `Picture ${n}`,
  video: (n: number) => `Video ${n}`,
  audio: (n: number) => `Audio ${n}`,
  /** An input zone with its file, which another replaces. */
  change: (label: string, media: "image" | "video" | "audio" = "image") =>
    `${label}: change the ${media === "video" ? "video" : media === "audio" ? "audio" : "picture"}`,
  /** A file dropped on a zone of video or audio clips that is neither. */
  notMedia: { video: "That file is not a video.", audio: "That file is not a sound file." },
  /** The most references of `role` the model takes (`null`: of any role, together). */
  takes(max: number, role: RefRole | null): string {
    const [one, many] = PICTURE_NOUNS[role ?? "reference"];
    if (max === 0) return `This model takes no ${many}.`;
    return `This model takes ${max} ${max === 1 ? one : many}.`;
  },
} as const;

/** Each company's name as Studio shows it (the backend's `errors::name`). */
export const STUDIO_COMPANY: Record<Company, string> = {
  openrouter: "OpenRouter",
  openai: "OpenAI",
  local: "This computer",
};

/** Create and what goes with it (the prompt dock of Task B7, the composer's since Task U3):
 *  the privacy line, the price or time on Create, the daily limit, and cloud as the backup. */
export const STUDIO_DOCK = {
  create: "Create",
  /** Under the prompt, judged on it as it is: the backend's own words for the same checks
   *  (`errors::invalid_sentences`, `errors::PROMPT_TOO_LONG`). */
  writePrompt: "Write a prompt first.",
  /** A prompt over its hidden bound (design 9.2: never shown as a limit), local or cloud. */
  promptTooLong: "This prompt is too long.",
  /** Create pressed while the extra settings waited for the model's price, which could not
   *  be read: the run went without them (they stay held for *Get the price*). */
  sentWithoutExtra: "Sent without the extra settings: their price couldn't be read.",
  /** A cloud run's estimate for the whole run, on Create: "~ $0.16". */
  estimate: (usd: string) => `~ ${usd}`,
  /** The privacy line under the composer, for a model on this computer. */
  here: "On this computer: your prompt and pictures stay here",
  /** After `here`, when the chat model is unloaded to make room for the run. */
  unloadChat: "the chat model will be unloaded to make room",
  /** Joins the parts of the privacy line. */
  joiner: " · ",
  /** Under Create, in amber, for a local run that takes more than 15 minutes. */
  over15: (time: string) =>
    `This will take ${time} and keep the graphics card busy. On a MacBook it will get warm.`,
  /** A local run that is very slow here, while an endpoint can make it. */
  tooSlow: "Too slow here? A cloud model makes this in minutes, for a price you see first.",
  chooseCloud: "Choose a cloud model",
  /** The same, while no saved endpoint can make the tab's kind (OpenAI makes no video). */
  addEndpoint: {
    image: "Add OpenRouter or OpenAI in Settings → Endpoints to use a cloud model instead.",
    video: "Add OpenRouter in Settings → Endpoints to use a cloud model instead.",
  } satisfies Record<MediaKind, string>,
  /** In place of Create while a cloud run would pass the daily limit (the same words as the
   *  backend's `errors::daily_limit`). */
  limitReached: (spent: string, limit: string) => `Daily limit reached: ${spent} of ${limit} spent today`,
  /** The same, for a run whose price is unknown while less than the reserve of the limit is
   *  left (the same words as the backend's `errors::unknown_price_needs_reserve`). */
  limitNeedsReserve: (reserve: string, left: string) =>
    `This model's price is unknown, so Studio needs ${reserve} of today's limit left (${left} left).`,
  raiseLimit: "Raise the limit",
  /** Under the prompt while Create waits for an OpenRouter picture model's price, which says
   *  which extra settings it takes; `failed` once that request failed. */
  holdingExtra: (failed: boolean) =>
    failed
      ? "Your extra settings wait for this model's price, which could not be got. Press Get the price to ask again."
      : "Your extra settings wait for this model's price, which says which ones it takes.",
} as const;

/** The backend's names for added pictures in its refusals (`errors::pictures`): as
 *  `PICTURE_NOUNS`, but a reference is a "reference picture". */
const NEEDED_NOUNS: Record<RefRole, readonly [string, string]> = {
  ...PICTURE_NOUNS,
  reference: ["reference picture", "reference pictures"],
};

/** Studio's composer (0.2.0 Task U3, design 10.1): the prompt, the pictures in front of it, and
 *  the toolbar with the model chip, Shape, How many, a video's Length, Settings and Create. */
export const STUDIO_COMPOSER = {
  region: (kind: MediaKind) => (kind === "video" ? "Make a video" : "Make a picture"),
  prompt: "Prompt",
  placeholder: (kind: MediaKind) => (kind === "video" ? "Describe the video you want…" : "Describe the picture you want…"),
  toolbar: "Picture settings",
  shape: "Shape",
  count: "How many",
  length: "Length",
  settings: "Settings",
  addPicture: "Add picture",
  /** A picture's Remove button, named after it: "Remove picture 1", "Remove mask". */
  remove: (name: string) => `Remove ${SETTING_WORDS.midSentence(name)}`,
  required: "required",
  maskNeedsSource: "Add the picture to change before its mask.",
  /** An input picture's empty zone: "Add the picture to change", "Add the mask". */
  addInput: (label: string) => `Add the ${SETTING_WORDS.midSentence(label)}`,
  /** Why Create waits for a required picture, in the backend's words
   *  (`errors::invalid_sentences`): "This model needs at least 1 picture to change." */
  needsPictures(role: RefRole, min: number): string {
    const [one, many] = NEEDED_NOUNS[role];
    return `This model needs at least ${min} ${min === 1 ? one : many}.`;
  },
  /** The model chip's dot, whose tooltip says where the prompt and pictures go. */
  privacy: "Where your prompt goes",
  /** A menu's trigger, named with its value: "Shape: 1:1", "How many: 2". */
  menuValue: (name: string, value: string) => `${name}: ${value}`,
  /** How many, on its trigger: "×2". */
  times: (n: string) => `×${n}`,
} as const;

/** Studio's side panel (0.2.0 Task U8, design 10.1): its title and its sections. Shape and How
 *  many are never in it: they are the composer's. */
export const STUDIO_PANEL = {
  title: "Settings",
  setups: "My setups",
  advanced: "Advanced",
  loras: "LoRAs",
  files: "Files",
} as const;

/** Studio's top bar (0.2.0 Task U3). */
export const STUDIO_TOPBAR = {
  getModels: "Get models",
} as const;

/** The confirmation before a cloud run (Task B7, design Wireframe 3). */
export const STUDIO_CONFIRM = {
  title: (kind: MediaKind, count: number) =>
    kind === "video" ? "Make this video?" : count === 1 ? "Make this picture?" : "Make these pictures?",
  /** The model and the endpoint it is sent to: "Veo 3.1 through OpenRouter". */
  through: (model: string, endpoint: string) => `${model} through ${endpoint}`,
  sound: (on: boolean) => (on ? "sound on" : "sound off"),
  count: (n: number, kind: MediaKind) =>
    kind === "video" ? (n === 1 ? "1 video" : `${n} videos`) : n === 1 ? "1 picture" : `${n} pictures`,
  /** Joins the settings: "8 s · 720p · sound on · 1 video". */
  joiner: " · ",
  estimate: "Estimated cost",
  /** Where the estimate comes from, and when the company's prices were saved. */
  priceList: (company: string, day: string | null) =>
    day ? `(${company}'s price list, ${day})` : `(${company}'s price list)`,
  /** What leaves the computer and where it goes; OpenRouter passes the job on to a company. */
  goesTo(host: string, pictures: boolean, routed: boolean): string {
    const what = pictures ? "Your prompt and added pictures go" : "Your prompt goes";
    return routed ? `${what} to ${host} and the company it sends the job to.` : `${what} to ${host}.`;
  },
  videoCharge: (company: string) =>
    `${company} charges for a video once it has started, even if you stop watching it.`,
  /** `usd` is the amount asked from while that switch is on; `null` when it is off. */
  dontAskVideos: (usd: string | null) =>
    usd === null ? "Don't ask again before every video" : `Don't ask again for videos under ${usd}`,
  cancel: "Cancel",
  makeVideo: "Make video",
} as const;

/** A run's card (Task B8, design Wireframe 3 and local addendum Wireframe L4): the settings
 *  line, the status line, what a local run waits for or how it runs, the charge line and the
 *  card's buttons. Clocks are "m:ss" ("1:12"); times in words come from `eta.ts`. */
export const STUDIO_CARD = {
  /** The run's prompt, quoted. */
  prompt: (text: string) => `"${text}"`,
  /** Joins the parts of the settings and status lines. */
  joiner: " · ",
  /** Where a local run ran, in the settings line. */
  here: "on this computer",
  count: (n: number) => `×${n}`,
  seed: (seed: string) => `seed ${seed}`,
  size: (width: string, height: string) => `${width}×${height}`,
  addedPictures: (n: number) => (n === 1 ? "1 added picture" : `${n} added pictures`),
  startFrame: "start frame",
  endFrame: "end frame",
  /** The LoRAs a local run attached: "LoRAs: pixel art ü 0.8, style 1" (each `loraUse`). */
  loras: (uses: readonly string[]) => `LoRAs: ${uses.join(", ")}`,
  loraUse: (name: string, weight: string) => `${name} ${weight}`,
  /** A LoRA whose row is gone, named by nothing else. */
  loraGone: "a removed LoRA",
  /** How long a finished local run took ("took 3 min 48 s"). */
  took: (time: string) => `took ${time}`,
  /** A run waiting for its place in the queue (from 1). */
  queued: (place: number | null) => (place === null ? "Waiting" : `Waiting · number ${place} in the queue`),
  making: "Making it",
  soFar: (clock: string) => `${clock} so far`,
  /** How long this model's videos usually take ("usually about 2 min"). */
  usually: (time: string) => `usually ${time}`,
  keepWorking: "You can keep working or close the app; it will appear here.",
  stillNotReady: "Still not ready.",
  progress: "Progress",
  cancel: "Cancel",
  stop: "Stop",
  stopWatching: "Stop watching",
  getAnyway: "Get it anyway",
  checkAgain: "Check again",
  again: "Again",
  runAgain: "Run again",
  /** Fills the prompt and every setting from the run (Task B9); never starts it. */
  reuse: "Reuse",
  editPrompt: "Edit prompt",
  details: "Details",
  /** Whether an ended cloud run was charged, as the backend recorded it. */
  notCharged: "Not charged",
  mayBeCharged: "May have been charged",
  charged: (usd: string | null) => (usd === null ? "Charged" : `Charged ${usd}`),
  /** After the charge line: the company's id for the request. */
  request: (id: string) => `request ${id}`,
  /** A local run's status line: "Picture 1 of 2 · step 3 of 4 · 0:21 so far · about 0:30 left". */
  picture: (n: number, of: number) => `Picture ${n} of ${of}`,
  pass: (n: number, of: number) => `pass ${n} of ${of}`,
  step: (n: number, of: number) => `step ${n} of ${of}`,
  stage: {
    loading: "Loading the model",
    readingPrompt: "Reading the prompt",
    drawing: "Drawing",
    decoding: "Decoding",
    saving: "Saving",
  },
  /** Before the engine says which stage it is at. */
  starting: "Starting",
  left: (clock: string) => `about ${clock} left`,
  /** What a queued local run waits for. */
  waitingFor: {
    reply: "Waiting for the graphics card: a chat reply is being written. Starts when the reply ends.",
    studioJob: "Waiting for the graphics card: another Studio job is using it. Starts when that one ends.",
    chatModelLoading: "Waiting for the chat model to finish loading.",
  },
  /** Settings → Studio's Ask, when the run does not fit beside the chat model. */
  askUnload: "This needs the graphics card's memory. Unload the chat model?",
  unload: "Unload",
  keepChat: "Keep the chat model",
  unloaded: "The chat model was unloaded to make room.",
  loadAgain: "Load it again",
  /** While *Load it again* loads the chat model (it waits while another local job holds the
   *  graphics card). */
  loadingChat: "Loading the chat model…",
  alongside: "Chat replies may be slower while this runs",
  onProcessor: "Running on the processor: slower, and chat will be slow while this runs.",
  retrying: "Ran out of graphics memory, trying again with memory saving (slower)",
  stalled: "No progress for 10 minutes",
  keepWaiting: "Keep waiting",
  /** After the engine's or a damaged part's download started from the card. */
  engineDownloading: "The Studio engine is downloading. Press Run again when it is done.",
  repairing: "The model's damaged parts are downloading again. Press Run again when it is done.",
  /** After *Download again* on a model whose files are all on this computer: checked at once. */
  repairedNow: "The model's files were checked and are whole. Press Run again.",
} as const;

/** The strip above the card stream: this session's runs of the tab, by state ("1 making ·
 *  1 waiting · 3 done · 1 stopped"); a state with none is left out. */
export const STUDIO_QUEUE = {
  making: (n: number) => `${n} making`,
  waiting: (n: number) => `${n} waiting`,
  done: (n: number) => `${n} done`,
  stopped: (n: number) => `${n} stopped`,
  failed: (n: number) => `${n} failed`,
} as const;

/** The notice in the chat for a video that finished while the chat was shown. */
export const STUDIO_NOTICE = {
  ready: "Your video is ready",
  open: "Open",
  putAway: "Put the notice away",
} as const;

/** The question before quitting while a local job works (`studio-quit-requested`). */
export const STUDIO_QUIT = {
  title: "Quit while Studio is working?",
  /** `null` when the job is not known (the window reloaded and heard nothing of it). */
  making: (kind: MediaKind | null) =>
    kind === "video"
      ? "A video is being made on this computer. Quitting stops it."
      : kind === "image"
        ? "A picture is being made on this computer. Quitting stops it."
        : "Studio is making something on this computer. Quitting stops it.",
  keepWorking: "Keep working",
  quitAndStop: "Quit and stop",
} as const;

/** The chat header while a chat model's load waits for a local Studio job. */
export const STUDIO_CHAT_WAIT = {
  waiting: "Studio is using the graphics card. The chat model loads when it finishes.",
  stop: "Stop Studio job",
} as const;

/** Studio and the chat (Task B11): *Send to chat* on a picture, and *Open in Studio* on a
 *  picture attached in a chat. */
export const STUDIO_CHAT_LINK = {
  sendToChat: "Send to chat",
  /** On a chat picture; with several in the message, which one: "Open picture 2 in Studio". */
  openInStudio: (n: number, of: number) => (of > 1 ? `Open picture ${n} in Studio` : "Open in Studio"),
  /** The name a chat picture goes to Studio under, as the backend's checks of it say it
   *  ("This picture is larger than 20 MB."). */
  pictureName: "This picture",
  /** Why a chat picture did not go into Studio's Pictures tab: the tray's own words (the model
   *  takes no more), or `noModel`. */
  notAdded: (why: string) => `Not added to Studio. ${why}`,
  noModel: "There is no picture model yet: open Studio to get one.",
} as const;

/** The card in a chat for a picture, video or voice clip the model made, when there is nothing
 *  left to show: it was deleted since, or could not be read. */
export const MEDIA_CARD = {
  pictureGone: "This picture is no longer in Studio.",
  videoGone: "This video is no longer in Studio.",
  clipGone: "This voice clip is no longer in Voice.",
  pictureUnread: "This picture could not be read from Studio.",
  videoUnread: "This video could not be read from Studio.",
  clipUnread: "This voice clip could not be read from Voice.",
} as const;

/** A result's name in Studio's gallery: "picture 2 of 4" among a run's results, "video" alone. */
function resultName(kind: MediaKind, n: number, of: number): string {
  const noun = kind === "video" ? "video" : "picture";
  return of > 1 ? `${noun} ${n} of ${of}` : noun;
}

/** The most characters of a prompt a tile's label reads out. */
const TILE_PROMPT_CHARS = 72;

/** `prompt` cut for a tile's label: on one line, at most `TILE_PROMPT_CHARS` characters (never
 *  half of one), with "…" when it was longer. A prompt may hold 32,000 characters. */
function tilePrompt(prompt: string): string {
  const line = prompt.replace(/\s+/gu, " ").trim();
  const chars = Array.from(line);
  return chars.length <= TILE_PROMPT_CHARS ? line : `${chars.slice(0, TILE_PROMPT_CHARS).join("").trimEnd()}…`;
}

/** A result's tile, on a card and in the grid (Task B9). */
export const STUDIO_TILE = {
  /** The tile itself, which opens the viewer: "Open picture 2 of 4: A lighthouse…" (the prompt
   *  cut to its start). */
  open: (kind: MediaKind, n: number, of: number, prompt: string) =>
    tilePrompt(prompt) ? `Open ${resultName(kind, n, of)}: ${tilePrompt(prompt)}` : `Open ${resultName(kind, n, of)}`,
  /** Its box in the grid, to select it with others (the prompt cut the same way). */
  select: (kind: MediaKind, n: number, of: number, prompt: string) =>
    tilePrompt(prompt) ? `Select ${resultName(kind, n, of)}: ${tilePrompt(prompt)}` : `Select ${resultName(kind, n, of)}`,
  /** Its star, on hover and focus (always shown while starred): "Star picture 2 of 4"
   *  (pressed while starred). */
  star: (kind: MediaKind, n: number, of: number) => `Star ${resultName(kind, n, of)}`,
  /** Its Delete in the grid, on hover and focus: "Delete picture 2 of 4". */
  delete: (kind: MediaKind, n: number, of: number) => `Delete ${resultName(kind, n, of)}`,
} as const;

/** The gallery's grid (Task B9): its filters beside the top bar's search and Starred, Load
 *  more, and what several selected results can do together. */
export const STUDIO_GRID = {
  kinds: "Show",
  all: "All",
  /** The date filter. */
  when: "When",
  since: {
    any: "Any time",
    today: "Today",
    week: "Last 7 days",
    month: "Last 30 days",
  },
  loadMore: "Load more",
  empty: "Nothing here yet.",
  nothingMatches: "No results match.",
  saveSome: (n: number) => `Save ${n}…`,
  clear: "Clear selection",
} as const;

/** Studio's results (0.2.0 Task U9, design 10.4): the grid's Select mode, which puts a box on
 *  every tile and a bar of actions over the selection, and the empty state without a model on
 *  this computer, with its one action. */
export const STUDIO_RESULTS = {
  select: "Select",
  selected: (n: number) => `${n} selected`,
  done: "Done",
  /** Only while nothing at all is installed on this computer. */
  noModels: "No models on this computer yet",
  /** Models are installed, but none of the tab's kind (U9 fix round 1). */
  noModelsOfKind: {
    image: "No picture models on this computer yet",
    video: "No video models on this computer yet",
  } satisfies Record<MediaKind, string>,
  getModels: "Get models",
  deleteSelected: (n: number) => `Delete ${n}`,
  /** The first-use card's button, which opens the model that fits in its detail panel:
   *  "Get FLUX.2 klein 4B". */
  getModel: (name: string) => `Get ${name}`,
  /** The bar of actions on the selection, for a screen reader. */
  selection: "Selection",
} as const;

/** Deleting results, in the viewer or several from the grid (Task B9): the file and its record
 *  go; the audit log keeps its line, and a cloud run made today still counts toward today's
 *  spending. */
export const STUDIO_DELETE = {
  title(count: number, kinds: readonly MediaKind[]): string {
    const pictures = kinds.every((k) => k === "image");
    const videos = kinds.every((k) => k === "video");
    if (count === 1) return videos ? "Delete this video?" : "Delete this picture?";
    return pictures ? `Delete ${count} pictures?` : videos ? `Delete ${count} videos?` : `Delete ${count} results?`;
  },
  removes: (count: number) =>
    count === 1 ? "The file and its record are removed from the gallery." : "The files and their records are removed from the gallery.",
  audit: "The audit log keeps a line saying a run happened (model and cost), but not your prompt.",
  /** Added after `audit` when a result of a cloud run made today (the local day the daily
   *  limit counts by) is among those deleted. */
  spending: "It still counts toward today's spending.",
  delete: "Delete",
  cancel: "Cancel",
} as const;

/** Reuse all and Reuse without seed when the run's model is no longer offered (Task B9). */
export const STUDIO_REUSE = {
  /** The model is gone, and `model` of its family is used in its place. */
  replaced: (endpoint: string, model: string) => `${endpoint} no longer offers this model, so ${model} is used.`,
  gone: (endpoint: string) => `${endpoint} no longer offers this model.`,
  goneHere: "This model is no longer on this computer.",
  endpointGone: "This run's endpoint was removed in Settings → Endpoints.",
  /** Again, or Run again, on such a run: what to do instead. */
  endpointGoneNext: "Choose a model from the model chip under the prompt, then press Create.",
} as const;

/** Animate and Edit when the tab's model cannot take the picture (Task B9): another model is
 *  offered, an installed local one first. */
export const STUDIO_OFFER = {
  animate: (model: string | null, offered: string) =>
    model ? `${model} takes no start frame. Use ${offered} instead?` : `Make the video with ${offered}?`,
  edit: (model: string | null, offered: string) =>
    model ? `${model} cannot change a picture. Use ${offered} instead?` : `Change the picture with ${offered}?`,
  noneAnimate: "No video model here takes a start frame.",
  noneEdit: "No picture model here can change a picture.",
  /** The offer's button ("use" would read as a React hook to the linter). */
  choose: (model: string) => `Use ${model}`,
} as const;

const pad2 = (n: number) => String(n).padStart(2, "0");

/** When a run was made, as the viewer says it: "17 Nov 2026 14:02". */
export function madeWords(at: number): string {
  const d = new Date(at);
  return `${d.getDate()} ${MONTHS[d.getMonth()]} ${d.getFullYear()} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

/** Studio's viewer (Task B9, design Wireframe 4 and the local addendum). */
export const STUDIO_VIEWER = {
  /** The viewer's name for a screen reader. */
  title: (kind: MediaKind) => (kind === "video" ? "Video" : "Picture"),
  position: (n: number, of: number) => `${n} / ${of}`,
  previous: "Previous",
  next: "Next",
  close: "Close",
  /** A row's name before its value: "Cost: ". */
  row: (label: string) => `${label}: `,
  prompt: "Prompt",
  copyPrompt: "Copy prompt",
  model: "Model",
  /** Where OpenRouter ran it, when known: "OpenRouter (runs at OpenAI)". */
  runsAt: (company: string, upstream: string | null) => (upstream ? `${company} (runs at ${upstream})` : company),
  size: "Size",
  settings: "Settings",
  cost: "Cost",
  made: "Made",
  file: "File",
  notes: "Notes",
  /** After the device a local run ran on. */
  on: (device: string) => `on ${device}`,
  engineBuild: (build: number) => `engine build ${build}`,
  labelled: "Labelled as AI-made in the file",
  /** A setting and its value in the settings row: "Quality low". */
  setting: (label: string, value: string) => `${label} ${value}`,
  star: "Star",
  edit: "Edit",
  animate: "Animate",
  useAsReference: "Use as reference",
  showInFolder: "Show in folder",
  delete: "Delete",
  reuseAll: "Same settings and seed",
  reuseWithoutSeed: "Same settings, new result",
  reuseHint: "Fills in the prompt box only; nothing starts until you press Create.",
  more: "More actions",
  details: "Details",
  /** Reuse filled the draft; the viewer stays open. */
  reused: "Filled in the prompt and settings. Nothing was started.",
  /** Use as reference added the picture to the tab's added pictures. */
  addedAsReference: "Added to the prompt's pictures.",
  saveAs: "Save as…",
  withSettings: "Also save the settings as a .json file",
  /** Before the path a result was saved to (shown left to right, invisible characters as
   *  codes): "Saved to /home/me/Pictures". */
  savedTo: "Saved to",
  copy: "Copy",
  copied: "Copied",
  noCopy: "Copy is not available here. Use Save as… instead.",
  /** The file types the save dialog offers: "PNG picture", "MP4 video". */
  fileType: (ext: string, kind: MediaKind) => `${ext.toUpperCase()} ${kind === "video" ? "video" : "picture"}`,
} as const;

/** The shortcut sheet's keys for Studio's viewer (Task B9). */
export const STUDIO_VIEWER_KEYS = {
  title: "In Studio's viewer",
  rows: [
    ["← →", "Previous or next result"],
    ["F", "Star or unstar"],
    ["R", "Same settings and seed (Shift R: same settings, new result)"],
    ["A", "Animate a picture"],
    ["S", "Save as…"],
    ["C", "Copy a picture"],
    ["Del", "Delete"],
    ["Space", "Play or pause a video"],
    ["Esc", "Close the viewer (never stops a Studio job)"],
  ] as const satisfies readonly (readonly [string, string])[],
} as const;

/** Settings → Studio (Task B10): the local block first, then the gallery, cloud spending and
 *  the cloud model lists. */
export const STUDIO_SETTINGS = {
  local: LOCAL_MARK.name,
  /** The picture and video models installed here and the disk they take ("14.2 GB"). */
  models: (count: number, bytes: number) =>
    count === 0 ? "Picture and video models: none yet" : `Picture and video models: ${count} (${formatBytes(bytes)})`,
  gpu: "When a local job needs the graphics card",
  gpuHelp: "When a local job fits beside the chat model, both run. When it does not:",
  gpuChoice: {
    unload: "Unload the chat model",
    ask: "Ask",
    processor: "Use the processor for local pictures",
  } satisfies Record<GpuPolicy, string>,
  reloadAfter: "Reload it after Studio",
  reloadHelp: "Loads the chat model again once, after the last local job.",
  /** Opens the note about local models, read only (Task B14). */
  whatLocalMeans: "What local models mean",
  results: "Results",
  /** What the gallery holds and where: "Studio uses 1.3 GB in ~/harnessUI/studio (312
   *  pictures, 14 videos)". Sizes are `formatBytes`'s, as every size Studio shows. */
  usage(bytes: number, folder: string, pictures: number, videos: number): string {
    const size = bytes > 0 ? formatBytes(bytes) : "0 MB";
    const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
    return `Studio uses ${size} in ${folder} (${count(pictures, "picture")}, ${count(videos, "video")})`;
  },
  openFolder: "Open folder",
  changeFolder: "Change…",
  folderChanged: "New results go to the new folder; existing ones stay where they are.",
  deleteUnfinished: "Delete stopped and failed runs",
  deleteTitle: "Delete stopped and failed runs?",
  deleteBody:
    "Every run that failed, was stopped or was refused goes from the gallery, with any files it kept. Cloud runs made today still count toward today's spending.",
  /** How many runs *Delete stopped and failed runs* deleted. */
  deleted: (n: number) =>
    n === 0 ? "There were no stopped or failed runs." : n === 1 ? "1 run was deleted." : `${n} runs were deleted.`,
  spending: "Cloud spending",
  /** Under the heading: all four are off until turned on. */
  spendingNote: "Each is off until you turn it on. Prices are always shown before a cloud run.",
  confirmVideo: "Ask before every video",
  /** Before an amount box, which takes US dollars. */
  dollar: "$",
  /** The switch that asks from an amount; its box (`confirmAtAmount`) shows while it is on. */
  confirmAt: "Ask before runs of a set amount or more",
  confirmAtAmount: "Ask before runs of this many US dollars or more",
  orMore: "or more",
  confirmAtRange: "Choose an amount from $0.25 to $100.",
  confirmUnknown: "Ask when the price is unknown",
  confirmUnknownHelp: "Some models do not say what a run costs before it is sent.",
  limit: "Daily limit",
  limitAmount: "Daily limit in US dollars",
  limitHelp:
    "A cloud run that would take today's spending past it is not sent. Runs on this computer are free and never count.",
  limitRange: "Choose an amount from $1 to $1,000.",
  lists: "Cloud model lists",
  listUpdated: (name: string, at: number) => `${name} · updated ${studioDateTime(at)}`,
  listNone: (name: string) => `${name} · no lists saved yet`,
  updateNow: "Update now",
  noEndpoint: "No endpoint makes pictures or video yet. Add OpenRouter or OpenAI in Endpoints.",
} as const;

// 0.7.0 (D9.2b): Ideogram 4's second file offered from the same repository.
export const IDEOGRAM_SECOND_FILE = {
  title: "Ideogram 4's second file",
  help: "Ideogram 4 makes pictures from two model files. The second one comes from the same place as the first.",
  download: (name: string, size: string) => `Download ${name} (${size})`,
  pick: "Pick the file on this computer",
  pickHint: "The second file's name usually says uncond.",
} as const;

// 0.7.0 (C8): painting a mask in Studio, and Extend the picture.
export const MASK_PAINTER = {
  open: "Paint the mask",
  openHint: "Paint over the part of the picture you want changed.",
  needsSource: "Add the picture to change first.",
  title: "Paint the part to change",
  brush: "Brush",
  eraser: "Eraser",
  size: "Size",
  soft: "Soft edge",
  invert: "Invert",
  clear: "Clear",
  undo: "Undo",
  cancel: "Cancel",
  done: "Done",
  foot: "White parts are changed, the rest is kept.",
  keys: (mac: boolean) => `B brush · E eraser · [ ] size · ${shortcut("Mod+Z", mac)} undo`,
  extend: "Extend the picture",
  extendTitle: "Extend the picture",
  extendHint: "Add space around the picture. The model fills it in.",
  left: "Left",
  right: "Right",
  top: "Top",
  bottom: "Bottom",
  pixels: (n: number) => `${n} px`,
  tooBig: "The picture would be too big for this model.",
  unreadable: "This picture could not be opened. Close this, then add the picture again.",
  extendFoot: "The new edges are painted in the mask, so only they change.",
} as const;

// 0.7.0 (C9): watching a picture form, and Make bigger.
export const STUDIO_FORMING = {
  setting: "Show the picture while it's made",
  settingHint: "Studio shows the picture forming every few steps. Turn it off if runs feel slower.",
  alt: "The picture so far",
} as const;

export const MAKE_BIGGER = {
  action: "Make bigger",
  twice: "2x",
  fourTimes: "4x",
  tooBig: "This picture would be too big. Try 2x.",
  tooBigAtAll: "This picture is already too big to make bigger.",
  resultName: (name: string, scale: number) => `${name} (${scale}x)`,
  runLine: (name: string, scale: number) => `Making ${name} ${scale} times bigger`,
  needsUpscaler: "Make bigger needs an upscaler, a small model that adds detail.",
  needsUpscalerHow: "Find one in Get models, or add a model file you already have.",
  findOne: "Find an upscaler",
  upscalers: "Upscalers",
  upscalerLine: (scale: number) => `Makes pictures ${scale} times bigger`,
  importIsUpscaler: "This is an upscaler. Make bigger will use it.",
  remove: "Remove",
} as const;

// 0.7.0 (C9.4): an upscaler file's label.
export const UPSCALER_LABEL = {
  file: (scale: number) => `Upscaler · makes pictures ${scale} times bigger`,
  verdict: "Upscaler",
} as const;

// 0.8.0: Studio Remix (Google Flow-style filmmaking & remix workbench).
export const STUDIO_REMIX = {
  tab: STUDIO_REMIX_TAB,
  title: "Remix",
  subtitle: "Combine characters, locations, frames, motion, and sound into cohesive multi-shot scenes.",
  defaultProjectName: "Untitled Film",
  newProject: "New project",
  projectNamePlaceholder: "Name your film or scene…",
  renameProject: "Rename project",
  deleteProject: "Delete project",
  deleteProjectBody:
    "Deletes this Remix project, its ingredient tags, and its timeline order. Your generated clips stay safe in Studio's gallery.",
  aspectRatio: "Aspect ratio",
  visualBible: "Visual bible",
  visualBibleHint: "Shared style, cast appearance, lens, and lighting notes carried across shots.",
  visualBiblePlaceholder:
    "e.g. 35mm anamorphic film grain, rainy cyber-noir Tokyo street, teal shadows and warm sodium highlights…",
  includeBible: "Apply visual bible to shots",
  planInChat: "Plan in Chat",
  exportScene: "Export scene",
  exporting: "Exporting…",
  /** A shot that ended without a result; `why` is the run's own reason, when it has one. */
  shotNotMade: (label: string, why: string | null) => `“${label}” was not made.${why ? ` ${why}` : ""}`,
  shotNotMadeNext: "Try again, or pick another model.",
  shotNotAdded: (label: string) => `“${label}” is finished, but could not be added to this project.`,
  shotNotAddedNext: "It is in Studio's gallery: add it from there.",
  exportedTo: (count: number, dir: string) =>
    `Exported ${count === 1 ? "1 clip" : `${count} clips`} and storyboard.json to ${dir}`,
  ingredients: {
    title: "Ingredients",
    subtitle: "Click to activate in your shot",
    empty: "Upload characters, locations, props, motion clips, or audio — or pick from your Studio gallery.",
    /** Files that were not added, each with why ("a.mov: That file is empty."). */
    notAdded: (files: string[]) => `Not added: ${files.join(" ")}`,
    notAddedNext: "The other files were added.",
    upload: "Upload",
    fromGallery: "From gallery",
    all: "All",
    roles: {
      character: "Character",
      location: "Location",
      prop: "Prop",
      style: "Style",
      motion: "Motion",
      audio: "Audio",
    },
    namePlaceholder: "Name this ingredient…",
    remove: "Remove ingredient",
    activeCount: (n: number) => (n === 1 ? "1 active" : `${n} active`),
  },
  modes: {
    ingredients: {
      label: "Ingredients to Video",
      short: "Ingredients",
      hint: "Direct shots using active characters, places, props, reference videos & audio",
      capability: "omniRef",
    },
    frames: {
      label: "Frames to Video",
      short: "Frames",
      hint: "Animate from a start frame — or smoothly bridge a start frame to an end frame",
      capability: "startEndFrames",
    },
    motion: {
      label: "Motion Remix",
      short: "Motion remix",
      hint: "Transfer camera movement and choreography from a reference video (VACE / H3 Omni)",
      capability: "motionRemix",
    },
    sound: {
      label: "Sound to Video",
      short: "Sound to video",
      hint: "Drive lip-sync and performance from a voice or music clip (Wan 2.2 S2V)",
      capability: "audioDriven",
    },
    image: {
      label: "Create Ingredient",
      short: "New asset",
      hint: "Generate or edit consistent characters, sets, and props for your Ingredients Bin",
      capability: "imageEdit",
    },
  },
  director: {
    camera: "Camera",
    framing: "Framing",
    sound: "Sound",
    cameras: [
      { id: "dolly-in", label: "Dolly in", prompt: "smooth slow dolly in camera move" },
      { id: "dolly-out", label: "Dolly out", prompt: "smooth dolly out revealing the scene" },
      { id: "pan-left", label: "Pan left", prompt: "steady cinematic pan left" },
      { id: "pan-right", label: "Pan right", prompt: "steady cinematic pan right" },
      { id: "tilt-up", label: "Tilt up", prompt: "slow tilt up" },
      { id: "tilt-down", label: "Tilt down", prompt: "slow tilt down" },
      { id: "orbit", label: "Orbit", prompt: "360-degree orbiting camera around the subject" },
      { id: "crane", label: "Crane up", prompt: "sweeping crane shot rising upward" },
      { id: "tracking", label: "Tracking", prompt: "dynamic tracking shot following the subject" },
      { id: "handheld", label: "Handheld", prompt: "intimate handheld documentary camera" },
      { id: "static", label: "Locked", prompt: "locked-off tripod shot" },
    ],
    framings: [
      { id: "wide", label: "Wide", prompt: "wide establishing shot" },
      { id: "medium", label: "Medium", prompt: "medium shot" },
      { id: "closeup", label: "Close-up", prompt: "tight cinematic close-up" },
      { id: "aerial", label: "Aerial", prompt: "sweeping aerial drone view" },
    ],
    sounds: [
      { id: "dialogue", label: "Dialogue", prompt: "natural synchronized spoken dialogue" },
      { id: "ambient", label: "Ambient SFX", prompt: "immersive realistic ambient environmental sound" },
      { id: "score", label: "Cinematic score", prompt: "atmospheric cinematic orchestral score" },
      { id: "foley", label: "Crisp foley", prompt: "detailed synchronized foley sound effects" },
      { id: "silent", label: "Silent", prompt: "quiet minimal soundscape" },
    ],
  },
  player: {
    emptyTitle: "Your SceneBuilder stage is ready",
    emptyBody:
      "Generate your first shot below, or pull an existing clip from your Studio gallery to start cutting your scene.",
    play: "Play scene",
    pause: "Pause scene",
    prevShot: "Previous shot",
    nextShot: "Next shot",
    captureFrame: "Capture frame",
    useAsStart: "Use as start frame",
    capturedAsIngredient: "Frame saved to Ingredients",
    capturedAsStart: "Frame set as Start Frame",
    mute: "Mute playback",
    unmute: "Unmute playback",
    /** Under why a shot cannot be shown here. */
    cannotShow: "Remove it from the scene, or put another clip in its place.",
    shotCounter: (idx: number, total: number) => `Shot ${idx} of ${total}`,
  },
  timeline: {
    title: "Timeline",
    addFromGallery: "Add clip from gallery",
    extend: "Extend",
    extendTip: "Capture last frame as Start Frame to seamlessly continue this shot",
    jumpTo: "Jump to",
    jumpToTip: "Use last frame as Start Frame and pick an End Frame to bridge to a new scene",
    remixClip: "Remix",
    remixClipTip: "Load this clip into Motion Remix to restyle or transfer its movement",
    trim: "Trim",
    moveLeft: "Move shot earlier",
    moveRight: "Move shot later",
    muteClip: "Mute clip",
    unmuteClip: "Unmute clip",
    removeClip: "Remove from scene",
    trimStart: "Start (sec)",
    trimEnd: "End (sec)",
    clearEnd: "Full length",
    shotLabel: "Shot label",
    shotNotes: "Director notes",
    empty: "No clips on the timeline yet.",
    clipCount: (n: number) => (n === 1 ? "1 shot" : `${n} shots`),
  },
  composer: {
    promptPlaceholder: "Describe the action, emotion, dialogue, and sound for this shot…",
    startFrame: "Start frame",
    endFrame: "End frame",
    motionVideo: "Motion video",
    drivingAudio: "Driving audio",
    portrait: "Portrait / Scene",
    /** Why a shot was not sent: what is in it that the model does not take, or has no room for. */
    cannotUse: (model: string, names: string[]) => `${model} cannot use ${names.join(", ")} in this shot.`,
    noRoom: (takes: string, names: string[]) => `${takes} There is no room for ${names.join(", ")}.`,
    takeOut: "Take it out of the shot, or pick another model.",
    model: "Model",
    noMatchingModel: "No model installed for this mode yet",
    getRecommended: "Get recommended model",
    autoAddTimeline: "Add finished shot to timeline",
    autoAddIngredient: "Save finished image to Ingredients",
    generate: "Generate shot",
    generating: "Generating…",
    generateAsset: "Create asset",
    startedShot: "Generating shot — it will drop onto your SceneBuilder timeline when ready.",
    startedAsset: "Creating asset — it will appear in your Ingredients Bin when ready.",
    startedShotLoose: "Generating shot — it will be in Studio's gallery when ready.",
    startedAssetLoose: "Creating asset — it will be in Studio's gallery when ready.",
  },
  addToRemix: "Add to Remix",
  addedToRemix: "Added to Remix",
  galleryPicker: {
    title: "Pick from Studio gallery",
    pictures: "Pictures",
    videos: "Videos",
    empty: "No matching items in your Studio gallery yet.",
    retry: "Try again",
    close: "Done",
  },
  // [1.1.0 V8] The project and an ingredient renamed where they stand, an ingredient's role,
  // Clear, and the visual bible's changes that are not saved.
  projectName: "Project name",
  renameIngredient: (name: string) => `Rename ${name}`,
  newNameFor: (name: string) => `New name for ${name}`,
  roleOf: (name: string, role: string) => `Role of ${name}: ${role}`,
  clearActive: "Clear",
  clearActiveHint: "Take every ingredient out of the next shot",
  mentionLeft: (old: string, now: string) => `Your prompt still says @${old}. That ingredient is now @${now}.`,
  bibleQuestion: "Save the changes to the visual bible?",
  bibleQuestionBody: (project: string) => `The visual bible of “${project}” has changes that are not saved.`,
  bibleStay: "Stay",
  bibleDiscard: "Discard changes",
  bibleSave: "Save",
  /** Added to the delete question of a project whose visual bible has changes that are not saved. */
  deleteProjectUnsaved: "The unsaved changes to its visual bible are deleted with it.",
} as const;



