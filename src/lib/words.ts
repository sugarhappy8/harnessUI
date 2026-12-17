// Plain words for the app's technical values (0.0.6 D4, D8). Nothing on screen should show
// a raw identifier such as "vulkan", "Vulkan0" or "text_model". Every phrase of the model
// loading screens lives here, so the wording stays the same wherever it appears; the test
// walks every value of the contract's enums.
import type {
  CannotRunReason,
  Company,
  FileLabel,
  GpuPolicy,
  Licence,
  LocalFit,
  MediaKind,
  NotReadReason,
  PartRole,
  PartSource,
  RecipeKind,
  RefRole,
  SdVersion,
  SearchFilter,
  Verdict as StudioVerdict,
} from "../components/studio/types";
import type { CantRunReason, ProcessorNote, VoicePair } from "../components/voice/types";
import { goodAtWords, joinWords, licenseWords } from "./abilities";
import { APP_NAME } from "./app";
import { formatBytes, formatCount, formatEta } from "./format";
import { isMacNow, shortcut } from "./shortcut";
import type {
  BackendKind,
  CantOpenWhy,
  ContextSource,
  DeviceOption,
  DownloadGroup,
  DownloadStatus,
  FileCheck,
  FitDevice,
  FitResult,
  GpuUse,
  LoadFailure,
  LoadStage,
  MeasuredSpeed,
  MemoryBar,
  ModelBusy,
  OffloadPreview,
  Parts,
  PictureSource,
  Placement,
  Reading,
  ThinkingLimit,
  UpdateStatus,
  UsageGap,
  UsageNow,
  Verdict,
} from "./types";
import type { UndoReport } from "./types";

/** Backends in plain words (D4). */
export const BACKEND_WORDS: Record<BackendKind, string> = {
  vulkan: "Graphics card (Vulkan)",
  cuda: "NVIDIA graphics card (CUDA)",
  rocm: "AMD graphics card (ROCm)",
  metal: "Apple graphics (Metal)",
  cpu: "Processor only (slower)",
};

/** Short backend names for speed comparisons and verdicts (0.6.0 D5). */
const BACKEND_SHORT: Record<BackendKind, string> = {
  vulkan: "Vulkan",
  cuda: "CUDA",
  rocm: "ROCm",
  metal: "Metal",
  cpu: "Processor",
};

/** Short display name for a backend kind ("Vulkan", "ROCm", "CUDA", "Metal", "Processor"). */
export function backendShortWords(kind: string): string {
  return (BACKEND_SHORT as Record<string, string | undefined>)[kind] ?? kind;
}

/** A backend name as the runtime reports it (`vulkan`), in plain words; null is Auto. */
export function backendWords(kind: string | null): string {
  if (kind === null) return "Automatic";
  return (BACKEND_WORDS as Record<string, string | undefined>)[kind] ?? kind;
}

/** Where a backend runs the model, for the middle of a sentence ("runs on the processor"). */
const PLACE: Record<BackendKind, string> = {
  vulkan: "the graphics card",
  cuda: "the NVIDIA graphics card",
  rocm: "the AMD graphics card",
  metal: "Apple graphics",
  cpu: "the processor",
};

function place(kind: BackendKind): string {
  return PLACE[kind] ?? "another backend";
}

function capitalise(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** "Use the graphics card" choices (D4). */
export const GPU_USE_WORDS: Record<GpuUse, string> = {
  all: "All of it",
  fit: "As much as fits",
  off: "Don't use it",
};

/** "How long it may think" choices (D4). */
export const THINKING_WORDS: Record<ThinkingLimit, string> = {
  noLimit: "Default",
  short: "Short",
  medium: "Medium",
  long: "Long",
};

/** A fit verdict as a word, never colour alone (the same words as the download list). */
export const FIT_WORDS: Record<Verdict, string> = {
  green: "Fits",
  yellow: "Fits with limits",
  red: "Too large",
};

/** Why the loaded model remembers what it does (the ready line's reason, D1). */
export const CONTEXT_SOURCE_WORDS: Record<ContextSource, string> = {
  automatic: "Automatic",
  modelSetting: "set for this model",
  defaultSetting: "default for all models",
  trainedLimit: "the most this model can",
};

/**
 * Why a load on a backend failed, short, for the middle of a sentence after the backend
 * ("because the graphics card ran out of memory"). Running out of room for the
 * conversation memory is running out of memory too.
 */
export const LOAD_FAILURE_WORDS: Record<LoadFailure["code"], string> = {
  out_of_memory: "ran out of memory",
  invalid_device: "was not found",
  missing_runtime_dll: "is missing a file it needs",
  port_in_use: "could not get the connection it needs",
  model_file_invalid: "could not load this model",
  // Never a reason to step down (it fails the same everywhere); listed so every failure has words.
  unknown_architecture: "does not know this kind of model",
  context_too_large: "ran out of memory",
  // [0.0.7 P2] Never a reason to step down; listed so every failure has words.
  image_file_invalid: "could not read the image file",
  // [0.6.0 D1.4c] Never a reason to step down; listed so every failure has words.
  speedup_file_invalid: "could not read the speed-up file",
  unknown: "stopped while loading",
};

/** What can help after a step-down for this reason: Reload, Model settings…, or nothing. */
export function stepDownAction(reason: LoadFailure): "reload" | "settings" | null {
  switch (reason.code) {
    case "invalid_device":
      return "settings";
    case "model_file_invalid":
    case "unknown_architecture":
      return null;
    default:
      return "reload";
  }
}

/** Why a step-down happened, as a clause with its subject ("the graphics card ran out of memory"). */
function stepDownCause(from: BackendKind, reason: LoadFailure): string {
  // The device was the chosen one (or the backend's own pick); "the chosen graphics card"
  // says which without its device id.
  const subject = reason.code === "invalid_device" ? "the chosen graphics card" : place(from);
  return `${subject} ${LOAD_FAILURE_WORDS[reason.code] ?? LOAD_FAILURE_WORDS.unknown}`;
}

/**
 * About how many words fit in `tokens` tokens (three quarters of a token count), rounded
 * down to a whole thousand from 1,000 words up, else to a whole hundred.
 */
export function aboutWords(tokens: number): number {
  const words = Math.floor((Math.max(0, tokens) * 3) / 4);
  return words >= 1000 ? Math.floor(words / 1000) * 1000 : Math.floor(words / 100) * 100;
}

function count(n: number): string {
  return n.toLocaleString("en-US");
}

/** A token count with words, as the rules ask: "8,192 tokens, about 6,000 words". */
export function tokensWithWords(tokens: number): string {
  return `${count(tokens)} tokens, about ${count(aboutWords(tokens))} words`;
}

/** A load stage in plain words, for the loading line ("Loading model · Reading the model file"). */
export function loadStageWords(stage: LoadStage): string {
  switch (stage.kind) {
    case "starting":
      return "Starting";
    case "readingModel":
      return "Reading the model file";
    case "readingImageReader":
      return "Loading the image reader";
    case "readingSpeedUp":
      return "Reading the speed-up file";
    case "loading":
      return "Getting ready";
    case "restarting":
      return `Restarting after a problem (${stage.attempt} of ${stage.max})`;
    case "retryingWithoutSaveMemory":
      return "Trying again without Save memory";
    case "retryingWithLessGpu":
      // After a placement chosen in Fine control, the retry is As much as fits (item 6, 3.3).
      if (stage.custom) return "Trying again with As much as fits";
      return "Trying again with part of the model on the processor";
    case "steppingDown":
      return `${capitalise(stepDownCause(stage.from, stage.reason))}, so trying ${place(stage.to)}`;
    case "retryingWithoutFastAttention":
      return "Trying again without Fast attention";
    case "retryingWithoutImageFile":
      return "Trying again without the image file";
    case "retryingWithoutSpeedUp":
      return "Trying again without the speed-up file";
  }
}

/**
 * What a load had to change to start, as a sentence that stays visible after the load
 * (`RuntimeStatus.adjustments`); null for the plain stages, which change nothing.
 */
export function adjustmentWords(stage: LoadStage): string | null {
  switch (stage.kind) {
    case "starting":
    case "readingModel":
    case "readingImageReader":
    case "readingSpeedUp":
    case "loading":
      return null;
    case "restarting":
      return "The model stopped unexpectedly and was restarted.";
    case "retryingWithoutSaveMemory":
      // On the processor only the model refusing Save memory turns it off (WP1a); on a
      // graphics card it is D2c, word for word.
      if (stage.backend === "cpu") return "Save memory doesn't work with this model, so it was turned off for this load.";
      if (stage.backend === "metal") {
        return "Save memory doesn't work with this model on Apple graphics, so it was turned off for this load.";
      }
      return "Save memory doesn't work with this graphics card, so it was turned off for this load.";
    case "retryingWithLessGpu":
      if (stage.custom) {
        // Item 6, 3.3: the placement chosen in Fine control did not fit.
        if (stage.chosenLayers !== undefined) {
          return `The ${count(stage.chosenLayers)} ${stage.chosenLayers === 1 ? "layer" : "layers"} you chose didn't fit on ${place(stage.backend)}, so As much as fits was used for this load. Choose fewer layers in Fine control.`;
        }
        return `Your Fine control choices didn't fit on ${place(stage.backend)}, so As much as fits was used for this load.`;
      }
      return `${capitalise(place(stage.backend))} ran out of memory, so part of the model runs on the processor. Replies are slower.`;
    case "steppingDown": {
      const cause = `Running on ${place(stage.to)} because ${stepDownCause(stage.from, stage.reason)}.`;
      const action = stepDownAction(stage.reason);
      if (action === "reload") return `${cause} Reload to try ${place(stage.from)} again.`;
      if (action === "settings") return `${cause} Choose another in Model settings.`;
      return cause;
    }
    case "retryingWithoutFastAttention":
      // Item 6, 3.3, as Save memory's sentence: the model on the processor, the card on a card.
      if (stage.backend === "cpu") return "Fast attention doesn't work with this model, so it was turned off for this load.";
      if (stage.backend === "metal") return "Fast attention doesn't work with Apple graphics, so it was turned off for this load.";
      return "Fast attention doesn't work with this graphics card, so it was turned off for this load.";
    case "retryingWithoutImageFile":
      return stage.memory ? IMAGE_FILE_WORDS.loadedWithoutMemory : IMAGE_FILE_WORDS.loadedWithout;
    case "retryingWithoutSpeedUp":
      return SPEEDUP_WORDS.loadedWithout;
  }
}

/** The slow states that need no number (D4 "Slow states as visible text"). */
export const SLOW_WORDS = {
  partial:
    "Part of the model runs on the processor, so replies are slower. Save memory or a smaller memory size lets more fit on the graphics card.",
  afterRestart: "The first reply after a restart takes longer while the model rereads the chat.",
} as const;

/** [0.0.7 P2] The image file a model reads pictures with (llama.cpp's projector), in plain words. */
export const IMAGE_FILE_WORDS = {
  /** The header's note after a load without it, word for word as the owner was promised. */
  loadedWithout: "Loaded without image input: the image file next to this model couldn't be read.",
  /** The same, when it was left out because there was not enough memory for it too. */
  loadedWithoutMemory: "Loaded without image input: there wasn't enough memory for the image file too.",
  /** Models → Installed, on the model's row. */
  unreadable: "The image file couldn't be read, so this model can't see images.",
  tryAgain: "Try it again",
  triedAgain: "It will be tried again the next time the model loads.",
  download: "Download the image file",
  downloadAnother: "Download another image file",
  downloadAgain: "Download the image file again",
  /** [0.5.0 B18.2] The button for a model whose repository has not been asked yet. */
  look: "Add picture reading",
  /** [0.5.0 B18.2] While it looks: in place of the button and its line. */
  looking: "Looking for picture reading…",
  /** [0.5.0 B18.2] The one line under the button: what it does. */
  lookWhy: "Looks in the model's repository for the small file that lets it read pictures.",
  noOther: "Its repository has no other image file.",
  none: "Its repository has no image file.",
  /** After the download: for the model loaded now, and for one that is not. */
  done: "Image file downloaded. Reload the model to use it.",
  doneNextLoad: "Image file downloaded. It will be used the next time the model loads.",
} as const;

/** [0.0.7 P2] An image file downloading on its model's Installed row ("Downloading the image file… 45%"). */
export function imageFileProgress(done: number, total: number): string {
  if (!(total > 0) || !Number.isFinite(done)) return "Downloading the image file…";
  const pct = Math.min(100, Math.max(0, Math.floor((done / total) * 100)));
  return `Downloading the image file… ${pct}%`;
}

/**
 * Settings → Local models → Backend downloads, when an older build of a download is on disk.
 * A download's folder carries the build, so an app update that moves the build leaves the old
 * one unused and the new one to download; the load says the same in Rust (`older_build_error`).
 */
export const PACK_OLDER = {
  /** The chosen backend's download is from before the update: it can't be used. */
  stale: "The download on this computer is from an older version of the app, so it can't be used. Download it again to use it.",
  /** The new download is there, and the old one still takes room. */
  leftover: (size: string) => `An older download from before the update still takes up ${size}.`,
  remove: "Remove the old download",
  removeLabel: (title: string) => `Remove the old ${title} download`,
} as const;

/**
 * [0.5.0 D5.1] Settings → Local models → Backend downloads: one line under the ROCm download, in
 * every state of that download. It repeats other people's reports on this card
 * (docs/research/rocm-amd-runtime.md) until the owner's own measurements are in.
 */
export const PACKS = {
  /** Under the ROCm row, never under CUDA's. */
  rocmVsVulkan: "Vulkan is usually faster for replies on this card; ROCm mostly helps long prompts and Inkling 2.",
} as const;

/**
 * "a" or "an" before `word`, by its first sound. A kind's name is whatever its maker called it
 * ("inkling2", "lfm2", "sd3"), so the rule reads it the way a person would say it: a name that
 * starts with a run of letters without a vowel is spelled out, and then the first letter's own
 * name decides ("an L-F-M 2", "an S-D 3", "a G-P-T 2").
 */
export function article(word: string): "a" | "an" {
  const w = word.trim().toLowerCase();
  // A number is said as its word: "an 8", "an 11", "an 18"; "a 1" (one starts with a "w" sound).
  if (/^[0-9]/.test(w)) return /^(8|11|18)/.test(w) ? "an" : "a";
  const letters = /^[a-z]+/.exec(w)?.[0] ?? "";
  const first = letters.charAt(0);
  if (!first) return "a";
  // No vowel among the letters it starts with ("lfm", "sd", "hy", a letter alone before a
  // digit): it is spelled out. A "y" is a vowel only inside a longer word ("hybrid").
  const hasVowel = /[aeiou]/.test(letters) || (letters.length > 2 && letters.slice(1).includes("y"));
  // A start no word has ("mmproj", "xverse", "rwkvlike"): its first letter is said alone.
  const wordStart = /^([^aeiou][aeiouy]|fl|fr|ll|rh|sc|sh|sk|sl|sm|sn|sp|sq|st|sv|sw)/.test(letters);
  if ("aeiou".includes(first)) {
    // "eu" and a "u" before one consonant and a vowel start with a "y" sound ("a eurobert",
    // "a unet"); "one" starts with a "w" sound.
    if (/^(eu|one|once)/.test(letters) || /^u[^aeiou][aeiou]/.test(letters)) return "a";
    return "an";
  }
  if (hasVowel && wordStart) return "a";
  // Said by its name: these letters' names start with a vowel sound ("ef", "aitch", "el", "em",
  // "en", "ar", "ess", "ex").
  return "fhlmnrsx".includes(first) ? "an" : "a";
}

/** A file the model runner cannot read, in the fewest words: where Download would be on its
 *  row, and in the chat header after a load of such a file. */
const CANT_BE_READ = "Can't be read";

/**
 * A model whose kind this version of the app cannot open yet: the model runner it comes with
 * (the pinned llama-server) does not know the model's architecture, and only a newer version
 * brings a newer runner. The search card, the repository page, Installed and Compare say it in
 * these words and no others: what is wrong, that it is nobody's fault, and what to do next.
 * Nothing that contradicts it is shown with it (no memory verdict, no image-file offer, no
 * button that does nothing without saying why).
 *
 * The kind's name is the file's or Hugging Face's own text: a screen puts it between `before`
 * and `after` inside its `Outside`, never inside these strings.
 */
export const CANT_OPEN = {
  /** The hint on a search card, the slot where Download would be, and the header's badge. */
  short: "Can't open yet",
  /** The box's title, and a tooltip. */
  title: "This version can't open this model yet",
  /** The box's second line: the kind goes between the halves. */
  body: {
    before: (kind: string) => `It is ${article(kind)} “`,
    after: `” model. The model runner in this version of ${APP_NAME} does not know that kind yet. Nothing is wrong with your computer.`,
  },
  /** A file that names no kind at all (an imported file, say): an update cannot help it. */
  noKind: "This file does not say what kind of model it is, so this version can't open it. Pick another file.",
  /** What to do, and what is not done meanwhile (a repository's page). */
  next: `Newer versions of ${APP_NAME} come with a newer model runner, and the model may work then. Download is switched off until then.`,
  check: "Check for updates",
  checking: "Checking for updates…",
  /** After a check found nothing newer. */
  latest: (version: string) =>
    `You have the latest version (${version}). It can't open this model yet, so check again later.`,
  /** After a check that did not work, when the automatic check is off. */
  tryAgain: "Click Check for updates to try again.",
  /** After a version is ready: its box is behind the Models window. */
  readyHint: "Close this window and use the update box.",
  /** An app that cannot update itself (a build without the updater). */
  noUpdates: "This copy can't update itself. New versions are on the project's GitHub releases page.",
  /** A picture or video model opened from Browse (Show all GGUF repositories): an update
   *  would not change it, so none is promised. The same sentences as an import's refusal. */
  picture: {
    title: "This is a picture or video model",
    body: "It can't chat. Add it in Studio → Get models.",
    short: "Not for chat",
  },
  /** A speech or sound model Voice can't run: the same, and Studio does not make those either. */
  speech: {
    title: "This is a speech or sound model",
    body: "It can't chat, and nothing in this app uses it.",
    short: "Not for chat",
  },
  /** 0.3.0: a speech model of a family Voice runs (`models::arch::speech_why`): Voice gets it,
   *  and the box, the Installed row, the chat header and the model list offer `openVoice`. */
  voice: {
    title: "This is a voice model",
    body: "Get it in Voice.",
    short: "Not for chat",
  },
  /** The button beside a voice model's words: it opens Voice's Get models. */
  openVoice: "Open Voice",
  /** A file in an early layout of a kind the engine knows (an early Inkling 2 upload): its maker
   *  uploaded it before the format was final. A newer upload of the same model may work. */
  layout: {
    title: "This file is in an early layout",
    body: "Its maker uploaded it before the format was final, so this version can't read it, and an update won't change that. Look for a newer upload of the same model.",
    short: CANT_BE_READ,
  },
  /** The chat header after a load of a file the runner could not read, whatever the cause (cut
   *  short, damaged, a layout it does not know): the page's short words. The failure's own
   *  sentence is too long for the header, and stays as the tooltip. */
  unreadable: CANT_BE_READ,
  /** Compare's "Will it fit on this computer?" for a picture, video, speech or early-layout file. */
  compareWhy: {
    picture: "Not checked. It is not a chat model.",
    speech: "Not checked. It is not a chat model.",
    voice: "Not checked. It is not a chat model.",
    layout: "Not checked. This file is in an early layout this version can't read.",
  },
  /** The chat's model picker, beside a model it will not pick: true of every cause (a kind the
   *  runner has not learned, a speech or picture model, an early layout), and no promise. The
   *  row's reason is `cantOpenReason`, the sentence every other screen says for that file. */
  picker: {
    short: "can't be used",
  },
  /** A file's row on a repository's page whose own first bytes could not be read (offline, a
   *  busy server, a file that names no kind where they are): no Download is promised, and
   *  the click reads the file before it starts anything. */
  notChecked: {
    short: "Not checked yet",
    title: "The app could not read this file yet. Download reads it first, and starts only if this version can open it.",
  },
  /** The same row while the app reads the start of its file, after the page has shown: quiet,
   *  and no promise; Download already works as on a row not checked yet. */
  checkingFile: {
    short: "Checking…",
    title: "The app is reading the start of this file. Download reads it first too, and starts only if this version can open it.",
  },
  /** The chat header, after a load that no second try can pass: the way out, in place of Try
   *  again or Load. It opens the model list. */
  chooseAnother: "Choose another model",
  /** The message box of that chat: where to go, in place of "Choose Load at the top". */
  messageBox: "This version can't use this model. Choose another model at the top.",
  /** Where the memory sentence would be: no verdict is given for a model that cannot open. */
  memory: "Memory use is worked out once this version can open the model.",
  /** Compare's "Will it fit on this computer?". */
  compareFit: "Not checked. This version can't open this model yet.",
  /** The same for a file that names no kind at all: it is not "yet", nothing says what it is. */
  compareNoKind: "Not checked. This file does not say what kind of model it is.",
  /** An installed model's row: the kind goes between the halves. */
  row: {
    before: `Can't open yet: this version of ${APP_NAME} does not know the “`,
    after: "” kind of model. A newer version may open it.",
  },
} as const;

/**
 * Why this version cannot use a model, in one sentence: the title of the box on the model's own
 * page (a repository's page, Settings for this model), so the chat header says what they say.
 * `why`: a speech or picture model, or an early layout; none for a kind the runner has not
 * learned yet.
 */
export function cantOpenReason(why: CantOpenWhy | null | undefined): string {
  return why ? CANT_OPEN[why].title : CANT_OPEN.title;
}

/**
 * What a file's row says where Download would be, when the file's own header says the chat
 * cannot open it: the short words, and the sentence behind them (the title of the box its page
 * would show), and that sentence as the row's own line under the file's name (`line`, R3-33: not
 * a tooltip only a mouse reaches). Null for a file that opens, and for one that was not read.
 */
export function refusedFileWords(
  check: FileCheck | null | undefined,
): { short: string; title: string; line: string } | null {
  if (!check || check === "opens") return null;
  const { short, title } = check === "unknownKind" ? CANT_OPEN : CANT_OPEN[check];
  return { short, title, line: `${title}.` };
}

/**
 * Whether loading the model again can work after `failure`. A file the runner could not read,
 * or whose kind it does not know, fails the same way every time: the header offers another
 * model instead of Try again. Every other failure may pass the next time (memory freed, another
 * setting, a start that crashed), and so does one whose cause is not known.
 */
export function retryCanWork(failure: LoadFailure | null | undefined): boolean {
  return failure?.code !== "model_file_invalid" && failure?.code !== "unknown_architecture";
}

/**
 * What the updater is doing or found since the app started, in one line: Settings → General →
 * Updates puts it under "Check now", and a model's page that cannot open yet puts it under
 * "Check for updates" (`retry` names that button). `null` before any check.
 */
export function updateLine(s: UpdateStatus, retry = "Click Check now to try again."): string | null {
  if (s.ready) return `Version ${s.ready.version} is ready to install.`;
  if (s.downloading) return `Downloading version ${s.downloading}…`;
  if (s.checking) return "Checking for updates…";
  // Only the automatic check tries again on its own.
  if (s.error) return `${s.error} ${s.autoCheck ? "The app tries again at the next check." : retry}`;
  if (s.available) return `Version ${s.available.version} is available.`;
  if (s.checked) return `You have the latest version (${s.currentVersion}).`;
  return null;
}

/** A search card's hint, which is a guess from Hugging Face's listing (the page checks). */
export function cantOpenCardTip(kind: string): string {
  return `From the listing: this version of ${APP_NAME} may not know this kind of model (“${kind}”). Open it to check.`;
}

/** Generation speed in words per second (three quarters of the tokens). */
export function wordsPerSecond(tokensPerSecond: number): string {
  const words = Math.round(Math.max(0, tokensPerSecond) * 0.75);
  if (words < 1) return "less than 1 word a second";
  return words === 1 ? "about 1 word a second" : `about ${count(words)} words a second`;
}

/** The slow state on a graphics card ("Loaded but slow" in 0.0.4). */
export function slowSpeedWords(tokensPerSecond: number): string {
  return `Replies are slow here (${wordsPerSecond(tokensPerSecond)}). The graphics card may be short of memory. Try a smaller memory size or a smaller model.`;
}

/**
 * The ready line in parts, for a crowded header: the whole line is `remembers` + `reason`;
 * `about` and `words` are the shorter forms, each with the number whole.
 */
export function readyLineParts(
  nCtx: number,
  source: ContextSource | null,
): { remembers: string; reason: string; about: string; words: string } {
  const words = `${count(aboutWords(nCtx))} words`;
  return {
    remembers: `Remembers about ${words}`,
    reason: source ? ` (${CONTEXT_SOURCE_WORDS[source]})` : "",
    about: `About ${words}`,
    words,
  };
}

/** The ready line (D1): "Remembers about 24,000 words (Automatic)". */
export function readyLine(nCtx: number, source: ContextSource | null): string {
  const parts = readyLineParts(nCtx, source);
  return parts.remembers + parts.reason;
}

/** What Automatic chose (D2b). */
export function automaticResult(tokens: number): string {
  return `Automatic: ${tokensWithWords(tokens)}, on this computer right now`;
}

/** Not even the shortest memory fits (D2b). */
export const TOO_LARGE_LINE =
  "Too large for this computer, even with the shortest memory. Try Save memory, As much as fits, or a smaller download.";

/** The one-time note after the update (D2 upgrade rule). */
export function upgradeNoteWords(tokens: number): string {
  return `Every model now uses the size you chose before (${tokensWithWords(tokens)}). Choose Automatic to let the app pick the largest size that fits.`;
}

/** The settings' help lines (D4, word for word). */
export const HELP = {
  context:
    "How much of the chat the model can see at once. When a chat gets longer than this, older messages are summarised automatically so it can keep going.",
  saveMemory: "Lets the model remember more in the same memory. Answers may be slightly less accurate.",
  keepInMemory:
    "Stops the computer from moving the model out of memory, so replies don't pause after a break. Other programs get less memory. Not recommended with 16 GB or less.",
  // [0.5.0 D1.1] Faster replies (n-gram speculation), the row after Keep the model in memory.
  fasterReplies:
    "Guesses the next words from text already in the chat. It can speed up rewriting a file and uses almost no extra memory. Changing it reloads the model.",
  thinking: "Longer thinking can give better answers but takes more time.",
} as const;

// [0.5.0 D1.1] Faster replies: the row's label in Settings for this model (help line: HELP.fasterReplies).
export const FASTER_REPLIES_LABEL = "Faster replies";

// [0.6.0 D1.5] Faster replies with a model's own `mtp-*.gguf` speed-up file.
export const SPEEDUP_WORDS = {
  loadedWithout: "The model loaded without its speed-up file, which could not be read.",
  installedAvailable: "This model has a speed-up file for Faster replies",
  helpWithFile:
    "Lets the model draft several words at once with its speed-up file and keep the ones it agrees with, so every reply can come sooner. Changing it reloads the model.",
  downloadSize: (size: string) =>
    `This model has a ${size} speed-up file; it is downloaded when you switch this on.`,
  memorySize: (size: string) =>
    `The speed-up file adds about ${size} to the memory this model needs.`,
  speedCompare: (withTps: number, withoutTps: number) =>
    `${capitalise(wordsPerSecond(withTps))} with Faster replies, ${wordsPerSecond(withoutTps)} without it.`,
  unreadableNotice:
    "The speed-up file did not work last time, so this model now loads without it.",
  useAgain: "Use the speed-up file again",
} as const;

// [0.6.0 D5.2b] Measured reply speed shown before loading a model (ModelPicker & Installed).
export const MODEL_SPEED = {
  onThisComputer: (tps: number) => `${capitalise(wordsPerSecond(tps))} on this computer`,
  withEngine: (tps: number, engine: string) => `${capitalise(wordsPerSecond(tps))} with ${engine}`,
  stale: "Measured before a settings change",
} as const;

/** Formats a model's measured reply speed for ModelPicker and Installed rows (0.6.0 D5.2b). */
export function measuredSpeedLine(
  speed: MeasuredSpeed | null | undefined,
): { text: string; stale: boolean } | null {
  if (!speed || speed.entries.length === 0) return null;
  if (speed.entries.length === 1) {
    const only = speed.entries[0]!;
    return { text: MODEL_SPEED.onThisComputer(only.replyTps), stale: speed.stale || only.stale };
  }
  const text = speed.entries
    .map((e) => MODEL_SPEED.withEngine(e.replyTps, backendShortWords(e.backend)))
    .join(" · ");
  return { text, stale: speed.stale };
}

// [0.6.0 D5.3b] Measuring a model across multiple graphics engines in Settings → Local models.
export const ENGINE_SPEED = {
  button: "Measure each engine",
  help: "Loads the model on each graphics engine in turn and times it. It takes a few minutes, and nothing changes unless you choose.",
  progress: (engine: string, step: number, total: number) =>
    `Measuring ${engine} (${step} of ${total})…`,
  stop: "Stop",
  repliesFaster: (engine: string, percent: number) => `Replies: ${engine} is ${percent}% faster.`,
  readingFaster: (engine: string, percent: number) =>
    `Reading long prompts: ${engine} is ${percent}% faster.`,
  close: (what: string) => `${what}: about the same on both.`,
  repliesLabel: "Replies",
  readingLabel: "Reading long prompts",
  switchToEngine: (engine: string) => `Use ${engine}`,
  keepEngine: (engine: string) => `Keep ${engine}`,
  failed: (engine: string) => `${engine} could not load this model.`,
  busy: "Finish the reply, Talk or the Studio picture first.",
  pickModel: "Model to measure",
  noModel: "Install a chat model first to measure each engine.",
  replySpeed: (tps: number) => `Replies: ${wordsPerSecond(tps)}`,
  promptSpeed: (tps: number) => `Reading long prompts: ${wordsPerSecond(tps)}`,
} as const;

/** The label of the graphics setting; Macs say "Use Apple graphics" (D4). */
export function gpuLabel(apple: boolean): string {
  return apple ? "Use Apple graphics" : "Use the graphics card";
}

export function gpuHelp(apple: boolean): string {
  return apple
    ? "Apple graphics are much faster than the processor. As much as fits puts the rest on the processor, which is slower."
    : "The graphics card is much faster than the processor. As much as fits puts the rest on the processor, which is slower.";
}

/** Whether this computer is a Mac (the label "Use Apple graphics"). Asked each time, through the
 *  app's one Mac check (src/lib/shortcut.ts). */
export function isAppleComputer(): boolean {
  return isMacNow();
}

const GIB = 1024 * 1024 * 1024;

/** A byte count that is not a finite number of zero or more reads as zero. */
function gib(bytes: number): number {
  return Number.isFinite(bytes) && bytes > 0 ? bytes / GIB : 0;
}

/**
 * A capacity (a graphics card's or the computer's memory) the way Task Manager counts it
 * (binary gigabytes, item 6 I6-10): whole from 10 GB up, else with one decimal ("16 GB",
 * "7.5 GB", "2 GB").
 */
export function capacityGb(bytes: number): string {
  const gb = gib(bytes);
  const shown = gb >= 10 ? Math.round(gb) : Math.round(gb * 10) / 10;
  return `${shown} GB`;
}

/** An amount in use or needed, with one decimal (".0" dropped) and no unit: "12.6", "12". */
export function amountNumber(bytes: number): string {
  return String(Math.round(gib(bytes) * 10) / 10);
}

/** An amount in use or needed (binary gigabytes, I6-10): "11.7 GB", "12 GB". */
export function amountGb(bytes: number): string {
  return `${amountNumber(bytes)} GB`;
}

/** A licence line's short name (0.1.0 Studio): the last word of its first part, so
 *  "stable-diffusion.cpp MIT; ggml MIT; libwebp and libwebm BSD-3-Clause" reads "MIT". The
 *  whole line goes in the tooltip. */
export function licenceWord(licenseName: string): string {
  const first = licenseName.split("; ", 1)[0] ?? "";
  return first.trim().split(/\s+/).pop() ?? "";
}

/** Where a fit estimate's free memory is, after "Needs about 4.1 GB; ". */
const FIT_HAS: Record<FitDevice, (free: string) => string> = {
  graphicsCard: (free) => `this computer has ${free} free on the graphics card.`,
  appleGraphics: (free) => `Apple graphics can use up to ${free} on this Mac.`,
  processor: (free) => `this computer has ${free} free.`,
};

/** What is short for a model that is too large, by where it would run (compare-fit-minors). */
const FIT_SHORT: Record<FitDevice, string> = {
  graphicsCard: "There is not enough memory free for it, even with part of it in the computer's memory.",
  appleGraphics: "There is not enough memory free for it on this Mac.",
  processor: "There is not enough memory free to run it on the processor.",
};

/**
 * The line after the verdict word of "Will it fit on this computer?" (Compare, the repository
 * page; compare-fit-words): what the model needs and what is free where it would run, counted
 * the way Task Manager counts memory (I6-10); on a graphics card with part of the model in the
 * computer's memory, the whole need and how it is split (compare-fit-minors). Then what the
 * verdict means: "It would run on the processor" only when it would; for a model too large,
 * what is short (on a graphics card, the computer's memory with how much is free when its
 * part does not fit there, else the whole); a shorter memory that leaves room (tokens with
 * words), part of it on the processor, or only just. It never repeats the verdict word and
 * never shows the backend's 0.0.4 sentence.
 */
export function fitLine(fit: FitResult): string {
  const device = FIT_HAS[fit.device] ? fit.device : "processor";
  const computer = device === "graphicsCard" && fit.computerBytes > 0 && amountNumber(fit.computerBytes) !== "0";
  const parts = [
    computer
      ? `Needs about ${amountGb(fit.neededBytes + fit.computerBytes)} in all: ${amountGb(fit.neededBytes)} on the graphics card, ` +
        `which has ${amountGb(fit.availableBytes)} free, and ${amountGb(fit.computerBytes)} in the computer's memory.`
      : `Needs about ${amountGb(fit.neededBytes)}; ${FIT_HAS[device](amountGb(fit.availableBytes))}`,
  ];
  if (fit.verdict === "red" && device === "graphicsCard" && fit.computerShort) {
    // The model's part in the computer's memory does not fit there, as Settings for this
    // model's second bar shows (the saved copies of a long chat never make it too large).
    parts.push(`The computer's memory has ${amountGb(fit.computerFreeBytes)} free, not enough for its part.`);
    if (fit.computerBytes <= fit.computerFreeBytes) {
      parts.push("Part of that memory is kept free for other programs.");
    }
  } else if (fit.verdict === "red") {
    parts.push(FIT_SHORT[device]);
    if (device === "processor" && fit.neededBytes <= fit.availableBytes) {
      parts.push("Part of that memory is kept free for other programs.");
    }
  } else if (device === "processor") {
    parts.push("It would run on the processor.");
  }
  const copies = copiesShownBytes(fit.copiesBytes);
  if (fit.verdict !== "green") {
    if (fit.suggestedCtx !== null && fit.suggestedCtx > 0) {
      parts.push(`It has room if it remembers up to ${tokensWithWords(fit.suggestedCtx)}.`);
    } else if (fit.verdict === "yellow" && fit.partialOffload) {
      parts.push("Part of it would run on the processor, which is slower.");
    } else if (fit.verdict === "yellow" && !(fit.copiesShort && copies > 0)) {
      parts.push("It only just fits.");
    }
  }
  if (fit.computerUnknown) {
    parts.push("The computer's memory couldn't be read.");
    if (copies > 0) parts.push(`Long chats will use up to ${amountGb(copies)} of it.`);
  } else if (fit.copiesShort && copies > 0 && fit.verdict !== "red") {
    parts.push(longChatsWords(copies));
  }
  return parts.join(" ");
}

/** A saved copies figure as shown: a finite amount above zero, else 0. */
function copiesShownBytes(bytes: number | undefined): number {
  return bytes !== undefined && Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
}

/**
 * Why a model is only yellow when not even one saved copy of a long chat fits the computer's
 * memory that is left (0.0.7): never "too large" for that.
 */
export function longChatsWords(copiesBytes: number): string {
  return `Long chats will use about ${amountGb(copiesBytes)} more of the computer's memory, which may not have that much free.`;
}

/**
 * A graphics card by its own name and memory, e.g. "AMD Radeon RX 9070 XT · 16 GB
 * (recommended)"; never the backend's device id ("Vulkan0").
 */
export function deviceLabel(device: DeviceOption): string {
  const number = /(\d+)$/.exec(device.name);
  const name = device.description.trim() || `Graphics card ${number ? Number(number[1]) + 1 : ""}`.trim();
  const memory = device.totalMib > 0 ? ` · ${capacityGb(device.totalMib * 1024 * 1024)}` : "";
  return `${name}${memory}${device.recommended ? " (recommended)" : ""}`;
}

/** "Use" on a model marked Too large (WP2). */
export const TOO_LARGE_QUESTION = "This model probably needs more memory than this computer has. Load it anyway?";

/** The D3 question, by what uses the model (word for word). */
export const BUSY_QUESTIONS = {
  reply: "A reply is being written. Stop it and restart the model?",
  otherApp: "Another app is using the model. Stop its request and restart the model?",
  pairedComputer: "One of your other computers is using the model. Stop its request and restart the model?",
  check: "A model check is running. Stop it and restart the model?",
} as const;

/** The D3 question for these counts; null when nothing uses the model. */
export function busyQuestion(busy: ModelBusy): string | null {
  if (busy.chatTurns > 0) return BUSY_QUESTIONS.reply;
  if (busy.otherApps > 0) return BUSY_QUESTIONS.otherApp;
  if ((busy.pairedComputers ?? 0) > 0) return BUSY_QUESTIONS.pairedComputer;
  if (busy.modelChecks > 0) return BUSY_QUESTIONS.check;
  return null;
}

/** A change of what is loaded that waits for the model to be free. */
export type WaitingChange = "reload" | "switch" | "unload";

/** What a change that waits is waiting for, by who uses the model. */
function waitsFor(busy: ModelBusy | null): string {
  if (busy && busy.chatTurns === 0 && busy.otherApps > 0) return "the other app's request";
  if (busy && busy.chatTurns === 0 && busy.otherApps === 0 && (busy.pairedComputers ?? 0) > 0) {
    return "the other computer's request";
  }
  if (
    busy &&
    busy.chatTurns === 0 &&
    busy.otherApps === 0 &&
    (busy.pairedComputers ?? 0) === 0 &&
    busy.modelChecks > 0
  ) {
    return "the model check";
  }
  return "the reply";
}

/** The waiting line ("Restarts when the reply ends · Cancel", D3), by change and user. */
export function waitingWords(change: WaitingChange, busy: ModelBusy | null): string {
  const verb = change === "unload" ? "Unloads" : change === "switch" ? "Changes the model" : "Restarts";
  return `${verb} when ${waitsFor(busy)} ends`;
}

/**
 * [0.3.0 F2] Why the message box is off in the chat whose model a waiting switch loads. The
 * header's waiting line above it says the same ("Changes the model when the reply ends").
 */
export function switchWaitingReason(busy: ModelBusy | null): string {
  return `The model changes when ${waitsFor(busy)} ends.`;
}

// ---- 0.0.6 item 6: Fine control, the picture ("Where the model goes") and the usage line.
// Macs get their own sentences ("Apple graphics", never "graphics card"). Every amount is in
// binary gigabytes (`capacityGb`, `amountGb`, I6-10).

/** Where the model's graphics part runs, for the middle of a sentence. */
function graphicsPlace(apple: boolean): string {
  return apple ? "Apple graphics" : "the graphics card";
}

/** "1 layer", "30 layers". */
function layersCount(n: number): string {
  return `${count(n)} ${n === 1 ? "layer" : "layers"}`;
}

/** The six Fine control settings' labels (item 6, section 3). */
export function fineLabels(apple: boolean) {
  return {
    layers: apple ? "Layers on Apple graphics" : "Layers on the graphics card",
    experts: "Expert parts on the processor",
    kv: apple ? "Conversation memory with Apple graphics" : "Conversation memory on the graphics card",
    threads: "Processor threads",
    fastAttention: "Fast attention",
    leaveFree: apple ? "Memory to leave free" : "Leave free on the graphics card",
  } as const;
}

/** The Fine control help lines, word for word; `limitBytes` is the most Apple graphics may use. */
export function fineHelp(apple: boolean, limitBytes: number | null) {
  const upTo = limitBytes !== null && limitBytes > 0 ? ` (up to ${amountGb(limitBytes)} here)` : "";
  return {
    layers: apple
      ? `The model is built from layers. Layers on Apple graphics run much faster than on the processor, as long as they fit in Apple graphics' share of memory${upTo}. The rest run on the processor.`
      : "The model is built from layers. Layers on the graphics card run much faster than on the processor, as long as they fit in its memory. The rest run on the processor.",
    // Section 3 gives no Mac version of this line; the Mac one names Apple graphics' share
    // of memory, as help lines 1, 3 and 6 do (checklist item 19).
    experts: apple
      ? "This model is a mixture of experts: it has many expert parts but uses only a few of them for each word. Keeping expert parts on the processor frees a lot of Apple graphics' share of memory and is often only a little slower. Automatic keeps them on Apple graphics with All of it, and moves them first when As much as fits needs room."
      : "This model is a mixture of experts: it has many expert parts but uses only a few of them for each word. Keeping expert parts on the processor frees a lot of graphics memory and is often only a little slower. Automatic keeps them on the graphics card with All of it, and moves them first when As much as fits needs room.",
    kv: apple
      ? `On a Mac the processor and Apple graphics share one memory. Keeping the conversation with the processor leaves Apple graphics more of its share${upTo} for layers, but replies slow down as the chat grows.`
      : "Where the model keeps the chat it is working on. On the graphics card is faster. Keeping it in computer memory leaves more room for layers on the graphics card, but replies slow down as the chat grows.",
    threads:
      "How many of the processor's threads the model may use for the parts that run on the processor. Automatic is usually fastest. Fewer keeps the computer more responsive for other work.",
    fastAttention: `A faster way for the model to look back over the chat that also uses less memory. Automatic turns it on where ${apple ? "Apple graphics supports" : "the graphics card supports"} it.`,
    leaveFree: apple
      ? "With As much as fits, this much of Apple graphics' share of memory is left free for other programs. More free memory means fewer layers on Apple graphics."
      : "With As much as fits, this much graphics memory is left free for the screen and other programs, such as games or video. More free memory means fewer layers on the graphics card.",
  } as const;
}

/** The Fine control choices' words (section 3). */
export function fineChoiceWords(apple: boolean) {
  return {
    layersAuto: apple ? "Automatic (follows Use Apple graphics)" : "Automatic (follows Use the graphics card)",
    choose: "Choose how many",
    automatic: "Automatic",
    expertsAll: "All of them",
    expertsSome: "Some",
    kvAuto: "Yes, faster (Automatic)",
    kvComputer: apple ? "No, keep it with the processor" : "No, keep it in computer memory",
    on: "On",
    off: "Off",
    onForSaveMemory: "On (Save memory needs it)",
    leaveFreeAuto: "Automatic (1 GB)",
    reset: "Reset fine control",
  } as const;
}

/** The number beside the layers slider: "30 of 41 layers". */
export function layersOfWords(n: number, units: number): string {
  return `${count(n)} of ${layersCount(units)}`;
}

/** The number beside the expert parts slider: "the first 20 of 48 layers". */
export function expertLayersWords(k: number, of: number): string {
  return `the first ${count(k)} of ${layersCount(of)}`;
}

/** The number beside the threads slider: "8 of 16 threads". */
export function threadsOfWords(t: number, of: number): string {
  return `${count(t)} of ${count(of)} ${of === 1 ? "thread" : "threads"}`;
}

/** Leave free choices in MiB, as shown ("0.5 GB"). */
export function leaveFreeWords(mib: number): string {
  return `${Math.round((mib / 1024) * 10) / 10} GB`;
}

/** The notes under Fine control's settings (visible text; the setting is greyed out). */
export function fineNotes(apple: boolean) {
  return {
    gpuOff: `Not used while ${gpuLabel(apple)} is Don't use it.`,
    leaveFreeAll: "Only used with As much as fits.",
    leaveFreeCustom: "Not used while you choose the layers or expert parts yourself.",
    expertsNoLayers: `Not used while no layers are on ${graphicsPlace(apple)}.`,
    noGraphics: apple ? "Not used without Apple graphics." : "Not used without a graphics card.",
  } as const;
}

/** Under "Expert parts on the processor" when only `n` of `units` layers are on the card. */
export function expertsAfterLayersNote(n: number, units: number): string {
  const first = Math.max(0, units - n);
  const lead = first === 1 ? "The first layer already runs" : `The first ${count(first)} layers already run`;
  return `${lead} on the processor. Only expert parts of later layers free graphics memory.`;
}

/** The closed section's summary: "Fine control · 30 of 41 layers on the graphics card · changed". */
export function fineSummary(picture: OffloadPreview | null, apple: boolean, changed: boolean): string {
  const parts = ["Fine control"];
  if (picture) {
    if (processorOnly(picture)) parts.push("On the processor only");
    else if (picture.units !== null) {
      const n = Math.min(picture.layersOnGraphics, picture.units);
      parts.push(
        n >= picture.units
          ? `All ${layersCount(picture.units)} on ${graphicsPlace(apple)}`
          : `${picture.layersAbout ? "About " : ""}${layersOfWords(n, picture.units)} on ${graphicsPlace(apple)}`,
      );
    }
  }
  if (changed) parts.push("changed");
  return parts.join(" · ");
}

/** The plain graphics setting's extra option with a custom placement (6.3). */
export function customPlacementWords(layers: number | null, units: number | null): string {
  if (layers === null) return "Custom: expert parts on the processor (set in Fine control)";
  return units !== null
    ? `Custom: ${layersOfWords(layers, units)} (set in Fine control)`
    : `Custom: ${layersCount(layers)} (set in Fine control)`;
}

export const CUSTOM_PLACEMENT_HELP = "Fine control sets where the model goes. Choose another option here to go back to it.";

/** Whether the picture puts nothing on the graphics card. */
function processorOnly(p: OffloadPreview): boolean {
  return p.layersOnGraphics <= 0 || (!p.unified && p.graphics === null);
}

/** What the picture says about the layers (6.2), or null when the file's layers are unknown. */
export function pictureLayerWords(p: OffloadPreview, apple: boolean): string | null {
  const where = graphicsPlace(apple);
  if (processorOnly(p)) return "On the processor only.";
  if (p.units === null) return null;
  const n = Math.min(p.layersOnGraphics, p.units);
  const experts = p.expertLayersOnProcessor ?? 0;
  const all = n >= p.units;
  let text = all
    ? `All ${layersCount(p.units)} on ${where}.`
    : p.layersAbout
      ? `About ${layersOfWords(n, p.units)} on ${where}. The rest run on the processor.`
      : `${layersOfWords(n, p.units)} on ${where}, ${count(p.units - n)} on the processor.`;
  if (experts > 0) text += ` Expert parts of ${p.layersAbout ? "about " : ""}${layersCount(experts)} stay on the processor.`;
  if (p.layersAbout && (experts > 0 || !all)) {
    text += experts > 0 ? " The exact split is decided when the model loads." : " The exact number is decided when the model loads.";
  }
  return text;
}

/**
 * The picture's source line (6.2). While exact figures are being worked out the estimate
 * stays shown with "Working out exact figures…".
 */
export function pictureSourceWords(source: PictureSource, opts: { measuring: boolean; fineOpen: boolean }): string {
  if (source.kind === "measured") return "Worked out for these settings.";
  if (opts.measuring) return "Working out exact figures…";
  // With Fine control open, a quick estimate is the measurement's own answer: the exact
  // figures could not be worked out (the model file changed since, for example).
  const why = source.why === "quick" && opts.fineOpen ? "failed" : source.why;
  switch (why) {
    case "quick":
      return "Rough estimate from the model file. Open Fine control to work out exact figures.";
    case "failed":
      return "Rough estimate from the model file. Exact figures couldn't be worked out for this file.";
    case "timedOut":
      return "Rough estimate from the model file. Working them out took too long.";
    case "noTool":
      return source.backend === "rocm"
        ? "Rough estimate from the model file. The AMD graphics card (ROCm) download can't work out exact figures."
        : "Rough estimate from the model file. Exact figures can't be worked out with this download.";
    case "notReadable":
      return "Rough estimate. The model file's details couldn't be read.";
  }
}

/** The caption under the picture (I6-10, open question 3 A). */
export function pictureCaption(mac: boolean): string {
  return `Memory is counted the way ${mac ? "Activity Monitor" : "Task Manager"} counts it, so it can differ from the download size.`;
}

/** The sum of a bar's parts. */
export function partsTotal(p: Parts): number {
  return [p.model, p.context, p.compute, p.imageReader].reduce((a, b) => a + (Number.isFinite(b) && b > 0 ? b : 0), 0);
}

/** What is left of a bar's free memory once the model is loaded (never below zero). */
export function freeAfterLoading(bar: MemoryBar): number {
  return Math.max(0, bar.freeBytes - partsTotal(bar.need));
}

/**
 * A bar's title: "Graphics card · AMD Radeon RX 9070 XT · 16 GB", "Computer memory · 32 GB";
 * without a size when the computer's memory could not be read (`unknown`).
 */
export function barTitle(bar: MemoryBar, kind: "graphics" | "computer" | "shared", unknown = false): string {
  if (kind === "shared") {
    return unknown ? "Memory · shared by the processor and Apple graphics" : `Memory · shared by the processor and Apple graphics · ${capacityGb(bar.totalBytes)}`;
  }
  if (kind === "computer") return unknown ? "Computer memory" : `Computer memory · ${capacityGb(bar.totalBytes)}`;
  const name = bar.name.trim();
  return name ? `Graphics card · ${name} · ${capacityGb(bar.totalBytes)}` : `Graphics card · ${capacityGb(bar.totalBytes)}`;
}

/** One part of a bar's legend. */
export type LegendPart = "model" | "context" | "compute" | "imageReader" | "other" | "copies" | "free";

/**
 * A bar's legend, part by part, in words and numbers (never colour alone). The saved copies
 * of a long chat (computer memory, 0.0.7) are their own item, after other programs: they
 * build up during a chat, so "Free after loading" does not count them.
 */
export function barLegend(bar: MemoryBar, unknown = false): { part: LegendPart; words: string; bytes: number }[] {
  const items: { part: LegendPart; words: string; bytes: number }[] = [
    { part: "model", words: "Model", bytes: bar.need.model },
    { part: "context", words: "Conversation memory", bytes: bar.need.context },
    { part: "compute", words: "Working space", bytes: bar.need.compute },
  ];
  if (bar.need.imageReader > 0) items.push({ part: "imageReader", words: "Image reader", bytes: bar.need.imageReader });
  // The computer's memory could not be read: what other programs use and what is left are
  // not known either.
  if (!unknown) items.push({ part: "other", words: "Other programs", bytes: bar.otherBytes });
  const copies = copiesShownBytes(bar.copiesBytes);
  if (copies > 0) items.push({ part: "copies", words: "Saved copies of long chats", bytes: copies });
  if (unknown) return items;
  const free = freeAfterLoading(bar);
  // When the model needs more than is free, nothing is left; the needs line says by how much.
  if (free > 0 || partsTotal(bar.need) <= bar.freeBytes) items.push({ part: "free", words: "Free after loading", bytes: free });
  return items;
}

/** One legend item: "Model 9.9 GB"; the saved copies "Saved copies of long chats (up to 2.5 GB)". */
export function legendWords(item: { part?: LegendPart; words: string; bytes: number }): string {
  if (item.part === "copies") return `${item.words} (up to ${amountGb(item.bytes)})`;
  return `${item.words} ${amountGb(item.bytes)}`;
}

/**
 * "Needs about 11.7 GB of the 15 GB free now." (or "… free once the loaded model is unloaded.");
 * with the computer's memory unknown, the need and that it couldn't be read.
 */
export function needsWords(bar: MemoryBar, unknown = false): string {
  if (unknown) return `Needs about ${amountGb(partsTotal(bar.need))}. The computer's memory couldn't be read.`;
  const when = bar.freeAfterUnload ? "free once the loaded model is unloaded" : "free now";
  return `Needs about ${amountGb(partsTotal(bar.need))} of the ${amountGb(bar.freeBytes)} ${when}.`;
}

/** Apple's marker on the single bar. */
export function appleLimitWords(limitBytes: number): string {
  return `Apple graphics can use up to ${amountGb(limitBytes)}`;
}

/**
 * The one warning line of the panel (4.1, 6.2), from the latest answer for the choices on
 * screen; null when it fits. `too_large` (WP2's line) comes before this and is not here.
 */
export function pictureWarning(p: OffloadPreview, opts: { apple: boolean; saveMemory: boolean }): string | null {
  const memory = opts.apple ? "Apple graphics' share of memory" : "the graphics card's memory";
  const save = opts.saveMemory ? "" : ", or turn on Save memory";
  switch (p.fits) {
    case "fits":
    case "partial":
      // Yellow only because not even one saved copy of a long chat fits what is left.
      return p.copiesShort && copiesShownBytes(p.computer.copiesBytes) > 0
        ? longChatsWords(copiesShownBytes(p.computer.copiesBytes))
        : null;
    case "tight":
      return `It only just fits. Programs that use ${graphicsPlace(opts.apple)}, such as games or video, may stop it from loading.`;
    case "wontFitGraphics": {
      const bar = p.graphics ?? p.computer;
      const free =
        p.graphics === null && p.graphicsLimitBytes !== null ? Math.min(bar.freeBytes, p.graphicsLimitBytes) : bar.freeBytes;
      const needs = `it needs about ${amountGb(partsTotal(bar.need))} and ${amountGb(free)} is free`;
      const advice = p.custom
        ? `Choose fewer layers or keep expert parts on the processor in Fine control${save}.`
        : `Choose As much as fits${save}.`;
      return `This probably won't fit in ${memory}: ${needs}. ${advice}`;
    }
    case "wontFitAtAll": {
      const bars = p.graphics ? [p.graphics, p.computer] : [p.computer];
      const need = bars.reduce((a, b) => a + partsTotal(b.need), 0);
      const free = bars.reduce((a, b) => a + Math.max(0, b.freeBytes), 0);
      return `This probably needs more memory than this computer has free: about ${amountGb(need)}, with ${amountGb(free)} free. Choose less to remember, or a smaller download.`;
    }
  }
}

/** "Load anyway" for an answer that probably won't fit on the graphics card (6.2). */
export function wontFitQuestion(apple: boolean): string {
  return `This probably won't fit in ${apple ? "Apple graphics' share of memory" : "the graphics card's memory"}. If it doesn't, the model won't load, or part of it moves to the processor, which is slower.`;
}

/** "Where the model went" after the load (6.1), from the ready line's memory report. */
export function placementWords(p: Placement, apple: boolean): string {
  const where = graphicsPlace(apple);
  if (p.graphics === null || p.layersOnGraphics === 0) return "On the processor only.";
  if (p.layersOnGraphics === null) {
    // Only amounts known. Part of it is on the processor after As much as fits, or with
    // expert parts chosen in Fine control; All of it puts every layer on the card.
    const rest = p.layersAbout || p.custom ? ", the rest on the processor" : "";
    return `About ${amountGb(p.graphics.use.model)} of the model is on ${where}${rest}.`;
  }
  const n = p.layersOnGraphics;
  let text: string;
  if (p.units === null) text = `${layersCount(n)} on ${where}, the rest on the processor.`;
  else if (n >= p.units) text = `All ${layersCount(p.units)} on ${where}.`;
  else if (p.layersAbout) text = `About ${layersOfWords(n, p.units)} on ${where}, the rest on the processor.`;
  else text = `${layersOfWords(n, p.units)} on ${where}, ${count(p.units - n)} on the processor.`;
  const experts = p.expertLayersOnProcessor ?? 0;
  if (experts > 0) text += ` Expert parts of ${p.layersAbout ? "about " : ""}${layersCount(experts)} are on the processor.`;
  return text;
}

/** "The model uses 11.7 GB: 9.9 GB for itself, 1.2 GB conversation memory, 0.6 GB working space". */
export function modelUsesWords(use: Parts): string {
  const parts = [
    `${amountGb(use.model)} for itself`,
    `${amountGb(use.context)} conversation memory`,
    `${amountGb(use.compute)} working space`,
  ];
  if (use.imageReader > 0) parts.push(`${amountGb(use.imageReader)} image reader`);
  return `The model uses ${amountGb(partsTotal(use))}: ${parts.join(", ")}`;
}

/** Why a usage figure is missing, as the visible text on its row (6.1). */
export function usageGapWords(gap: UsageGap, what: "graphicsBusy" | "graphicsMemory" | "processor" | "memory", apple: boolean): string {
  switch (gap) {
    case "systemGivesNone":
      if (what === "graphicsBusy") {
        return apple ? "This Mac doesn't tell apps how busy Apple graphics is." : "This computer doesn't tell apps how busy its graphics card is.";
      }
      if (what === "graphicsMemory") {
        return apple
          ? "This Mac doesn't tell apps how much memory Apple graphics uses."
          : "This computer doesn't tell apps how much of its graphics memory is in use.";
      }
      if (what === "processor") return `This ${apple ? "Mac" : "computer"} doesn't tell apps how busy its processor is.`;
      return `This ${apple ? "Mac" : "computer"} doesn't tell apps how much of its memory is in use.`;
    case "notReadHere":
      return what === "graphicsBusy" || what === "graphicsMemory"
        ? `${APP_NAME} can't read this graphics card on this system yet.`
        : `${APP_NAME} can't read this on this system yet.`;
    case "noGraphicsCard":
      return "No graphics card was found.";
    case "readFailed":
      return "Couldn't read this just now.";
  }
}

/** A busy percentage as shown: "63%", "…" on the first sample, "–" when missing. */
export function percentWords(r: Reading<number>): string {
  if (r.kind === "measuring") return "…";
  if (r.kind === "notAvailable" || !Number.isFinite(r.value)) return "–";
  return `${Math.min(100, Math.max(0, Math.round(r.value)))}%`;
}

/** An amount in use as shown, without its unit: "12.6", "…", "–". */
function amountReading(r: Reading<number>): string {
  if (r.kind === "measuring") return "…";
  if (r.kind === "notAvailable") return "–";
  return amountNumber(r.value);
}

/** The usage line's forms, widest first (6.1). */
export type UsageForm = "wide" | "medium" | "small";

/** One reading of "x of y GB" in the wide ("12.6 of 16 GB") or medium ("12.6/16 GB") form. */
function ofWords(used: string, totalBytes: number | null, form: "wide" | "medium"): string {
  if (totalBytes === null || !(totalBytes > 0)) return used === "–" || used === "…" ? used : `${used} GB`;
  return form === "wide" ? `${used} of ${capacityGb(totalBytes)}` : `${used}/${capacityGb(totalBytes)}`;
}

/**
 * The usage line in one of its forms: "Graphics card 63% · 12.6 of 16 GB · Processor 12% ·
 * Memory 16.8 of 32 GB" (wide), "… 12.6/16 GB …" (medium), "Graphics card 63% · Processor
 * 12% · Memory 53%" (small). A Mac says "Apple graphics" and leaves graphics memory to the
 * menu (it is part of Memory). No graphics card: the graphics part is left out.
 */
export function usageLine(now: UsageNow, form: UsageForm): string {
  const parts: string[] = [];
  const g = now.graphics;
  const name = now.unified ? "Apple graphics" : "Graphics card";
  if (g.kind === "value") {
    let text = `${name} ${percentWords(g.value.busyPercent)}`;
    if (!now.unified && form !== "small") {
      text += ` · ${ofWords(amountReading(g.value.memoryUsedBytes), g.value.memoryTotalBytes, form)}`;
    }
    parts.push(text);
  } else if (g.kind === "measuring") parts.push(`${name} …`);
  else if (g.why !== "noGraphicsCard") parts.push(`${name} –`);
  parts.push(`Processor ${percentWords(now.processorPercent)}`);
  parts.push(`Memory ${memoryShort(now.memory, form)}`);
  return parts.join(" · ");
}

function memoryShort(m: UsageNow["memory"], form: UsageForm): string {
  if (m.kind === "measuring") return "…";
  if (m.kind === "notAvailable") return "–";
  if (form === "small") return memoryPercent(m.value);
  return ofWords(amountNumber(m.value.usedBytes), m.value.totalBytes, form);
}

function memoryPercent(v: { usedBytes: number; totalBytes: number }): string {
  if (!(v.totalBytes > 0) || !Number.isFinite(v.usedBytes)) return "–";
  return `${Math.min(100, Math.max(0, Math.round((v.usedBytes / v.totalBytes) * 100)))}%`;
}

/** The narrowest form: a number per icon, with the words for its label. */
export function usageIcons(now: UsageNow): { kind: "graphics" | "processor" | "memory"; value: string; label: string }[] {
  const out: { kind: "graphics" | "processor" | "memory"; value: string; label: string }[] = [];
  const name = now.unified ? "Apple graphics" : "Graphics card";
  const said = (what: string, value: string, verb: string) =>
    value === "…" ? `${what}: measuring` : value === "–" ? `${what}: not available` : `${what} ${value} ${verb}`;
  const g = now.graphics;
  if (g.kind !== "notAvailable" || g.why !== "noGraphicsCard") {
    const value = g.kind === "value" ? percentWords(g.value.busyPercent) : g.kind === "measuring" ? "…" : "–";
    out.push({ kind: "graphics", value, label: said(name, value, "busy") });
  }
  const cpu = percentWords(now.processorPercent);
  out.push({ kind: "processor", value: cpu, label: said("Processor", cpu, "busy") });
  const m = now.memory;
  const mem = m.kind === "value" ? memoryPercent(m.value) : m.kind === "measuring" ? "…" : "–";
  out.push({ kind: "memory", value: mem, label: said("Memory", mem, "in use") });
  return out;
}

/** The usage menu's fixed lines (6.1). */
export const USAGE_MENU = {
  title: "This computer right now",
  privacy: "Read on this computer only while you can see it. Nothing is sent anywhere.",
} as const;

// ---- Studio (0.1.0) -----------------------------------------------------------------------

/** Studio's place in the app: the sidebar button and the shortcut sheet. */
export const STUDIO_NAV = {
  name: "Studio",
  /** [0.5.0 B20.3] The tab's tooltip, with its key as this computer writes it: "Studio (Ctrl+G)",
   *  or "Studio (⌘G)" on a Mac. */
  titleFor: (mac: boolean) => `Studio (${shortcut("Mod+G", mac)})`,
} as const;

/** The sidebar's section tabs: Chat, Studio and Voice, switched like tabs. Studio's and Voice's
 *  names and shortcuts are STUDIO_NAV and VOICE_NAV. */
export const SECTION_TABS = {
  label: "Sections",
  chat: "Chat",
  chatTitle: "Chat (open the chat you were in)",
} as const;

/** [0.5.0 B20.3] The sidebar's other tooltips and the search box's hint, each with its key as this
 *  computer writes it ("New chat (Ctrl+N)", "New chat (⌘N)" on a Mac). */
export const SIDEBAR_WORDS = {
  newChat: (mac: boolean) => `New chat (${shortcut("Mod+N", mac)})`,
  models: (mac: boolean) => `Models (${shortcut("Mod+M", mac)})`,
  settings: (mac: boolean) => `Settings (${shortcut("Mod+,", mac)})`,
  /** [0.5.0 A6] The search box's placeholder, with the number of chats when it is known: "Search
   *  734 chats (Ctrl+K)", "Search 734 chats (⌘K)" on a Mac, "Search 1,234 chats (Ctrl+K)". */
  search: (total: number | null, mac: boolean) =>
    total === null
      ? `Search chats (${shortcut("Mod+K", mac)})`
      : `Search ${count(total)} ${total === 1 ? "chat" : "chats"} (${shortcut("Mod+K", mac)})`,
  /** [0.5.0 A6] The row at the end of a full chat list: it loads 200 older chats. */
  showOlder: "Show older chats",
} as const;

// 0.6.5 (E2.1, E2.5): the delete question in the chat list.
export const DELETE_CHAT = {
  title: "Delete this chat?",
  /** What goes: messages, attached files and pictures. */
  body: "Its messages, attached files and pictures are removed from this computer. This cannot be undone.",
  /** What the audit log keeps after E2.2 removes the chat's details. */
  audit:
    "The audit log keeps only that a tool was used, its decision and when — never what the tool was given or returned.",
  /** Shown only when upgrade copies exist on disk (`appInfo.upgradeCopies`). */
  copies: "Copies made before an app update may still hold this chat until newer copies replace them.",
  cancel: "Cancel",
  confirm: "Delete chat",
  deleting: "Deleting…",
} as const;

// 0.6.5 (E2.5): Settings → Audit log redacted rows after a chat is deleted.
export const AUDIT_REDACTED = {
  label: "Removed when the chat was deleted",
  tooltip:
    "When a chat is deleted, its tool arguments, previews, notes and result summaries are removed from the audit log. Only the time, tool name and decision are kept.",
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

/** What an added picture is, as the note after a model switch names it: one, then several. */
const PICTURE_NOUNS: Record<RefRole, readonly [string, string]> = {
  reference: ["added picture", "added pictures"],
  startFrame: ["start frame", "start frames"],
  endFrame: ["end frame", "end frames"],
  source: ["picture to change", "pictures to change"],
  mask: ["mask", "masks"],
  control: ["control picture", "control pictures"],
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

/** Studio's top bar and its menu (Task B2; the prompt box's words are `STUDIO_COMPOSER`'s). */
export const STUDIO_BAR = {
  /** The button beside Studio's name that shows or hides the chat list (Ctrl/⌘ B too). */
  chatList: "Show or hide the chat list",
  tabs: "Pictures or video",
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

/** The mark for a model that runs on this computer. */
export const LOCAL_MARK = {
  name: "On this computer",
  title: "Your prompt and pictures stay on this computer.",
} as const;

/** Where a cloud run's prompt goes ("Cloud: your prompt and added pictures go to openrouter.ai"). */
export function cloudGoesTo(host: string): string {
  return `Cloud: your prompt and added pictures go to ${host}`;
}

/** The chip for a cloud model, naming its endpoint's host when known: "Cloud · openrouter.ai". */
export function cloudChipWords(host: string): string {
  return host ? `Cloud · ${host}` : "Cloud";
}

/** What a screen reader hears after a place chip's words (`PlaceMark`): its tooltip, so the
 *  chip reads "Cloud: Your prompt and added pictures go to openrouter.ai.". */
export function placeMarkSpoken(title: string): string {
  return `: ${title}`;
}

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

/** What a picture added to the prompt is for, and what the two files that need explaining
 *  are (Task S12): the role menu and the picture zones of Phase U's screens. */
export const INPUT_ROLE = {
  label: {
    reference: "Reference",
    startFrame: "Start frame",
    endFrame: "End frame",
    source: "Picture to change",
    mask: "Mask",
    control: "Control picture",
  } satisfies Record<RefRole, string>,
  hint: {
    mask: "A black-and-white picture: white areas are changed, black areas are kept.",
    control: "An edge map for Canny models, a depth map for Depth models.",
  },
} as const;

/** Added pictures: the composer's strip, its input zones and the role chips (Task B5; the
 *  composer's own words are `STUDIO_COMPOSER`'s). */
export const STUDIO_REFS = {
  choose: CHOOSE_PICTURE,
  /** The file chooser of an input zone, named by its field: "Start frame: Choose a picture". */
  chooseFor: (label: string) => `${label}: ${CHOOSE_PICTURE}`,
  role: INPUT_ROLE.label,
  roleMenu: "What this picture is for",
  picture: (n: number) => `Picture ${n}`,
  /** An input zone with its picture, which another replaces. */
  change: (label: string) => `${label}: change the picture`,
  /** The most pictures of `role` the model takes (`null`: of any role, together). */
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

/** The chat's message box (Task B11): its list of attached files, and the limits it keeps to
 *  (the backend's `MAX_IMAGES`, for pictures and for other files). */
export const COMPOSER_WORDS = {
  attachments: "Attachments",
  /** A drop, a paste or *Send to chat* that went past the limit. */
  tooManyPictures: (max: number) => `${max} pictures at most in one message. The rest were not added.`,
  /** [0.3.0 F3] The same for files that are not pictures (PDFs, text files). */
  tooManyFiles: (max: number) => `${max} files at most in one message. The rest were not added.`,
  /** [0.3.0 F3] Under the attached pictures, and why Send is off: the chat's local model was
   *  loaded without its picture file, and the app refuses a message with a picture then. */
  cantReadPictures: "This model can't read pictures",
  /** [0.4.0 A3] Send pressed while the model loads: the line above the box, and its button. */
  queued: "Your message will send when the model is ready.",
  queuedCancel: "Don't send",
  /** The model did not become ready: the message stayed in the box. */
  queueDropped: "The model didn't load, so your message was not sent. It is still in the box.",
  queuedSendTitle: "Send when the model is ready",
  /** [0.5.0 B4.1] Word drawn beside the paperclip in a wide box. */
  attachWord: "Attach",
  /** [0.5.0 B4.3] First part of the hint line under the box. */
  sendHint: "Enter to send · Shift+Enter for a new line",
} as const;

/** [0.5.0 B4.2] First-use tip above the Dictate button saying what Dictate and Talk do. */
export const COMPOSER_TIP = {
  label: "What Dictate and Talk do",
  dictate: "Dictate turns your speech into text you can edit before sending.",
  talk: "Talk is a spoken conversation: you speak, the model answers aloud.",
  ok: "Got it",
} as const;

/**
 * [0.3.0 F3] The chat's notice, with Continue, when the app kept the person's message but
 * could not start the reply to it (the error line under it says why): the message shows in
 * the chat, and Continue asks for the reply to it again without sending anything more.
 */
export const NO_REPLY_WORDS = {
  message: "Your message was saved, but the reply did not start.",
  nextStep: "Choose Continue to ask for the reply again.",
} as const;

/** [WW2] The chat's own words that are not the message box's. */
export const CHAT_WORDS = {
  /** [R2-17] The message box after the chat's own model failed to load: the failure's own next
   *  step (`nextStep`), else what the header offers for it. */
  loadFailed: (nextStep: string) => `The model didn't load. ${nextStep}`,
  /** The header offers Try again: a new load may work (out of memory, a port in use). */
  loadAgain: "Choose Try again at the top.",
  /** The header offers another model: a new load fails the same way (an unreadable file, a kind
   *  of model this runner has not learned). */
  loadAnother: "Choose another model at the top.",
  /** [R2-18] Said politely, outside the reply being written (which holds back what it says),
   *  while this chat's reply waits for the person's answer on its cards. [WW4] It names what
   *  waits by its card's own title ("Run a command"), the newest card's when several wait. */
  approvalsWaiting: (n: number, title: string) => {
    const what = `“${title.trim().replace(/\.$/, "")}”`;
    return n === 1
      ? `The reply is waiting for your approval: ${what}. The question is at the end of the chat.`
      : `The reply is waiting for ${n} approvals. The newest is ${what}. The questions are at the end of the chat.`;
  },
  /** [R2-23] Read before each message's text, for a screen reader: who wrote it. [0.5.0 A5] Each
   *  is a level-2 heading, so the heading keys of a screen reader jump from message to message. */
  you: "You",
  app: APP_NAME,
  /** [0.5.0 A5] The hidden status line, said once, politely, when this chat's own reply ends: how
   *  it ended, by the newest reply's own status and error. Opening another chat says nothing. */
  statusFinished: "Reply finished.",
  statusStopped: "Reply stopped.",
  statusCutOff: "Reply cut off.",
  statusError: (message: string) => `Error: ${message}`,
  /** [R2-21] The names of the blocks that scroll, which the keyboard can reach and scroll. */
  code: "Code",
  /** [WW4] A code block's name with its fence's language, as its head line shows it ("Code,
   *  rust"); "Code" alone for a fence that names none. */
  codeIn: (language: string | null) => (language ? `Code, ${language}` : "Code"),
  table: "Table",
  /** An approval card's action as the app will run it. */
  action: "The action in full",
  /** [WW5 Q-1] The button at the start of the chat's top bar while the chat list is folded: its
   *  name and tooltip, with the shortcut that does the same (written as the sidebar's are).
   *  [0.5.0 B20.3] A function of the computer: "Show chats (Ctrl+B)", "Show chats (⌘B)" on a Mac. */
  showChatsFor: (mac: boolean) => `Show chats (${shortcut("Mod+B", mac)})`,
  /** [0.5.0 B21.1] Added to the Show chats tooltip and aria-description when showing the list
   *  closes the open Panel to make room. */
  closesPanel: "The Panel closes to make room.",
  showChatsClosesPanel: (mac: boolean) => `Show chats (${shortcut("Mod+B", mac)}). The Panel closes to make room.`,
  /** [0.5.0 B3] Above the message box when the chat's model is not loaded. */
  modelGate: {
    group: "Model for this chat",
    /** [0.5.0 B3] The card's sentence: which model this chat uses. */
    uses: (name: string) => `This chat uses ${name}.`,
    /** [0.5.0 B3] The card's main button: loads the chat's own model. */
    loadIt: "Load it",
    loadHint: (name: string) =>
      `Loads ${name} for this chat. The model that is loaded now is unloaded to make room.`,
    /** [0.5.0 B3] The tooltip of Load it when no other model is loaded or loading. */
    loadHintFree: (name: string) => `Loads ${name} for this chat.`,
    /** [0.5.0 B3] The card's link: switch this chat to the model that is loaded. */
    useInstead: (name: string) => `Use ${name} instead`,
    continueHint: (name: string) => `Switches this chat to ${name} from now on. Nothing is loaded.`,
    /** [0.6.0 B6] Shown in the card after Load it is pressed while the model loads. */
    loadingTitle: (name: string) => `Loading ${name}`,
    loadingPct: (pct: number) => `${pct}%`,
  },
  /** [0.6.0 B6] One short line beside the dots saying what the model is doing, and time left under the box. */
  wait: {
    loading: "Loading the model",
    left: (s: number) => {
      if (s < 60) return `About ${s} seconds left`;
      const m = Math.round(s / 60);
      return m === 1 ? "About 1 minute left" : `About ${m} minutes left`;
    },
    reading: "Reading your message",
    toolOne: "Reading what the tool found",
    toolMany: (n: number) => `Reading the results of ${n} tools`,
    thinking: "Thinking",
  },
  /** [0.5.0 B3] The box's placeholder while the card above it shows: the card says which model
   *  and has Load it. */
  loadToContinue: "Load a model to continue.",
  /** [0.4.0 A3] The visible word on the Regenerate button. */
  regenerate: "Regenerate",
  /** [0.5.0 A3.2] The visible word on the Continue button under the newest reply that was cut off
   *  part-way (and on the chat's own step-limit notice): it asks the model for the rest. */
  continue: "Continue",
  /** [0.4.0 A3] What the memory errors offer besides Model settings. */
  tooLong: {
    summarise: "Summarise and continue in a new chat",
    summarising: "Summarising…",
    summariseHint:
      "Writes a summary of this chat and starts a new chat with it, your pinned instructions and the task.",
    newChat: "Start a new chat",
    editPins: "Edit pinned instructions",
    chooseTools: "Choose tools",
  },
  /** [0.4.0 A3] The first line of a chat made by "Summarise and continue in a new chat" (the
   *  title is the old chat's, hidden characters shown). The app stores the same sentence for the
   *  chat's search (`carry_over.rs`, tested word for word). */
  carriedNote: (title: string) =>
    `This chat carries on from “${title}”. The earlier messages were summarised.`,
} as const;

/** [0.5.0 A7] The line above the message box while a model's server has turned down the tools of
 *  the connected servers (the app remembers it until it quits, so each reply does not ask again),
 *  and its button, which makes the next reply ask with them once more. */
export const TOOLS_REFUSED = {
  line: "This model's server turned down the tools from your connected servers, so they are off for this model until you quit or try again.",
  again: "Try tools again",
} as const;

/** [0.4.0 A2] The kinds of tool a card has an icon for. The first 15 are exactly the `group`
 *  values of src-tauri/src/tool_catalog.rs; a tool from an MCP server is "mcp". */
export type ToolKind =
  | "files"
  | "terminal"
  | "git"
  | "skills"
  | "subagents"
  | "coding_apps"
  | "toolfinder"
  | "browser"
  | "computer"
  | "outputs"
  | "artifacts"
  | "search"
  | "library"
  | "task"
  | "reverse"
  | "mcp"
  | "other";

/** [0.4.0 A2] A built-in tool's name on its card, in one imperative form ("Run a command", as
 *  the approval cards' titles are), with its kind. src/lib/toolNames.test.ts keeps this in step
 *  with the app's tool catalog: a tool added there needs a name here. */
export const TOOL_NAMES: Readonly<Record<string, { kind: ToolKind; name: string }>> = {
  list_dir: { kind: "files", name: "List a folder" },
  read_file: { kind: "files", name: "Read a file" },
  search_files: { kind: "files", name: "Search in files" },
  write_file: { kind: "files", name: "Write a file" },
  edit_file: { kind: "files", name: "Edit a file" },
  delete_file: { kind: "files", name: "Delete a file" },
  make_folder: { kind: "files", name: "Make a folder" },
  move_path: { kind: "files", name: "Move or rename" },
  delete_folder: { kind: "files", name: "Delete a folder" },
  run_command: { kind: "terminal", name: "Run a command" },
  git_status: { kind: "git", name: "Check git status" },
  git_diff: { kind: "git", name: "Compare git changes" },
  git_log: { kind: "git", name: "Read git history" },
  git_commit: { kind: "git", name: "Make a git commit" },
  git_clone: { kind: "git", name: "Clone a git repository" },
  git_pull: { kind: "git", name: "Pull git changes" },
  git_push: { kind: "git", name: "Push git changes" },
  load_skill: { kind: "skills", name: "Load a skill" },
  read_skill_file: { kind: "skills", name: "Read a skill's file" },
  run_subagent: { kind: "subagents", name: "Hand a task to a helper" },
  ask_claude_code: { kind: "coding_apps", name: "Ask Claude Code" },
  ask_codex: { kind: "coding_apps", name: "Ask Codex" },
  find_tools: { kind: "toolfinder", name: "Look for a tool" },
  call_tool: { kind: "toolfinder", name: "Use a tool" },
  browser_navigate: { kind: "browser", name: "Open a web page" },
  browser_snapshot: { kind: "browser", name: "Look at the page" },
  browser_find: { kind: "browser", name: "Find on the page" },
  browser_read_text: { kind: "browser", name: "Read the page's text" },
  browser_click: { kind: "browser", name: "Click on the page" },
  browser_type: { kind: "browser", name: "Type on the page" },
  browser_fill_form: { kind: "browser", name: "Fill in a form" },
  browser_press_key: { kind: "browser", name: "Press a key on the page" },
  browser_screenshot: { kind: "browser", name: "Take a picture of the page" },
  browser_back: { kind: "browser", name: "Go back a page" },
  browser_capture_site: { kind: "browser", name: "Save a copy of a site" },
  computer_screenshot: { kind: "computer", name: "Take a screenshot" },
  computer_click: { kind: "computer", name: "Click on the screen" },
  computer_move: { kind: "computer", name: "Move the pointer" },
  computer_drag: { kind: "computer", name: "Drag on the screen" },
  computer_scroll: { kind: "computer", name: "Scroll the screen" },
  computer_type: { kind: "computer", name: "Type on the keyboard" },
  computer_key: { kind: "computer", name: "Press a key" },
  read_output: { kind: "outputs", name: "Read saved output" },
  create_artifact: { kind: "artifacts", name: "Create an artifact" },
  update_artifact: { kind: "artifacts", name: "Update an artifact" },
  read_artifact: { kind: "artifacts", name: "Read an artifact" },
  list_artifacts: { kind: "artifacts", name: "List the artifacts" },
  web_search: { kind: "search", name: "Search the web" },
  read_source: { kind: "search", name: "Read a search result" },
  search_library: { kind: "library", name: "Search your library" },
  read_passage: { kind: "library", name: "Read more of a passage" },
  update_task: { kind: "task", name: "Update the task" },
  open_binary: { kind: "reverse", name: "Open a program file" },
  close_binary: { kind: "reverse", name: "Close the program file" },
  binary_session: { kind: "reverse", name: "Check the open program file" },
  binary_overview: { kind: "reverse", name: "Get an overview of the program file" },
  list_procedures: { kind: "reverse", name: "List the functions" },
  search_procedures: { kind: "reverse", name: "Search the functions" },
  procedure_pseudo_code: { kind: "reverse", name: "Read a function as code" },
  procedure_assembly: { kind: "reverse", name: "Read a function's machine code" },
  procedure_info: { kind: "reverse", name: "Look up a function" },
  procedure_callers: { kind: "reverse", name: "Find what calls a function" },
  procedure_callees: { kind: "reverse", name: "Find what a function calls" },
  procedure_references: { kind: "reverse", name: "Find uses of a function" },
  list_strings: { kind: "reverse", name: "List the text strings" },
  search_strings: { kind: "reverse", name: "Search the text strings" },
  list_names: { kind: "reverse", name: "List the names" },
  list_segments: { kind: "reverse", name: "List the sections" },
  xrefs: { kind: "reverse", name: "Find cross-references" },
  find_xrefs_to_name: { kind: "reverse", name: "Find uses of a name" },
  get_call_graph: { kind: "reverse", name: "Map the calls" },
  analyze_function: { kind: "reverse", name: "Analyse a function" },
  batch_decompile: { kind: "reverse", name: "Read several functions as code" },
  trace_call_path: { kind: "reverse", name: "Trace a call path" },
  trace_feature: { kind: "reverse", name: "Trace a feature" },
  inspect_analysis_view: { kind: "reverse", name: "Look at an analysis view" },
  inspect_pe_imports: { kind: "reverse", name: "Inspect a program's imports" },
  inspect_pe_resources: { kind: "reverse", name: "Inspect a program's resources" },
  inspect_pe_certificates: { kind: "reverse", name: "Inspect a program's certificates" },
  inspect_native_exports: { kind: "reverse", name: "Inspect a program's exports" },
  inspect_binary_hardening: { kind: "reverse", name: "Check a program's protections" },
  inspect_go_binary: { kind: "reverse", name: "Inspect a Go program" },
  inspect_rust_binary: { kind: "reverse", name: "Inspect a Rust program" },
  inspect_managed_artifact: { kind: "reverse", name: "Inspect a .NET or Java file" },
  inspect_managed_members: { kind: "reverse", name: "List what is in a .NET or Java file" },
  inspect_python_pyc: { kind: "reverse", name: "Inspect compiled Python" },
  inspect_desktop_application: { kind: "reverse", name: "Inspect a desktop app" },
  inspect_electron_fuses: { kind: "reverse", name: "Check an Electron app's switches" },
  analyze_javascript_application: { kind: "reverse", name: "Analyse a JavaScript app" },
};

/**
 * [0.4.0 A2] How a tool call's card names itself. A built-in tool has its plain name and kind;
 * a tool from an MCP server has the server's own title when it gave one; anything else keeps the
 * raw name, as the card always showed it. The names are the model's text: own entries only.
 */
export function toolLook(name: string, title?: string): { kind: ToolKind; name: string } {
  if (Object.hasOwn(TOOL_NAMES, name)) {
    const known = TOOL_NAMES[name];
    if (known) return known;
  }
  if (title !== undefined && title !== "") return { kind: "mcp", name: title };
  return { kind: name.includes("__") ? "mcp" : "other", name };
}

/** The most characters of a failure's reason the closed card shows. */
const FAILURE_REASON_CHARS = 160;

/** [0.4.0 A2] The words on a tool card that are not its name. */
export const TOOL_CARD = {
  /** Above the raw name, in the opened card. */
  rawName: "Tool name",
  /**
   * Why a call failed, in one line for the closed card: the first line of its result that says
   * something (an empty line and the app's "[Shortened: ...]" line do not). A command that
   * stopped with an exit code says so, with the last line it printed. `null` when there is
   * nothing to say.
   */
  failureReason(text: string): string | null {
    const lines = text
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l !== "" && !l.startsWith("[Shortened:"));
    const first = lines[0];
    if (first === undefined) return null;
    const exit = /^Exit code (\d+)/u.exec(first);
    let reason = first;
    if (exit) {
      const last = lines.length > 1 ? lines[lines.length - 1] : undefined;
      reason = `Stopped with exit code ${exit[1]}${last ? `: ${last}` : ""}`;
    }
    reason = reason.replace(/\s+/gu, " ");
    return reason.length > FAILURE_REASON_CHARS ? `${reason.slice(0, FAILURE_REASON_CHARS - 1).trimEnd()}…` : reason;
  },
  /** The reply's speed, as the tooltip of the small gauge under it. */
  speedTip: (tokensPerSecond: number) =>
    `Speed: ${wordsPerSecond(tokensPerSecond)} (${tokensPerSecond.toFixed(1)} tokens/s)`,
} as const;

/** [0.4.0 A2] The approval card's two answers that last for the chat, each with a line under it
 *  saying what it covers and for how long. The lines are not inside the buttons. */
export const APPROVAL_CHOICES = {
  tool: {
    label: "Allow this tool in this chat",
    help: "It won't ask again for the same kind of action here. This lasts until you close the app.",
  },
  everything: {
    label: "Allow everything in this chat",
    help: "Turns on Allow all for this chat. It still asks before deleting files, sending things in your name and other risky actions.",
  },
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

/** [0.5.0 B20.3] The shortcut sheet's group headings (the fifth, In Studio's viewer, is
 *  STUDIO_VIEWER_KEYS.title) and the rows the sheet gained: what Enter does in Studio's box,
 *  what Ctrl or ⌘ with Enter does in Voice's, and what Esc does in Talk. The keys themselves are
 *  written by shortcutKeys() (src/lib/shortcut.ts), so no word here holds one. */
export const SHORTCUT_WORDS = {
  groups: { anywhere: "Anywhere", chat: "Chat", studio: "Studio", voice: "Voice and Talk" },
  studioCreate: "Create a picture or video",
  voiceClip: "Make the clip",
  talkEnd: "End Talk",
} as const;

// 0.5.0 (E1.2): Settings → General → Text size, and the zoom keys in the Shortcuts dialog. E1.1
// wrote `keys`, the words of the sheet's three rows; E1.2 adds the Settings words to this block.
// The sheet writes the keys themselves with shortcutKeys() (src/lib/shortcut.ts), so none of
// these holds one.
export const TEXT_SIZE = {
  label: "Text size",
  choice: (pct: number) => `${pct}%`,
  keys: {
    bigger: "Make text bigger",
    smaller: "Make text smaller",
    normal: "Normal text size",
  },
} as const;

/** [0.5.0 B13.1, 0.6.5 B13.4] Group headings and pin labels in the sidebar chat list. */
export const CHAT_GROUP_WORDS = {
  pinned: "Pinned",
  pin: (title: string) => `Pin ${title}`,
  unpin: (title: string) => `Unpin ${title}`,
  pinnedLabel: "Pinned",
  earlierThisMonth: "Earlier this month",
  month: (name: string, year?: number) => (year !== undefined ? `${name} ${year}` : name),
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

/** What a model licence allows for what you make, as its badge says it (Task B13): green,
 *  amber with its condition ("$5M" from the revenue limit, `revenueLimit`), or red. */
export const LICENCE_BADGE = {
  yes: "Free for any use, including commercial",
  underRevenue: (limit: string | null) =>
    limit === null ? "Commercial use only under a revenue limit" : `Commercial use only under ${limit} revenue`,
  registration: "Commercial use only after registering with the publisher",
  withUseRules: "Commercial use allowed, with use rules",
  unclear: "Check the licence",
  no: "Non-commercial",
} as const satisfies Record<Licence["commercial"], string | ((limit: string | null) => string)>;

/** Commercial-use wording for a licence with excluded regions. */
export const REGIONAL_USE = "Commercial use in permitted regions";

/** A yearly revenue limit as a licence badge says it: "$5M", "$2.5M", "$500K". */
export function revenueLimit(usd: number): string {
  const units: readonly (readonly [number, string])[] = [
    [1e9, "B"],
    [1e6, "M"],
    [1e3, "K"],
  ];
  for (const [size, unit] of units) if (usd >= size) return `$${Math.round((usd / size) * 10) / 10}${unit}`;
  return `$${usd}`;
}

/** Get models' cards (Task B13; the view's own words are `GET_MODELS`, Task U5, and the detail
 *  panel's `MODEL_DETAIL`, Task U6): a model's time, its download and its deletion, and the
 *  footer's notice. */
export const LOCAL_MODELS = {
  download: "Download",
  /** A time line without an estimate (nothing measured here, no first guess). */
  noTime: STUDIO_TIME.notYet.charAt(0).toUpperCase() + STUDIO_TIME.notYet.slice(1),
  /** The bar of a model's download on its card, while it runs. */
  downloading: (name: string) => `Downloading ${name}`,
  /** After *Repair*: what happens now. */
  repairing: "Its files are being checked; anything missing or damaged downloads again, with its progress here.",
  /** After *Repair* on a model whose files are all on this computer: nothing downloads. */
  repairedNow: "Its files were checked: they are all on this computer and whole.",
  deleteTitle: (name: string) => `Delete ${name}?`,
  deleteBody:
    "Its files are removed from this computer, except parts another model still uses. Pictures and videos you made stay in the gallery.",
  /** A model that uses a file of the person's own where it is (*Use it where it is*, or a file
   *  chosen from this computer): Studio never deletes that file. */
  deleteBodyOwn:
    "Studio forgets this model and removes the files it downloaded or copied, except parts another model still uses. Your own file stays where it is. Pictures and videos you made stay in the gallery.",
  /** A model copied in with *Add a model file*: Studio's copy goes, the file it came from stays. */
  deleteBodyCopy:
    "Studio's copy of its file and the files it downloaded are removed, except parts another model still uses. The file you added it from stays where it is. Pictures and videos you made stay in the gallery.",
  cancel: "Cancel",
  showInFolder: "Show in folder",
  notice: "Local models run only on this computer; no company checks prompts or results.",
  whatThatMeans: "What that means",
} as const;

/** A model version's name as people know it (Task S6), never the engine's word for it. */
export const VERSION_NAME: Record<SdVersion, string> = {
  sd1: "SD 1.5",
  "sd1-inpaint": "SD 1.5 Inpainting",
  "sd1-pix2pix": "InstructPix2Pix",
  "sd1-tiny-unet": "SD 1.5 Tiny",
  sd2: "SD 2.1",
  "sd2-inpaint": "SD 2 Inpainting",
  "sd2-tiny-unet": "SD 2 Tiny",
  "sdxs-512-ds": "SDXS-512",
  "sdxs-09": "SDXS-09",
  sdxl: "SDXL",
  "sdxl-inpaint": "SDXL Inpainting",
  "sdxl-pix2pix": "CosXL Edit",
  "sdxl-vega": "Segmind Vega",
  "sdxl-ssd1b": "Segmind SSD-1B",
  svd: "Stable Video Diffusion",
  sd3: "SD 3.5",
  flux: "FLUX.1",
  "flux-fill": "FLUX.1 Fill",
  "flux-controls": "FLUX.1 Canny or Depth",
  "flex-2": "Flex.2",
  "chroma-radiance": "Chroma Radiance",
  wan2: "Wan 2.1",
  "wan2.2-i2v": "Wan 2.2 Image-to-Video",
  "wan2.2-ti2v": "Wan 2.2 5B",
  "wan2.2-s2v": "Wan 2.2 Speech-to-Video",
  "lingbot-video": "LingBot-Video",
  "qwen-image": "Qwen-Image",
  "qwen-image-layered": "Qwen-Image Layered",
  "qwen-image-2.1": "Qwen-Image 2.1",
  "hunyuan-video": "HunyuanVideo 1.5",
  anima: "Anima",
  flux2: "FLUX.2",
  "flux2-klein": "FLUX.2 klein",
  ltxav: "LTX-2.3",
  "minimax-h3": "MiniMax H3",
  "hidream-o1": "HiDream-O1",
  "z-image": "Z-Image",
  "boogu-image": "Boogu Image",
  "ovis-image": "Ovis-Image",
  "ernie-image": "ERNIE-Image",
  lens: "Lens",
  minit2i: "MiniT2I",
  longcat: "LongCat-Image",
  pid: "PiD",
  ideogram4: "Ideogram 4",
  "sefi-image": "SeFi-Image",
  krea2: "Krea 2",
  "mage-flow": "MageFlow",
  "sensenova-u1.5": "SenseNova U1.5",
  "llada-image": "LLaDA-Image",
  pixart: "PixArt",
  "ming-image": "Ming-Image",
  "z-image-l2p": "Z-Image L2P",
  iris: "Iris",
  flux3: "FLUX.3",
  "moss-image": "MOSS-Image",
  fibo2: "FIBO 2",
  chroma: "Chroma",
  "p-h3-image": "P-H3 Image",
  "minimax-h3-image": "MiniMax H3 Image",
  "nucleus-image": "Nucleus Image",
  "ideogram4.6": "Ideogram 4.6",
};

/** The model type of the recipes whose type is not their version's name. */
export const RECIPE_TYPE_NAME: Record<string, string> = {
  "wan22-t2v": "Wan 2.2",
  "wan22-i2v": "Wan 2.2",
  "flux1-kontext": "FLUX.1 Kontext",
  "qwen-image-edit": "Qwen-Image Edit",
  "qwen-image-edit-2509": "Qwen-Image Edit",
  "qwen-image-edit-2511": "Qwen-Image Edit",
  "ltx25-dev": "LTX-2.5",
};

/** A model's type in words: its recipe's own type where it has one, else its version's name
 *  ("Wan 2.2" for the A14B recipe, though the engine reads it as Wan 2.1). A version this
 *  build has no name for (a newer backend's) reads "Unknown". */
export function typeName(version: SdVersion, recipe: string | null): string {
  return (recipe === null ? undefined : RECIPE_TYPE_NAME[recipe]) ?? VERSION_NAME[version] ?? "Unknown";
}

/** What a model makes, as a file's label says it ("SDXL picture model"). */
export const KIND_WORD: Record<RecipeKind, string> = {
  picture: "picture",
  pictureEdit: "picture edit",
  video: "video",
};

/** What a file does in a model's set-up, as its plan lists it (design 7.4). */
export const SLOT_LABEL: Record<PartRole, string> = {
  model: "Model",
  diffusion: "Diffusion model",
  "high-noise-diffusion": "Diffusion model (high-noise part)",
  "uncond-diffusion": "Diffusion model (unconditional)",
  "clip-l": "Text encoder (CLIP-L)",
  "clip-g": "Text encoder (CLIP-G)",
  t5xxl: "Text encoder (T5-XXL)",
  llm: "Text encoder (language model)",
  "llm-vision": "Picture encoder (language model)",
  "clip-vision": "Picture encoder (CLIP vision)",
  tokenizer: "Tokenizer",
  vae: "Decoder (VAE)",
  tae: "Tiny decoder (TAE)",
  "audio-vae": "Sound decoder",
  "audio-encoder": "Sound encoder",
  "embeddings-connectors": "Embeddings connectors",
};

/** A model's parameters as a label says them: "14B", "2.6B", "860M". */
export function parameterWords(parameters: number): string {
  if (parameters >= 1e9) {
    const billions = parameters / 1e9;
    return `${billions >= 10 ? Math.round(billions) : Math.round(billions * 10) / 10}B`;
  }
  if (parameters >= 1e6) return `${Math.round(parameters / 1e6)}M`;
  return String(parameters);
}

/** Why Studio can't run a file, as one sentence; `ext` names a pickle file's extension. */
const CANNOT_RUN_WORDS: Record<CannotRunReason, (ext: string) => string> = {
  lumina2: () => "This is a Lumina 2 model, which the Studio engine can't run",
  ltxVideo09: () => "This is an LTX-Video 0.9 model, which the Studio engine can't run",
  hunyuanVideo1: () => "This is a HunyuanVideo 1 model, which the Studio engine can't run",
  svd: () => "This is a Stable Video Diffusion model, which the Studio engine can't run",
  unknownWeights: () => "The Studio engine doesn't recognise this model",
  sharded: () => "This model is split into several files, which Studio can't put back together",
  pickle: (ext) => `Studio can't read ${ext} files`,
  noSha: () => "Hugging Face publishes no checksum for this file, so Studio can't check it",
  adapter: () => "This is an add-on file (such as a ControlNet or an IP-Adapter), which Studio doesn't use",
  needsControlFrames: () => "This model needs control video frames, which Studio can't give it",
  needsAudio: () => "This model needs a sound file, which Studio can't give it",
  upscaler: () => "This is an upscaler, not a picture or video model",
  folderModel: () => "This model comes as a folder of parts, which the Studio engine can't load",
  notThisEngine: () => "The Studio engine can't run this kind of model",
  ltx2: () => "This is an LTX-2 model, which the Studio engine can't run",
  // Weights packed for another program: the engine reads none of them, so the file is never
  // "Works in Studio", whatever model its names say it is.
  bnb4: () => "This file is packed in a 4-bit format made for another program (bitsandbytes), which the Studio engine can't read",
  bnb8: () => "This file is packed in an 8-bit format made for another program (bitsandbytes), which the Studio engine can't read",
  torchao: () => "This file is packed in a format made for another program (torchao), which the Studio engine can't read",
  nvfp4: () => "This file is packed in a 4-bit format made for another program (NVFP4), which the Studio engine can't read",
};

/** Why a file of a repository was not read, as one sentence. */
const NOT_READ_WORDS: Record<NotReadReason, string> = {
  needsToken: "Add a Hugging Face token in Settings to read this file",
  needsTerms: "Accept the model's terms on Hugging Face first",
  budget: "Not read: Studio reads 24 files per repository",
  failed: "Couldn't read this file",
};

/** What a file of a repository is, as its row says it (design 7.3). */
export const FILE_LABEL = {
  /** "Works in Studio · SDXL picture model", "Works in Studio · Wan 2.2 video model, 14B,
   *  high-noise part" (`parameters` 0 says no size). */
  works(type: string, kind: RecipeKind, part: "high" | "low" | null, parameters: number): string {
    const details = [parameters > 0 ? parameterWords(parameters) : null, part === null ? null : `${part}-noise part`];
    const more = details.filter((d) => d !== null).map((d) => `, ${d}`);
    return `Works in Studio · ${type} ${KIND_WORD[kind] ?? KIND_WORD.picture} model${more.join("")}`;
  },
  /** "LoRA for FLUX.1"; without a known base, "LoRA for an unknown model type". */
  lora: (type: string | null) => (type === null ? "LoRA for an unknown model type" : `LoRA for ${type}`),
  /** "Extra file · Decoder (VAE)". */
  extra: (role: PartRole) => `Extra file · ${SLOT_LABEL[role] ?? "another part"}`,
  /** "Can't run in Studio: Studio can't read .ckpt files" (`ext`, with its dot, for a pickle
   *  file). */
  cannotRun: (reason: CannotRunReason, ext = ".ckpt") =>
    `Can't run in Studio: ${(CANNOT_RUN_WORDS[reason] ?? CANNOT_RUN_WORDS.unknownWeights)(ext)}`,
  notRead: (reason: NotReadReason) => NOT_READ_WORDS[reason] ?? NOT_READ_WORDS.failed,
} as const;

/** A pickle file's extension, from its path ("model.CKPT" → ".ckpt"). */
function extensionOf(path: string): string {
  const name = path.split("/").pop() ?? path;
  const dot = name.lastIndexOf(".");
  return dot < 0 ? ".ckpt" : name.slice(dot).toLowerCase();
}

/** A file's label in words, for its row (`path` names a pickle file's extension). */
export function fileLabelWords(label: FileLabel, path: string): string {
  if ("works" in label) {
    const w = label.works;
    return FILE_LABEL.works(typeName(w.version, w.recipe), w.kind, w.part, w.parameters);
  }
  if ("lora" in label) return FILE_LABEL.lora(label.lora.base === null ? null : typeName(label.lora.base, null));
  if ("extra" in label) return FILE_LABEL.extra(label.extra.role);
  if ("cannotRun" in label) return FILE_LABEL.cannotRun(label.cannotRun.reason, extensionOf(path));
  return FILE_LABEL.notRead(label.notRead.reason);
}

/** What a search result offers, in words; `null` when its name says nothing Studio knows. */
export function verdictWords(verdict: StudioVerdict): string | null {
  if (verdict === "unknown") return null;
  if ("works" in verdict)
    return FILE_LABEL.works(typeName(verdict.works.version, verdict.works.recipe), verdict.works.kind, null, 0);
  if ("needsFiles" in verdict) return VERDICT.needsFiles(typeName(verdict.needsFiles.version, verdict.needsFiles.recipe));
  if ("lora" in verdict) return FILE_LABEL.lora(verdict.lora.base === null ? null : typeName(verdict.lora.base, null));
  return FILE_LABEL.cannotRun(verdict.cannotRun.reason);
}

/** "username and email", "username, email and company". */
function andList(items: readonly string[]): string {
  return items.length <= 1 ? (items[0] ?? "") : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

/** Whose files a download's licence verdict is about, by the model's kind. */
const VERDICT_LEAD = { image: "Pictures you make", video: "Videos you make" } as const satisfies Record<MediaKind, string>;

/** What the review before a local download says (0.1.0 Task B14's confirmation; since 0.2.0
 *  Task U6, the detail panel, whose own words are `MODEL_DETAIL`): a part already here, what
 *  you make may be used for, the Studio engine, a gated repository, an excluded region, low
 *  disk space, and a page the browser did not open. */
export const DOWNLOAD_LOCAL = {
  /** A part another model brought already: checked, not downloaded again. */
  alreadyHere: "already on this computer",
  /** The verdict as one line: "Pictures you make: you may use them commercially". */
  verdictLine: (kind: MediaKind, allowed: string) => `${VERDICT_LEAD[kind]}: ${allowed}`,
  /** What the pictures or videos you make may be used for, by the strictest licence (the
   *  detail panel's `verdict`): "Pictures you make: free for any use, including commercial." */
  verdict: {
    yes: "free for any use, including commercial.",
    underRevenue: (limit: string | null) =>
      limit === null ? "commercial use only under a revenue limit." : `commercial use only under ${limit} revenue.`,
    registration: "commercial use only after registering with the publisher.",
    withUseRules: "commercial use allowed, with the licence's use rules.",
    unclear: "check the licence before any commercial use.",
    no: "non-commercial use only.",
  } as const satisfies Record<Licence["commercial"], string | ((limit: string | null) => string)>,
  /** The Studio engine comes with the model (Windows): "(30 MB, MIT licence)", from
   *  `engineSizeWords`. */
  engine: (size: string) => `Also downloads the Studio engine (${size} licence).`,
  /** Which form a gated repository's publisher shows on Hugging Face. */
  gate: {
    auto: "This model is gated: accept the publisher's terms on its Hugging Face page first, and access is given at once.",
    manual:
      "This model is gated: ask for access on its Hugging Face page first, and the publisher approves each request.",
  } as const,
  /** What the publisher of a gated repository receives: "username and email". */
  collects: (what: readonly string[]) => `The publisher receives your Hugging Face ${andList(what)}.`,
  openModelPage: "Open the model page",
  lowDisk: "This leaves less than 10 GB free on this disk.",
  /** A licence or model page the browser did not open, and where to find it instead. */
  notOpened: "The page could not be opened in your browser.",
  goTo: (url: string) => `Go to ${url} in your browser.`,
  excludedRegions: (licence: string, regions: string[]) => `${licence} excludes ${andList(regions)}.`,
} as const;

/** LoRAs, in the composer's LoRA section and in Get models (Phase U). */
export const LORAS = {
  title: "LoRAs",
  add: "Add",
  remove: "Remove",
  strength: "Strength",
  highNoise: "High-noise part",
  mayNotFit: "may not fit this model",
  none: "No LoRAs yet",
  /** The heading over the LoRAs whose model type is not known: they are not judged. */
  unknownType: "LoRA for an unknown model type",
  /** An attached LoRA's strength slider, named after it (Task U8). */
  strengthOf: (name: string) => `Strength of ${name}`,
  /** An attached LoRA's Remove button, named after it. */
  removeOf: (name: string) => `Remove ${name}`,
  getLoras: "Get LoRAs",
  /** The composer's LoRAs button, with how many the draft attaches: "LoRAs (1)". */
  lorasButton: (n: number) => (n > 0 ? `LoRAs (${n})` : "LoRAs"),
  /** A LoRA whose file is gone: *Add* greys it out, and an attached one says so. */
  missing: "Its file is gone from this computer.",
} as const;

/** The model's files in Studio's side panel (Task U8, design 7.5): *Change* for a part, with a
 *  file on this computer, from disk or from a Hugging Face repository. *Change*, *Model type*
 *  and "untested set-up" are `SETUP`'s. */
export const FILES = {
  installedFile: "A file on this computer",
  diskFile: "A file from disk…",
  hubFile: "A file from Hugging Face…",
  repoLabel: "Repository",
  needsSetup: "Choose the model type and its files to use this model.",
  /** The Model type menu of a model that has none yet. */
  chooseType: "Choose a type",
  /** *A file on this computer* when no other installed model has a file for the part. */
  noInstalled: "No other file on this computer for this part",
  /** An installed file, by the model it belongs to: "from sd_xl_base_1.0". */
  fromModel: (model: string) => `from ${model}`,
  /** The Hugging Face dialog's title: "Decoder (VAE) from Hugging Face". */
  hubTitle: (part: string) => `${part} from Hugging Face`,
  repoHint: "owner/name",
  showFiles: "Show its files",
  readingRepo: "Reading the repository…",
  noFiles: "This repository has no file Studio can use for this part.",
  useFile: "Use this file",
  cancel: "Cancel",
  /** While the model's files are read (nothing is sent). */
  reading: "Reading the model's files…",
  /** While the model's own download runs: why its files cannot be changed meanwhile. */
  downloading: "Its files are downloading. You can change them again once the download is done.",
} as const;

/** Adding a model or LoRA file from this computer (Phase U's dialog, Task U4). */
export const IMPORT = {
  addModel: "Add a model file",
  addLora: "Add a LoRA file",
  copy: "Copy it into Studio's models folder",
  inPlace: "Use it where it is",
  reading: "Reading the file…",
  copying: "Copying…",
  title: "Add a model file",
  /** The extra files a model file's set-up fetches: "Also downloads 335 MB from Hugging Face". */
  alsoDownloads: (size: string) => `Also downloads ${size} from Hugging Face`,
  add: "Add",
  done: "Added",
  /** The button that closes the dialog once the file is added. */
  finish: "Done",
  /** Before the file chooser answers. */
  choose: "Choose a .safetensors, .sft or .gguf file.",
  chooseAnother: "Choose another file",
  /** The question of how a file from outside the models folder is added. */
  mode: "How to add it",
  /** The extra files of a model file's set-up, under this heading. */
  extraFiles: "Extra files",
  /** A LoRA file, whichever button chose it. */
  asLora: "It is added to your LoRAs.",
  /** How far adding it is: "1.2 GB of 6.9 GB". */
  amount: (done: string, total: string) => `${done} of ${total}`,
  /** Added, while the files its set-up fetches download. */
  fetching: "Its extra files are downloading; the model is ready when they finish.",
  cancel: "Cancel",
  /** While the plan of the model type chosen is made. */
  planning: "Updating the files…",
  /** A file Studio can't place (design 7.5): what *Set it up yourself* does. */
  byHand:
    "If you know what model this is, set it up yourself: choose its type, and Studio adds the files it needs. It runs as an untested set-up.",
} as const;

/** The codes of what can stop a set-up (`studio_setup_plan`, a download, *Add*): plain words
 *  for each, so none shows as its code. */
export type SetupProblem = "hf_needs_token" | "hf_needs_terms" | "studio_setup_incomplete";

/** A model's set-up: its labels and the problems it can meet (Phase U's set-up sheet). */
export const SETUP = {
  modelType: "Model type",
  files: "Files",
  change: "Change",
  untested: "untested set-up",
  yourself: "Set it up yourself",
  anyway: "Download file anyway",
  problem: {
    hf_needs_token: "This model is gated. Add a Hugging Face token in Settings → Hugging Face first.",
    hf_needs_terms: "Accept this model's terms on its Hugging Face page first.",
    studio_setup_incomplete: "Choose a file for each part first.",
  } satisfies Record<SetupProblem, string>,
  /** Where a slot's file comes from, in the set-up's list. */
  source: {
    main: "the model file",
    sibling: "next to the model file",
    installed: "from a model already installed",
    repo: "from the repository",
    companion: "the usual one for this model type",
    chosen: "chosen by you",
    embedded: "inside the model file",
    folder: "in the model's folder",
    missing: "no file yet",
  } satisfies Record<PartSource, string>,
} as const;

/** The set-up problem a refusal's `code` names, so it is said in `SETUP.problem`'s words; `null`
 *  for any other code. Only the group's own keys count ("toString" is not one). */
export function setupProblem(code: string | null | undefined): SetupProblem | null {
  return typeof code === "string" && Object.hasOwn(SETUP.problem, code) ? (code as SetupProblem) : null;
}

/** A model that may not run well here: a warning, never a refusal (Phase U's sheet, composer
 *  and cards). */
export const LOCAL_WARNING = {
  /** [Task M1] A reason may come as a whole sentence, with its own full stop: one full stop ends
   *  it either way, and a question or exclamation mark (or an ellipsis) is kept as its end. */
  mayNotFit: (reason: string) => {
    const said = reason.trim().replace(/\.+$/u, "");
    return `May not fit this computer: ${said}${/[?!…]$/u.test(said) ? "" : "."} It may fail or be very slow.`;
  },
  videoOnProcessor: "Video on the processor is very slow",
  /** In the update box while a local job runs: installing stops it (design 9.2). */
  updateStopsIt: "Installing stops the picture being made",
} as const;

/** When a Hugging Face repository was last updated, as a result card says it: "today",
 *  "yesterday", "3 days ago", "2 weeks ago", "4 months ago", "a year ago". A time not yet come
 *  (a clock running behind) reads "today". */
export function updatedWhen(at: number, now: number = Date.now()): string {
  const days = Math.floor(Math.max(0, now - at) / 86_400_000);
  if (days < 1) return "today";
  if (days === 1) return "yesterday";
  if (days < 7) return `${days} days ago`;
  const ago = (n: number, unit: string) => (n === 1 ? `a ${unit} ago` : `${n} ${unit}s ago`);
  if (days < 30) return ago(Math.floor(days / 7), "week");
  if (days < 365) return ago(Math.floor(days / 30), "month");
  return ago(Math.floor(days / 365), "year");
}

/** Get models, Studio's full view (Task U5, design 10.3): its header with this computer's
 *  chips, the Hugging Face search with its filters, and the sections without a query. */
export const GET_MODELS = {
  title: STUDIO_TOPBAR.getModels,
  subtitle: "Picture and video models that run on this computer: free, and private.",
  back: "Back",
  /** The name of the header's chips. */
  thisComputer: "This computer",
  /** The graphics card and its memory: "Radeon RX 7600 · 8 GB graphics memory". */
  gpu: (name: string, gb: string) => `${name} · ${gb} graphics memory`,
  /** Apple silicon, whose memory is shared: "Apple M5 · 16 GB shared memory". */
  shared: (name: string, gb: string) => `${name} · ${gb} shared memory`,
  processorOnly: "Processor only",
  ram: (gb: string) => `${gb} memory`,
  freeDisk: (gb: string) => `${gb} free`,
  addModel: IMPORT.addModel,
  addLora: IMPORT.addLora,
  searchLabel: "Search Hugging Face",
  searchPlaceholder: "Search Hugging Face: SDXL, Flux, Wan 2.2, or a repo name",
  search: "Search",
  searchSends: "Searching sends your words to huggingface.co.",
  /** The name of the Pictures · Video · LoRAs chips. */
  filters: MODEL_SHEET.filters,
  pictures: STUDIO_TABS.image,
  video: STUDIO_TABS.video,
  loras: LORAS.title,
  fitsOnly: "Fits this computer",
  recommended: "Recommended for this computer",
  popular: "Popular on Hugging Face",
  here: "On this computer",
  results: "Found on Hugging Face",
  searching: "Searching…",
  noResults: {
    pictures: "Hugging Face found no picture models for that.",
    video: "Hugging Face found no video models for that.",
    loras: "Hugging Face found no LoRAs for that.",
  } satisfies Record<SearchFilter, string>,
  /** Without a query, no catalog model of the kind is left (*Fits this computer* hid them). */
  noneFit: {
    image: "No picture model in Studio's list fits this computer.",
    video: "No video model in Studio's list fits this computer.",
  } satisfies Record<MediaKind, string>,
  videoNote: "Local video is slower and simpler than cloud video, but free and private.",
  nothingHere: "No models on this computer yet",
  noLorasHere: LORAS.none,
  retry: "Try again",
  /** More of the Popular list than its first row or two. */
  showAll: (n: number) => `Show all ${n}`,
  showFewer: "Show fewer",
  /** The catalog's pick for this computer, on its card. */
  topPick: "Top pick",
  installed: "Installed",
  download: LOCAL_MODELS.download,
  repair: "Repair",
  repairHint: "Checks its files and downloads again anything missing or damaged.",
  delete: "Delete",
  /** A result card's figures: "48.2k downloads", "312 likes". */
  downloads: (n: number) => (n === 1 ? "1 download" : `${formatCount(n)} downloads`),
  likes: (n: number) => (n === 1 ? "1 like" : `${formatCount(n)} likes`),
  /** "updated 3 weeks ago", from `updatedWhen`. */
  updated: (date: string) => `updated ${date}`,
  /** A gated model's next step: Settings → Hugging Face, where the token goes. */
  openSettings: "Open Settings",
  /** Where a LoRA came from. */
  loraFrom: (repo: string) => `From ${repo}`,
  loraAdded: "Added from this computer",
  loraMissing: LORAS.missing,
  deleteLoraTitle: (name: string) => `Delete ${name}?`,
  deleteLoraBody: "Its file is removed from this computer. Pictures and videos you made with it stay in the gallery.",
} as const;

/** What Studio can do with a model it does not run, as a badge says it in short. */
const CANT_RUN_SHORT: Record<CannotRunReason, string> = {
  lumina2: "Lumina 2",
  ltxVideo09: "LTX-Video 0.9",
  hunyuanVideo1: "HunyuanVideo 1",
  svd: "Stable Video Diffusion",
  unknownWeights: "unknown model",
  sharded: "split files",
  pickle: "unreadable files",
  noSha: "no checksum",
  adapter: "add-on file",
  needsControlFrames: "needs control video",
  needsAudio: "needs sound",
  upscaler: "upscaler",
  folderModel: "folder of parts",
  notThisEngine: "unsupported type",
  ltx2: "LTX-2",
  bnb4: "4-bit bitsandbytes",
  bnb8: "8-bit bitsandbytes",
  torchao: "torchao file",
  nvfp4: "4-bit NVFP4",
};

/** A Hugging Face result's Studio verdict, as its badge says it (Task U5, design 10.3): from
 *  its name until it is opened (`hint`), exact once its files were read. */
export const VERDICT = {
  /** "Works in Studio · SDXL". */
  works: (type: string) => `Works in Studio · ${type}`,
  /** "LoRA for FLUX.1"; without a known model type, "LoRA for an unknown model type". */
  lora: (type: string | null) => (type === null ? LORAS.unknownType : `LoRA for ${type}`),
  /** "Can't run: Lumina 2", in short; its badge's tooltip has the whole sentence. */
  cantRun: (reason: CannotRunReason) => `Can't run: ${CANT_RUN_SHORT[reason] ?? CANT_RUN_SHORT.unknownWeights}`,
  /** Its name says nothing Studio knows: opening it reads its files. */
  unknown: "Open to check",
  /** Opened, and none of its files is one Studio knows. */
  notRecognised: "Not recognised",
  /** Opened, and Studio knows the model but has no file for a part it needs: not "Works". */
  needsFiles: (type: string) => `Needs files · ${type}`,
  /** Its tooltip. */
  needsFilesTip: "Studio knows this model, but it has no file for a part the model needs. Choose the files below.",
  /** A hint's tooltip. */
  hint: "From the name: opening it reads the files",
} as const;

/** What a part is in a sentence about one that has no file ("Choose a file for the text
 *  encoder first."). */
const MISSING_PART_WORD: Record<PartRole, string> = {
  model: "model file",
  diffusion: "model file",
  "high-noise-diffusion": "high-noise model file",
  "uncond-diffusion": "unconditional model file",
  "clip-l": "CLIP-L text encoder",
  "clip-g": "CLIP-G text encoder",
  t5xxl: "text encoder",
  llm: "text encoder",
  "llm-vision": "picture encoder",
  "clip-vision": "picture encoder",
  tokenizer: "tokenizer",
  vae: "decoder",
  tae: "tiny decoder",
  "audio-vae": "sound decoder",
  "audio-encoder": "sound encoder",
  "embeddings-connectors": "connectors file",
};

/** A result's or a catalog model's detail panel in Get models (Task U6, design 10.3): the review
 *  before a download, with its main file (one per quantisation, the best for this computer
 *  marked), the extra files Studio adds, the licences, the total and one Download; then the
 *  files Studio can't run and the LoRAs. */
export const MODEL_DETAIL = {
  mainFile: "Main file",
  best: "Best for this computer",
  extras: "Extra files Studio adds",
  /** The same section while a part the model needs has no file: the promise above does not hold. */
  extrasNeeded: "Files this model needs",
  alreadyHere: "already on this computer",
  chooseFile: "Choose a file",
  /** "Total to download: 4.6 GB": the files not on this computer yet (and the Studio engine
   *  when it comes with the model). */
  total: (size: string) => `Total to download: ${size}`,
  download: "Download",
  /** Why Download is off while a part has no file, naming the parts: "Choose a file for the text
   *  encoder and the decoder first." */
  missingWhy: (roles: PartRole[]) => {
    const words = [...new Set(roles.map((r) => `the ${MISSING_PART_WORD[r] ?? "part"}`))];
    if (words.length === 0) return SETUP.problem.studio_setup_incomplete;
    const list = words.length === 1 ? words[0]! : `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]!}`;
    return `Choose a file for ${list} first.`;
  },
  /** The total of a set-up with a part still missing: a floor, which says it is one. */
  totalSoFar: (size: string, missing: number) =>
    `At least ${size}, and more once you choose the ${missing === 1 ? "missing file" : `${missing} missing files`}.`,
  /** Under the files to choose from while a set-up lacks a part: no fit is said for a model that
   *  would not start. */
  fitLater: "Fit is checked once every file is chosen.",
  /** Why Download is off for a gated model while no Hugging Face token is saved. */
  needsToken: SETUP.problem.hf_needs_token,
  downloadLora: "Download LoRA",
  /** While the repository is read on opening. */
  reading: "Reading the repository on huggingface.co…",
  /** Who published a result: "by leejet". */
  by: (author: string) => `by ${author}`,
  licences: "Licences",
  /** A repository that names no licence at all. */
  noLicence: `This repository names no licence. ${LICENCE_BADGE.unclear} before you use what you make.`,
  /** A part nothing fills, and Studio does not add. */
  noFile: "Studio can't add this one. Choose a file.",
  /** A part the person chose from this computer: "Chosen by you · t5xxl.safetensors". */
  chosen: (name: string) => `Chosen by you · ${name}`,
  /** A repository with no model Studio can set up (its files are listed below). */
  noSetup: "Studio can't set this repository up. Its files can still be downloaded one at a time, for another app.",
  /** A repository with a file Studio can't place but may run (design 7.5). */
  noSetupByHand:
    "Studio can't set this repository up by itself. Set one up yourself, choosing its type, or download a file anyway, for another app.",
  /** The *Set it up yourself* section's lead: which file it sets up. */
  byHandFor: (file: string) => `Set up ${file} as:`,
  otherFiles: "Other files in this repository",
  openFiles: "View files on Hugging Face",
  /** A file with no published checksum: the browser downloads it instead. */
  browserDownload: "Download file in browser",
  queued: "Queued in Models → Downloads.",
  installed: GET_MODELS.installed,
  /** An amber licence's duty: "Pass the use restrictions on." reads "The licence asks you to
   *  pass the use restrictions on." */
  duty: (obligation: string) => `The licence asks you to ${SETTING_WORDS.midSentence(obligation)}`,
  /** While a new plan is asked for, after a change of model type or a file chosen. */
  planning: "Updating the files…",
  /** Beside a file's name when another file in the list has the same name: the folder that
   *  tells them apart ("Folder: fp8"), or that it is in none. */
  folder: (folder: string) => `Folder: ${folder}`,
  topFolder: "Top folder",
} as const;

/** Beside a model's name when another model in its list has the same name (0.3.0, known item
 *  D15): Get models' cards, the model sheet and the downloads lists. A model from a Hugging Face
 *  search is named after its repository, so two files of one repository can share a name. What
 *  tells them apart is their folder (as `MODEL_DETAIL` says it), else their file's name, else
 *  their repository. */
export const SAME_NAME = {
  folder: MODEL_DETAIL.folder,
  topFolder: MODEL_DETAIL.topFolder,
  file: (name: string) => `File: ${name}`,
  from: (repo: string) => `From ${repo}`,
  /** The name with what tells it apart, as a screen reader reads it and a button or a question
   *  names it: "Qwen-Image (BF16) (Top folder)". */
  named: (name: string, apart: string | null | undefined) => (apart ? `${name} (${apart})` : name),
} as const;

/** Studio's downloads (Task U7, design 10.3): a model's or a LoRA's download on its card, in the
 *  detail panel and in the top bar's indicator, with Pause or Resume and Cancel, and *Use it*
 *  once a model is ready. Every size is `formatBytes`'s. */
export const STUDIO_DOWNLOADS = {
  /** The top bar's indicator while downloads run: "2 downloading". */
  indicator: (n: number) => `${n} downloading`,
  /** The indicator once none runs, while finished ones are listed: "1 ready". */
  indicatorReady: (n: number) => `${n} ready`,
  /** The indicator's list. */
  title: "Downloads",
  /** Takes the finished downloads off the indicator's list. */
  clear: "Clear finished",
  /** How far a download got: "2.4 GB of 6.7 GB · 2 min left"; `left` is the time left, or
   *  what the download is doing ("Paused"), or nothing. */
  progress: (done: string, total: string, left: string | null) =>
    left === null ? `${done} of ${total}` : `${done} of ${total} · ${left}`,
  /** What a download that is not simply downloading is doing, after its sizes. */
  status: {
    queued: "Waiting",
    downloading: null,
    paused: "Paused",
    verifying: "Checking the files…",
    done: "Ready",
    error: "Stopped",
    cancelled: "Cancelled",
    cancelling: "Cancelling…",
  } satisfies Record<DownloadStatus, string | null>,
  /** A file already on this computer, read through before the rest downloads. */
  checking: "Checking the file…",
  /** A file without a published checksum is part of it. */
  unverified: "no published checksum",
  /** The buttons, named for the model or LoRA. */
  pause: (name: string) => `Pause downloading ${name}`,
  resume: (name: string) => `Resume downloading ${name}`,
  cancel: (name: string) => `Cancel downloading ${name}`,
  /** Their tooltips. */
  tip: { pause: "Pause", resume: "Resume", cancel: "Cancel" },
  /** A finished model chosen in the composer: its tab, back at the results. */
  useIt: "Use it",
  ready: "Ready",
  /** What a download in the indicator's list is. */
  lora: "LoRA",
} as const;

/** A result's verdict badge in words: exact (`exact`) or its name's hint. */
export function verdictBadgeWords(verdict: StudioVerdict, exact: boolean): string {
  if (verdict === "unknown") return exact ? VERDICT.notRecognised : VERDICT.unknown;
  if ("works" in verdict) return VERDICT.works(typeName(verdict.works.version, verdict.works.recipe));
  if ("needsFiles" in verdict) return VERDICT.needsFiles(typeName(verdict.needsFiles.version, verdict.needsFiles.recipe));
  if ("lora" in verdict) return VERDICT.lora(verdict.lora.base === null ? null : typeName(verdict.lora.base, null));
  return VERDICT.cantRun(verdict.cannotRun.reason);
}

/** The one-time note about local models (Task B14, local addendum L1), word for word: shown
 *  before the first local download, and again from Get models' footer and Settings →
 *  Studio. `lead` is its first sentence, in bold. */
export const LOCAL_NOTICE = {
  lead: "Local models run only on your computer.",
  body: "No company checks your prompts or pictures. Don't create sexual images of children, or sexual or intimate images of real people without their consent, and don't impersonate people. These are crimes in many countries. Each model's licence and use policy also applies.",
  understand: "I understand",
  cancel: "Cancel",
  close: "Close",
} as const;

/** What a download is doing, as Models → Downloads says it. [0.0.7 P6b] Checking a file
 *  already there, or stopping and deleting its files after Cancel, each take a while. */
function downloadStatusWords(g: DownloadGroup): string {
  if (g.status === "downloading" && g.checking === true) return "checking the file…";
  if (g.status === "cancelling") return "cancelling…";
  return g.status;
}

/** A download's progress as Models → Downloads says it: "1.2 GB of 6.6 GB · downloading · 3 min
 *  left", with " · no published checksum" when a file has none. `amount` writes the sizes
 *  (`formatBytes`). 0.0.7 (P6b review m5): no time left while a file is checked. Studio says
 *  its downloads in its own words since 0.2.0 Task U7 (`STUDIO_DOWNLOADS`). */
export function downloadProgressWords(g: DownloadGroup, amount: (bytes: number) => string): string {
  const checking = g.status === "downloading" && g.checking === true;
  const eta = g.status === "downloading" && !checking ? formatEta(g.bytesTotal - g.bytesDone, g.bytesPerSecond) : null;
  return (
    `${amount(g.bytesDone)} of ${amount(g.bytesTotal)} · ${downloadStatusWords(g)}` +
    `${eta ? ` · ${eta}` : ""}${g.unverified ? " · no published checksum" : ""}`
  );
}

/** Models → Downloads: what a voice model's download is (0.3.0), as a picture model's says
 *  `DOWNLOAD_KIND_WORDS`. */
export const DOWNLOAD_VOICE_KIND = "Voice model";

/** Models → Downloads: what a picture or video model's download is (Task B13). */
export const DOWNLOAD_KIND_WORDS: Record<"image" | "image-edit" | "video", string> = {
  image: "Picture model",
  "image-edit": "Picture model",
  video: "Video model",
};

/** Models → Installed: the one line for picture and video models, which open in Studio
 *  (Task B13): "Picture and video models: 2 (14 GB) · Manage in Studio". */
export const INSTALLED_STUDIO_LINE = {
  models: STUDIO_SETTINGS.models,
  /** The line before its *Manage in Studio* button: "Picture and video models: 2 · 12 GB · ". */
  lead: (count: number, bytes: number) => `${STUDIO_SETTINGS.models(count, bytes)} · `,
  manage: "Manage in Studio",
} as const;

/** [0.5.0 B18] Models → Installed: a row is titled by the model's name, with what it can do beside
 *  its size, and the file's own facts (file name, repository, quantization, exact token count)
 *  under a *Details* fold. `addFile` is the import button's label, which B18.2 puts in place of
 *  "Import a GGUF file…". */
export const INSTALLED_WORDS = {
  addFile: "Add a model file…",
  details: "Details",
  /** The badge beside the size: how much the model can keep in mind, in words ("remembers about
   *  6,000 words"). The exact count is under Details. */
  remembers: (tokens: number) => `remembers about ${count(aboutWords(tokens))} words`,
} as const;

/** What an endpoint card says it can do (Settings → Endpoints, 0.1.0): "Chat · Pictures ·
 *  Video" for OpenRouter, "Chat · Pictures" for OpenAI, "Chat" for the others. */
export function abilitiesWords(media: { image: boolean; video: boolean } | undefined): string {
  const parts = ["Chat"];
  if (media?.image) parts.push(STUDIO_TABS.image);
  if (media?.video) parts.push(STUDIO_TABS.video);
  return parts.join(" · ");
}

// ---- Voice (0.3.0) ------------------------------------------------------------------------

/** Voice's place in the app: the sidebar button and the shortcut sheet. */
export const VOICE_NAV = {
  name: "Voice",
  /** [0.5.0 B20.3] The tab's tooltip, with its key as this computer writes it: "Voice (Ctrl+J)",
   *  or "Voice (⌘J)" on a Mac. */
  titleFor: (mac: boolean) => `Voice (${shortcut("Mod+J", mac)})`,
} as const;

/** Models → Browse (0.4.0): what it leads with, and what a search row says about a model it has
 *  not read. The size and fit of a row are estimates from the model's size at the common
 *  4-bit file; the repository's page has the exact ones. */
export const BROWSE = {
  recommended: GET_MODELS.recommended,
  recommendedNote: "From the list that comes with this app. Free to download, and they run on this computer.",
  popular: GET_MODELS.popular,
  results: GET_MODELS.results,
  noneFit: "None of the recommended models fits this computer. Search below for a smaller one.",
  /** Recommended models shown before "Show N more". */
  recommendedShown: 4,
  showMore: (n: number) => `Show ${n} more`,
  showFewer: GET_MODELS.showFewer,
  details: "Details",
  /** What a catalog model can do, as short labels on its card. */
  capabilities: { tools: "Uses tools", vision: "Reads images", thinking: "Thinks first" } as Record<string, string>,
  topPick: GET_MODELS.topPick,
  installed: GET_MODELS.installed,
  download: LOCAL_MODELS.download,
  fitsEstimate: "Should fit this computer",
  estimateWords: { green: "Should fit", yellow: "Tight fit", red: "Too big" } satisfies Record<Verdict, string>,
  estimateAbout: (size: string) => `about ${size}`,
  estimateNote:
    "Sizes and fit are estimated from the model's size at the common 4-bit file. Open a model to see each file's real size.",
  downloads: GET_MODELS.downloads,
} as const;

/** A catalog model's licence in plain words, by its SPDX id. An id this table does not know
 *  says to check the licence: a raw id is never shown as if it were plain words. */
export const LICENCE_PLAIN: Record<string, string> = {
  "apache-2.0": LICENCE_BADGE.yes,
  mit: LICENCE_BADGE.yes,
  "bsd-2-clause": LICENCE_BADGE.yes,
  "bsd-3-clause": LICENCE_BADGE.yes,
  unknown: LICENCE_BADGE.unclear,
};

/** A licence id in plain words (`LICENCE_PLAIN`), the "check the licence" line when unknown. */
export function licencePlain(id: string): string {
  const key = id.toLowerCase();
  return (Object.prototype.hasOwnProperty.call(LICENCE_PLAIN, key) ? LICENCE_PLAIN[key] : undefined) ?? LICENCE_BADGE.unclear;
}

/** A repository's page (0.4.0): the file marked as the best for this computer. */
export const REPO_PAGE = {
  best: "Best for this computer",
  bestHint: "The largest file that fits comfortably in this computer's memory.",
} as const;

/** The chat header's model button with nothing loaded and no chat open. */
export const MODEL_PICKER = { choose: "Choose a model" } as const;

/** [0.6.0 B11] Group headings and fact formatting in the chat's model menu. */
export const MODEL_MENU = {
  local: "On this computer",
  myComputers: "My computers",
  network: "On your network",
  online: "Online models (need the internet)",
  facts: (parts: string[]) => parts.join(" · "),
} as const;

/** [0.6.0 B15] Settings' list of pages: headings, the search box and the small-window drop-down. */
export const SETTINGS_NAV_WORDS = {
  groups: { basics: "Basics", models: "Models and media", agent: "Agent tools", advanced: "Advanced" },
  search: "Search settings",
  noMatch: (q: string) => `Nothing in Settings matches "${q}".`,
  sectionPicker: "Settings section",
} as const;

/** Every sentence the Voice section shows (design 6; each task of Voice adds its own here).
 *  Task W1: the section's shell and its first run. A download's own words (how far it got,
 *  Pause, Resume, Cancel, "Ready", *Use it*) are `STUDIO_DOWNLOADS`', as Voice shows a download
 *  the way Studio does. Task W2: the composer, the voice picker, the model chip and its sheet,
 *  a clip's card and its player. Task W5: Get models' search, the verdict's words, a model's
 *  page and *Add a model file*. */
export const VOICE = {
  /** Why Voice runs on the processor although this computer has a graphics card (design 6.2):
   *  one line under Voice's top bar, while the voice engine runs. */
  processorNote: {
    chatFillsCard: "Voice runs on the processor because the chat model fills the graphics memory, so it is slower.",
    studioWorking: "Voice runs on the processor while Studio is working.",
    cardFailed: "Voice could not start on the graphics card, so it runs on the processor.",
  } satisfies Record<ProcessorNote, string>,
  /** While no model is chosen (design 6.1): the title over the suggested models, and one line. */
  firstRun: {
    title: "Get a voice model",
    intro: "A voice model speaks your text on this computer: free, and nothing is sent.",
    /** Task WW1: with clips made and no model left, a strip over the clips in the composer's
     *  place: one line, and the button that opens Get models. */
    clipsStay: "Your clips stay here. To make new ones, get a voice model.",
    choose: "Choose a model",
  },
  /** Get models: the top bar's button, and the view it opens. */
  getModels: {
    title: STUDIO_TOPBAR.getModels,
    subtitle: "Voice models that run on this computer: free, and private.",
    back: GET_MODELS.back,
    /** The heading over the catalog's suggested models. */
    suggested: "Suggested",
    /** Under the heading, while the speech model is offered above. */
    suggestedHint: "Voices let the app speak. To speak to it, get the speech model above.",
  },
  /** A suggested model's card: where its files come from, its one button, and the mark once it
   *  is on this computer. What it is for, its voices and its languages are the catalog's words. */
  card: {
    /** "ggml-org/Kokoro-82M-GGUF on Hugging Face". */
    from: (repo: string) => `${repo} on Hugging Face`,
    download: LOCAL_MODELS.download,
    installed: GET_MODELS.installed,
    /** The model Voice speaks with now: nothing to download, nothing to *Use*. */
    inUse: "In use",
    /** The mark on the first suggested model (0.4.0), as Studio's cards have it. */
    topPick: GET_MODELS.topPick,
  },
  /** The clips: the list's name, what it says before any clip is made, and the button that
   *  reads the page of older ones. */
  clips: {
    title: "Clips",
    none: "Nothing made yet.",
    showOlder: "Show older",
  },
  /** The composer (Task W2, design 6.1 and 6.5): the text box, its toolbar with the voice picker
   *  and the model chip, the character count, Create and why it is off, the hints about lines
   *  that start with a voice's name, and the line under it that says where the text goes. */
  composer: {
    region: "Make a clip",
    text: "Text to speak",
    placeholder: "Type what the voice should say…",
    toolbar: "Voice and model",
    create: STUDIO_DOCK.create,
    /** Beside Create: "1 character", "12,345 characters". */
    count: (n: number) => (n === 1 ? "1 character" : `${n.toLocaleString("en-US")} characters`),
    /** Why Create is off once the text (`n` characters) is longer than the backend makes one
     *  clip of (`most`: `CLIP_MAX_CHARS`, the backend's voice_text_too_long). */
    tooLong: (n: number, most: number) =>
      `At most ${most.toLocaleString("en-US")} characters. This has ${n.toLocaleString("en-US")}.`,
    /** Why Create is off: nothing typed; no model; a voice of the person's with a model that
     *  does not clone (design 6.4's sentence); a model that clones and has no voice of its own,
     *  with none of the person's chosen (it would speak in a voice that changes with every clip). */
    noText: "Type some text first.",
    noModel: "Pick a voice model first.",
    notCloning: "This model can't use your voices. Pick a model that clones.",
    pickVoice: "Pick a voice first.",
    /** With two or more voices of the person's and a model that clones, named after two of them. */
    namesHint: (first: string, second: string) =>
      `Start a line with a voice's name, like "${first}:" or "${second}:", and that voice speaks the line.`,
    /** With a model that does not clone, once the text has such a line. */
    namesPlain: (name: string) =>
      `Lines that start with a voice's name, like "${name}:", need a model that clones. This model reads them as plain text.`,
    /** Under the composer, as Studio says it for a model on this computer. */
    privacy: "On this computer: your text and voices stay here",
  },
  /** The voice picker (design 6.4, "Built-in voices"): its chip, the person's voices, the
   *  model's own, and *Make a voice from your audio*. */
  picker: {
    /** The chip, named with the voice chosen: "Voice: Mira". */
    chip: (voice: string) => `Voice: ${voice}`,
    yours: "Your voices",
    /** Under "Your voices", greyed, with a model that does not clone (design 6.4's sentence). */
    cantUseYours: "This model can't use your voices. Pick a model that clones.",
    /** While the model is loaded once so its voices are known: in the list (and where Create
     *  says why it waits), and on the chip. */
    getting: "Getting this model's voices…",
    gettingShort: "Getting voices…",
    /** On the chip while nothing is chosen that the model can speak with; and while there is
     *  no voice to pick at all (the list then says what the model needs). */
    pick: "Pick a voice",
    none: "No voices yet",
    /** The voice a model speaks with when none is named, and its one voice called "default". */
    defaultVoice: "Default voice",
    /** In place of the picker for a model that has one voice and does not clone: nothing to pick. */
    oneVoice: "One voice",
    /** A model that clones and has no voice of its own, while the person has made none: with
     *  *Make a voice from your audio* in the list, and while that is not there yet. */
    noVoices: "This model has no voices of its own. Make a voice from your audio to use it.",
    noVoicesYet: "This model has no voices of its own. It needs a voice made from your audio.",
    make: "Make a voice from your audio",
    /** At the list's foot while the person has a voice (Task W3): opens their voices. */
    manage: "Manage voices",
    tryAgain: GET_MODELS.retry,
  },
  /** The model chip and the sheet it opens: the installed voice models, what each does (in the
   *  verdict's words, design 6.3), its size and its Delete, and *Get more models*. */
  models: {
    /** The chip, named with the model chosen: "Model: Kokoro 82M"; and what it says with none. */
    chip: (model: string) => `Model: ${model}`,
    choose: STUDIO_PICKER.choose,
    sheet: "Voice models",
    here: MODEL_SHEET.local,
    tag: STUDIO_PICKER.localTag,
    clones: "Clones voices",
    builtIn: "Built-in voices",
    oneVoice: "One voice",
    voices: (n: number) => `${n} voices`,
    languages: (n: number) => `${n} languages`,
    delete: (name: string) => `Delete ${name}`,
    confirmDelete: (name: string) =>
      `Delete ${name}? The files the app downloaded or copied for it are removed. Clips made with it stay.`,
  },
  /** A clip's card (design 6.5): its progress while it is spoken, what it says once stopped,
   *  and its actions. Why a clip failed and its notes are the backend's words. */
  clip: {
    /** "Speaking 3 of 12…": the piece being spoken, of all the text's pieces. */
    speaking: (n: number, of: number) => `Speaking ${n} of ${of}…`,
    /** Before the first piece, while the voice engine starts. */
    starting: "Getting the voice ready…",
    /** Made while an older clip is still being made (one clip at a time, first in first out). */
    waiting: "Waiting for the clip before it…",
    /** Beside it, how long the clip has been spoken for: "0:42 so far". */
    soFar: STUDIO_CARD.soFar,
    progress: STUDIO_CARD.progress,
    cancel: STUDIO_CARD.cancel,
    /** A clip stopped with Cancel: what was made is kept as a shorter clip. */
    stopped: (done: number, total: number) => `Stopped at ${done} of ${total}`,
    saveAs: STUDIO_VIEWER.saveAs,
    copyText: "Copy text",
    copied: STUDIO_VIEWER.copied,
    noCopy: "The text could not be copied.",
    /** Puts the clip's text, voice and model back in the composer; never starts it. */
    makeAgain: "Make again",
    delete: "Delete",
    /** The row keeps its file in the Voice folder, so a clip made before the folder was changed
     *  keeps its file in the earlier one (Task RW1), until the start-up sweep of that folder
     *  removes it, which runs only when the app starts (Tasks RW3 and RW4). */
    confirmDelete:
      "Delete this clip? Its sound file is removed from the Voice folder. A clip made in an earlier Voice folder keeps its sound file in that folder until the app starts with that Voice folder again. A copy you saved elsewhere stays.",
    /** Said over the clips after a delete whose sound file was not removed (Task RW1); gone when
     *  the Voice folder changes or Voice is left (Task RW3). */
    soundNotFound:
      "The clip was deleted. Its sound file was not in the Voice folder: it stays in the earlier Voice folder it was made in until the app starts with that Voice folder again.",
    soundNotRemoved: "The clip was deleted, but its sound file could not be removed from the Voice folder.",
    details: STUDIO_CARD.details,
    /** On a failed clip the backend gave no reason for: it still says so, and what to do. */
    failed: "This clip could not be made.",
    failedNext: "Try making it again.",
    /** The save dialog: the file type's name, and the file's name when the text gives none. */
    fileType: "WAV audio",
    fileName: "Voice clip",
    /** After *Make again*, when the model or the voice could not be put back: for the voice,
     *  what is chosen in its place, or that one must be picked (a model with none of its own). */
    modelGone: "The model it was made with is no longer on this computer, so the model chosen was left as it is.",
    voiceGone: "The voice it was made with was not found, so the model's default voice is chosen.",
    voiceGonePick: "The voice it was made with was not found. Pick another voice.",
    /** Joins the voice and the model on a card. */
    joiner: " · ",
  },
  /** A clip's player. */
  player: {
    name: "Player",
    play: "Play",
    pause: "Pause",
    /** While the clip's sound is read, after Play is first pressed. */
    loading: "Getting the clip…",
    /** The seek bar, and where it stands, read out: "0:03 of 0:42". */
    position: "Position",
    at: (now: string, total: string) => `${now} of ${total}`,
    /** The time beside the seek bar: "0:03 / 0:42". */
    shown: (now: string, total: string) => `${now} / ${total}`,
    /** The speed menu's button, named with the speed: "Speed: 1.25×". */
    speed: (speed: string) => `Speed: ${speed}`,
    times: (speed: number) => `${speed}×`,
    cantPlay: "This clip could not be played.",
    tryAgain: GET_MODELS.retry,
  },
  /** *Make a voice* (Task W3, design 6.4 with the rulings measured on the real engine): its three
   *  steps and the line that names them, what each step says and why Next or Save is off, and
   *  what it says once the voice is made. The consent statement and its warning are the
   *  backend's words (`voice_consent`), never typed here; so are why a file could not be read
   *  and why the voice was refused. */
  make: {
    title: "Make a voice",
    subtitle: "From your own recordings, on this computer: nothing is sent.",
    steps: { add: "Add audio", choose: "Choose the clip", confirm: "Name and confirm" },
    /** The step line, read out. */
    stepsLabel: "Steps",
    back: "Back",
    next: "Next",
    cancel: "Cancel",
    save: "Save",
    // 1. Add audio: the kinds of file the app reads (M4A and Opus are off in this version), the
    // limits (a file's size, 500 MiB as the backend checks it, said in the decimal MB the app
    // shows sizes in; and the length of all the files together), and what makes the best voice.
    drop: "Drop audio files here",
    choose: "Choose files",
    /** The file dialog's name for the kinds it offers. */
    fileType: "Audio",
    kinds: "MP3, WAV, FLAC or OGG (Vorbis), up to 524 MB a file and 30 minutes in all.",
    advice: "1 to 2 minutes of clear speech by one person, with no music, makes the best voice.",
    files: "Files",
    /** On a file while it is read, and why Next waits meanwhile. */
    reading: "Reading…",
    readingAll: "Reading the files…",
    /** A dropped file of a kind the app does not read: listed with why, and never sent. */
    notAudio: "This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).",
    /** A dropped Opus file (phone and chat voice notes): Opus sound is not read. The backend
     *  says the same of one it is given (`errors::FILE_OPUS`). */
    notOpus: "Opus files can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).",
    remove: "Remove",
    /** Under the files: how much speech they hold. "31 seconds of speech found." */
    speechFound: (seconds: number) => {
      const whole = Math.max(0, Math.floor(seconds));
      if (whole < 60) return `${whole === 1 ? "1 second" : `${whole} seconds`} of speech found.`;
      const minutes = Math.round(whole / 60);
      return `About ${minutes === 1 ? "1 minute" : `${minutes} minutes`} of speech found.`;
    },
    /** Why Next is off; and between 5 and 10 seconds of speech, a quiet hint (Next is on). */
    noFiles: "Add an audio file first.",
    tooLittleSpeech: "The files need at least 5 seconds of speech in all.",
    /** Short: the advice above already says how much is best. */
    moreSpeech: "More speech makes a better voice.",
    tryAgain: GET_MODELS.retry,
    // 2. Choose the clip: the waveforms, their parts, and the total against the limit.
    chooseIntro:
      "The clearest speech is picked for you. Drag a part's ends or its middle to change it, or drag across a waveform to add a part.",
    /** Read out with each part and each of its ends: the keyboard's way. */
    keys: "Arrow keys move it by a tenth of a second. Delete removes it.",
    part: (n: number) => `Part ${n}`,
    partStart: (n: number) => `Start of part ${n}`,
    partEnd: (n: number) => `End of part ${n}`,
    removePart: (n: number) => `Remove part ${n}`,
    /** Where a part is in its file, read out: "0:03.2 to 0:12.6". */
    span: (from: string, to: string) => `${from} to ${to}`,
    addPart: "Add a part",
    /** Beside *Add a part* while it is off: the parts are at the backend's limit, or no free
     *  stretch of a second is left in the file. */
    partsFull: "At most 15 parts.",
    noRoom: "No free second left for another part.",
    /** What the reference keeps of the parts, against the limit: "9.4 of 15 seconds picked".
     *  The backend measures it (Task RW3): the quiet at the reference's two ends is cut. */
    picked: (seconds: string) => `${seconds} of 15 seconds picked`,
    tooLong: "Pick at most 15 seconds of speech.",
    tooShort: "Pick at least 5 seconds of speech. Quiet at the start and end is not counted.",
    /** Beside Next while the parts as they are now are measured. */
    measuring: "Measuring the parts…",
    play: "Play the reference",
    // 3. Name and confirm.
    name: "Name",
    /** Under the name, always: its rules. As the person types, the rule it breaks is said
     *  beside Save. */
    nameRules: 'Used in "Name:" lines. 1 to 40 characters, no colon.',
    nameTaken: (name: string) => `You already have a voice called ${name}.`,
    nameColon: "A name can't have a colon in it.",
    /** Asked when the dialog is closed with parts picked or a name typed. */
    confirmClose: "Close without making the voice? The parts you picked and the name are not kept.",
    nameLong: (n: number) => `At most 40 characters. This has ${n}.`,
    /** Why Save is off: no name; the statement not shown (it could not be read); no tick. */
    needName: "Name the voice first.",
    language: "Language",
    notSet: "Not set",
    consentLoading: "Getting the statement…",
    needConsent: "The statement has to be shown first.",
    needTick: "Tick the box to confirm.",
    saving: "Making the voice…",
    // After Save: the voice is made; a sample is spoken with a model that clones, or the two
    // suggested ones are offered when none is installed.
    made: (name: string) => `${name} is ready.`,
    madeNote: "It is saved on this computer with your other voices.",
    /** The sentence the sample speaks. */
    sampleText: "Hello. This is my new voice, made from my own recording.",
    speaking: (model: string) => `Speaking a sample with ${model}…`,
    playSample: "Play the sample",
    sampleFailed: "The voice was made, but the sample could not be spoken.",
    needCloner: "To hear it, get a model that clones voices.",
    useIt: "Use this voice",
    done: "Done",
    /** Beside "Nothing made yet." with a model that clones and no voice of the person's. */
    offer: "This model can copy a voice from a recording of your own.",
  },
  /** The person's voices (Task W3): in Voice from the voice picker's *Manage voices*, and in
   *  Settings later. Each with *Play* (its reference), *Rename* and *Delete*. */
  voices: {
    title: "Your voices",
    none: "No voices yet.",
    noneHint: "Make one from a recording of your own.",
    play: "Play",
    rename: "Rename",
    /** The name's box while it is renamed, read out. */
    newName: (name: string) => `New name for ${name}`,
    save: "Save",
    cancel: "Cancel",
    delete: "Delete",
    confirmDelete: (name: string) =>
      `Delete ${name}? Its recording is removed from this computer. Clips made with it stay, marked "voice deleted".`,
  },
  /** Get models' search (Task W5, design 6.3), as Studio's: it asks only on Search or Enter. Why
   *  it could not ask (Hugging Face limiting requests, or not reached) is the backend's words. */
  search: {
    label: "Search Hugging Face for voice models",
    // Short enough not to be cut at 720 wide (0.3.0 VP2); the field's name says where it searches.
    placeholder: "Search voice models",
    search: GET_MODELS.search,
    sends: GET_MODELS.searchSends,
    results: GET_MODELS.results,
    searching: GET_MODELS.searching,
    /** A search that found nothing, shown and said (Task WW4: with the words searched for, so a
     *  search asked again is said again). */
    none: (query: string) => `No voice models found for “${query}”.`,
    /** Said to a screen reader as a search's results come (Task WW3, R3-24), with the words
     *  searched for (Task WW4). */
    found: (n: number, query: string) => (n === 1 ? `1 voice model found for “${query}”.` : `${n} voice models found for “${query}”.`),
    tryAgain: GET_MODELS.retry,
  },
  /** The verdict on a voice model, read from its two files' headers (design 6.3): "Works in
   *  Voice" with what it does, joined by `joiner`; a family the engine lists but this app has not
   *  run; one that cannot run, with its reason; and a result whose files are not read yet. */
  verdict: {
    works: "Works in Voice",
    joiner: " · ",
    clones: "Clones voices",
    builtIn: "Built-in voices",
    oneVoice: "One voice",
    untried: "Should work in Voice · not tried yet",
    untriedTip:
      "The voice engine lists this kind of model, but this app has not run one yet. If it fails, the engine's own words are shown.",
    cantRun: "Can't run in Voice",
    notChecked: "Not checked yet",
    notCheckedTip: "Its files have not been read yet. Open it to read them.",
    reasons: {
      noSpeechPart: "It has no speech part.",
      newerEngine: "It needs a newer version of the app. Check for updates.",
      songs: "It makes songs, not speech.",
      liveOnly: "It works only in live conversation.",
      noBackbone: "It has no model file to go with its speech part.",
      notRead: "Its files could not be read.",
    } satisfies Record<CantRunReason, string>,
  },
  /** A Hugging Face result's licence, as the repository names it. */
  result: {
    licence: (id: string) => `Licence: ${id}`,
    noLicence: "No licence named",
    /** A gated repository's card while whether a token is saved is not known yet (0.3.0 VP2). */
    gated: "Gated",
  },
  /** A model's page (Task W5): its pairs of files (a model file and its speech part), each with
   *  its size and fit here, and a warning for one that may not fit (a warning, never a refusal). */
  detail: {
    files: "Files",
    filesNote: "A model file and its speech part, downloaded together.",
    model: "Model file",
    speech: "Speech part",
    fit: {
      comfortable: LOCAL_FIT_WORDS.fits,
      tight: "Fits, but only just",
      tooBig: LOCAL_FIT_WORDS.notHere,
      unknown: "Fit not known",
    } satisfies Record<VoicePair["fit"], string>,
    tooBig: "This model may not fit this computer. It may fail or be very slow.",
    noPairs: "This repository has no model file and speech part to download together.",
    /** Under a gated repository's gate line, on the page of one that was not read (0.3.0 VP2). */
    gatedBody: "Its files are shown once Hugging Face lets this app read them.",
    /** Download's reason in the foot while a page read before is refused for want of a token:
     *  the line over the page says the whole sentence (Task VB). */
    needsToken: "Needs a Hugging Face token first.",
    tryAgain: GET_MODELS.retry,
  },
  /** *Add a model file* (Task W5): a voice model's two files from disk, picked together or one
   *  found beside the other, with the same verdict; outside the models folder, copied or used
   *  where they are. */
  add: {
    title: IMPORT.title,
    /** The file chooser's filter. */
    fileType: "Voice model",
    tooMany: "Choose one or two files: the model file and its speech part.",
    reading: "Reading the files…",
    found: "What was found",
    notFound: "Not found",
    mode: IMPORT.mode,
    copy: "Copy into the models folder",
    inPlace: IMPORT.inPlace,
    add: IMPORT.add,
    adding: "Adding…",
    copying: IMPORT.copying,
    done: IMPORT.done,
    finish: IMPORT.finish,
    cancel: IMPORT.cancel,
    chooseOther: "Choose other files",
    useIt: STUDIO_DOWNLOADS.useIt,
  },
  /** A sound's own button (the reference, a voice, the sample): Stop while it plays, and why it
   *  could not be played. */
  sound: {
    stop: "Stop",
    cantPlay: "The sound could not be played.",
  },
  /** On the banner when what Voice has saved could not be read: reads it again. */
  tryAgain: GET_MODELS.retry,
} as const;

/** Read aloud in chat (Task W4, design 6.6): the speaker button after Copy on a reply, in its
 *  three states; what a reply is read as; and why it could not be read. */
export const READ_ALOUD = {
  read: "Read aloud",
  /** While the engine starts and the first sentence is made. */
  starting: VOICE.clip.starting,
  stop: "Stop reading",
  /** Under the reply while it waits for a clip being made in Voice with another voice model to
   *  have all its pieces (Task RW1). */
  behindClip: "Waiting for the clip being made in Voice to finish.",
  /** Shown in Voice, opened by the button while no voice model is installed. */
  noModel: "Get a voice model to read replies aloud.",
  openVoice: "Open Voice",
  nothing: "This reply has no words to read aloud.",
  cantPlay: VOICE.sound.cantPlay,
  tryAgain: GET_MODELS.retry,
  /** Read in place of a block that makes no sense spoken (design 6.6: "plain text"). */
  codeBlock: "Code block.",
  table: "Table.",
  /** Read in place of a bare address with no site's name in it, such as "http://127.0.0.1:8080/x"
   *  (Task WW1); one with a name is read as that name ("example.com"). */
  link: "link",
} as const;

/** The first-run screen (ARCHITECTURE.md 6.3), which stands in for the whole app until it ends. */
export const FIRST_RUN = {
  /** Under a voice model file picked to chat with (Task WW1): Voice can't be reached from this
   *  screen, so its button ends first run and opens Voice at Get models. Task WW4: named for
   *  what it does, apart from the page's own "Skip for now" under it. */
  openVoice: "Open Voice instead",
  /** The banner's second line there (Task WW4), in place of the backend's "Get it in Voice.",
   *  which the button says: the chat waits. */
  chatLater: "You can set up the chat later in Settings.",
  /** A row's lead and details lines are `firstRunLead` and `firstRunDetails`, below. */
  /** Shown on a row only while another row is tested, so the contrast is true. */
  untestedRow: "not yet tested on real hardware",
  /** Said once under the list when no suggestion that fits has been tested. */
  untestedAll:
    "No suggestion has passed the tool-calling test on real hardware yet, so none is preselected automatically. Choose one above to download it.",
  /** The caption under the selected row's quote. */
  publisherQuote: "From the model's publisher",
  /** [0.5.0 B18.3] File import button, technical Details fold on the chosen row, and one-line
   *  closing note under the buttons. */
  fileButton: "Use a model file from this computer",
  details: "Details",
  afterLine:
    "Next: chat in Chat, make pictures in Studio, make speech in Voice. Models are always under the Models button.",
} as const;

/** A first-run row's lead: what the model is good for, then its download size
 *  ("Good for coding, using tools and long documents · 12.0 GB download"). At most three phrases. */
export function firstRunLead(goodAt: readonly string[], totalBytes: number): string {
  const words = goodAtWords(goodAt).slice(0, 3);
  const first = words.length ? `Good for ${joinWords(words)}` : "A chat model";
  return `${first} · ${formatBytes(totalBytes)} download`;
}

/** A first-run row's details line (0.5.0 B18.3): licence in words and whether it fits
 *  (quantization moved into the chosen row's Details fold). */
export function firstRunDetails(s: {
  quant?: string;
  license: string;
  fits: boolean;
  memoryNeeded: number;
  installed: boolean;
}): string {
  const parts = [
    licenseWords(s.license),
    s.fits ? "fits this computer" : `needs about ${formatBytes(s.memoryNeeded)} of memory`,
  ];
  if (s.installed) parts.push("already downloaded");
  return parts.join(" · ");
}

/** Settings → Voice (0.3.0 Task W4, design 6.7): the page after Studio. Opening it reads what
 *  is saved; each control sends its own change. Why a change was refused is the backend's words,
 *  said beside the control. */
export const VOICE_SETTINGS = {
  /** The default voice model and voice: what reading aloud speaks with, and Voice starts on. */
  defaults: "Model and voice",
  defaultsHelp: "Reading aloud in a chat speaks with these, and Voice starts with them.",
  model: "Default voice model",
  pickModel: VOICE.models.choose,
  noModel: "No voice model yet.",
  getModels: VOICE.getModels.title,
  voice: "Default voice",
  pickVoice: VOICE.picker.pick,
  oneVoice: VOICE.picker.oneVoice,
  noVoicesYet: VOICE.picker.noVoicesYet,
  notCloning: VOICE.composer.notCloning,
  pickVoiceFirst: VOICE.composer.pickVoice,
  reading: "Reading aloud",
  readAloud: "Read replies aloud",
  readAloudHelp: "Reads each new reply in the open chat aloud as it is written.",
  speed: "Read-aloud speed",
  speedHelp: "How fast replies play. The voice is made the same either way.",
  times: VOICE.player.times,
  engine: "Voice engine",
  keepLoaded: "Keep voice ready",
  keepLoadedHelp: "For a while after you last used Voice: it speaks sooner, but holds memory.",
  /** "1 minute", "5 minutes", "1 hour"; 0 keeps it loaded until the app quits. */
  minutes: (n: number) => (n === 0 ? "Until the app quits" : n === 60 ? "1 hour" : n === 1 ? "1 minute" : `${n} minutes`),
  runOn: "Where voice runs",
  runOnChoice: { auto: "Automatic", processor: "Processor only" },
  runOnHelp: {
    auto: "On the graphics card when it fits beside the chat model, else on the processor.",
    processor: "Slower, and leaves the graphics card to the chat model and Studio.",
  },
  folder: "Folder",
  folderIntro: "Clips and voices are kept in",
  /** The folder while none is chosen (`<home>/harnessUI/voice`). */
  defaultFolder: `${APP_NAME}/voice in your home folder`,
  changeFolder: STUDIO_SETTINGS.changeFolder,
  useDefault: "Use the default folder",
  /** Said once the folder is changed: what was made before keeps its files in the old folder
   *  (Task FW2), and deleting one there leaves its file (Task RW1) until the start-up sweep of
   *  that folder, which runs only when the app starts (Task RW4). */
  folderChanged:
    "New clips and voices go to the new folder. Those made before keep their files in the old one: they work again only when you change the folder back, and deleting one leaves its file there until the app starts with that Voice folder again.",
  yours: VOICE.voices.title,
  /** "No voices yet.", "1 voice", "2 voices". */
  count: (n: number) => (n === 0 ? VOICE.voices.none : n === 1 ? "1 voice" : `${n} voices`),
  manage: VOICE.picker.manage,
  make: VOICE.picker.make,
  // [0.5.0 A8.2] *How long a pause ends my turn*: how long Talk waits in quiet before it sends what
  // was said. A section of its own, named as the panel is (`TALK.panel`).
  talk: "Talk",
  talkPause: "How long a pause ends my turn",
  talkPauseHint: "Short sends sooner; Long waits for you to think.",
  talkPauseShort: "Short",
  talkPauseNormal: "Normal",
  talkPauseLong: "Long",
} as const;

/** Speaking instead of typing (0.4.0, roadmap B2): the microphone button in the chat box and in
 *  Voice, the hold-to-talk keys, *Turn into text* on an audio file attached in the chat, and the
 *  speech model's card in Voice → Get models. The backend's own errors keep their words
 *  (src-tauri/src/dictate/errors.rs); these are the webview's. */
export const DICTATE = {
  button: {
    speak: "Speak instead of typing",
    stop: "Stop and turn into text",
    working: "Turning your speech into text",
    /** [0.5.0 B4.1] Word drawn beside the mic in a wide box, and the accessible names in each
     *  phase so voice control ("Click Dictate") and screen readers match what is on screen. */
    word: "Dictate",
    name: "Dictate: speak instead of typing",
    nameStop: "Dictate: stop and turn into text",
    nameWorking: "Dictate: turning your speech into text",
  },
  /** The button's tooltip: the keys to hold. */
  shortcut: (mac: boolean) => `Hold ${mac ? "⌘ Shift Space" : "Ctrl Shift Space"} to speak`,
  /** The keyboard shortcut sheet's row. */
  shortcutRow: "Hold to speak instead of typing",
  /** Under the box while it records: "Listening... 0:07". */
  listening: (time: string) => `Listening... ${time}`,
  listeningHint: "Click again, or let go of the keys, to finish. Esc throws it away.",
  turning: "Turning your speech into text...",
  /** After the words land in the box. */
  checkIt: "Typed from your voice. Check it before you send.",
  limit: "Stopped at 5 minutes. Turning what you said into text.",
  needModel: (size: string) =>
    `To speak instead of typing, the app needs its speech model (${size}, free, one time). Voices in Voice let the app talk; this lets it hear you. After that it works with no internet, and your voice stays on this computer.`,
  /** The button beside `needModel`: downloads the speech model here. */
  getModel: "Get the speech model",
  /** `needModel` while no speech model is offered (the catalog has none this build can use). */
  noOffer: "Speaking instead of typing needs a speech model, and none is offered right now. Update the app and try again.",
  downloading: "The speech model is downloading. Try again once it is done.",
  /** The line while *Get the speech model* downloads it; the percent when it is known. */
  gettingModel: (percent: number | null) =>
    percent === null ? "Getting the speech model..." : `Getting the speech model... ${percent}%`,
  /** The line while the downloaded files are checked (instead of 100%). */
  checkingModel: "Checking the speech model...",
  /** The line while its download is paused; `resume` beside it goes on with it. */
  modelPaused: (percent: number | null) =>
    percent === null ? "The speech model's download is paused." : `The speech model's download is paused at ${percent}%.`,
  resume: "Resume",
  /** The line when its download failed (`why`: the error's message and next step); `tryAgain`
   *  beside it asks for it again. */
  getModelFailed: (why: string) => (why === "" ? "The speech model didn't download." : `The speech model didn't download. ${why}`),
  tryAgain: "Try again",
  /** The line once the speech model is on this computer. */
  ready: "The speech model is ready. Press the mic to speak.",
  denied: (mac: boolean) =>
    mac
      ? "harnessUI can't use the microphone. Allow it in System Settings > Privacy & Security > Microphone, then try again."
      : "harnessUI can't use the microphone. Allow it in Settings > Privacy & security > Microphone, then try again.",
  noMicrophone: "No microphone found. Plug one in and try again.",
  micBusy: "Another app is using the microphone. Close it there and try again.",
  micFailed: "The microphone didn't start. Try again.",
  dismiss: "Dismiss",
  /** An audio file attached in the chat box. */
  file: {
    /** The Attach button's tooltip, now that it takes audio too. */
    attachTitle: "Attach images, PDFs, text files or audio",
    turnIntoText: "Turn into text",
    working: "Turning into text...",
    remove: (name: string) => `Remove ${name}`,
    tooBig: (name: string) => `${name} is larger than 32 MB.`,
    tooMany: (max: number) => `${max} audio files at most. The rest were not added.`,
  },
  /** The speech model's card in Voice → Get models. */
  card: {
    title: "Speak instead of typing",
    intro: "Lets you speak instead of typing, in the chat and in Voice. Free, and it works with no internet once it is downloaded.",
    from: VOICE.card.from,
    download: VOICE.card.download,
    installed: VOICE.card.installed,
    remove: "Remove",
    removeQuestion: "Remove the speech model? Speaking instead of typing stops working until you download it again.",
  },
} as const;

/** The shared controls in `src/components/ui`. */
export const UI = {
  close: "Close",
} as const;

/** What the app says when part of a screen could not be drawn (0.2.1: the error boundaries,
 *  `src/components/ErrorBoundary.tsx` and `CrashNotice.tsx`). The whole window's notice first,
 *  then a panel's smaller one, which keeps the rest of the app working. */
export const CRASH = {
  title: "Something went wrong drawing this screen",
  safe: "Your saved chats, models and downloads are safe.",
  next: `Try again, or reload ${APP_NAME} if this keeps happening.`,
  /** After a Try again that failed. */
  nextAgain: `It happened again. Reload ${APP_NAME} to start this window afresh.`,
  tryAgain: "Try again",
  reload: `Reload ${APP_NAME}`,
  details: "Details",
  /** A panel's notice: "This model's page couldn't be shown." */
  panel: (what: string) => `${what} couldn't be shown.`,
  panelNext: "Something went wrong drawing it. The rest of the app still works.",
  /** A panel's notice after a Try again that failed (it then offers Reload too). */
  panelAgain: "It went wrong again. The rest of the app still works.",
  /** Studio's own way out: leaves Get models and a model's page, back at the results. */
  backToStudio: "Back to Studio",
  /** Voice's own way out: leaves Get models, back at the clips. */
  backToVoice: "Back to Voice",
  /** What each panel with its own notice is called in it. */
  where: {
    studio: "Studio",
    chat: "This chat",
    workbench: "The side panel",
    detail: "This model's page",
    sheet: "The model list",
    settings: "This page of Settings",
    voice: VOICE_NAV.name,
  },
} as const;

// 0.5.0 (E10.1): Copy details, in the crash box's Details and in the error banner. "Copied" shows
// for 1.5 seconds after the text is on the clipboard.
export const COPY_DETAILS = {
  label: "Copy details",
  done: "Copied",
} as const;

// 0.4.0 (A5): Settings -> General -> Notifications. The system notices themselves are made in
// Rust (src-tauri/src/attention.rs) and never reach the page.
export const NOTIFY_WORDS = {
  heading: "Notifications",
  label: "Tell me when something finishes",
  help: "While harnessUI is behind other windows, a small notice says when a picture, a video or a download is ready, and when something is waiting for your approval. The notice never shows your chats, prompts or file names. Nothing is sent anywhere.",
} as const;

// 0.5.0 (E8.3): Settings -> Browser, when the browser downloaded for the agent is older than the one
// this app comes with (a Mac only: that is where the download is offered). The line gives both
// version numbers; one button downloads the new one, the old one is removed once that has finished
// and no browser is running.
export const OLD_BROWSER = {
  line: (installed: string, pinned: string) =>
    `The agent's browser is out of date (version ${installed}; this app comes with ${pinned}).`,
  download: "Download the new version",
  downloading: "Downloading…",
  done: "The new browser is ready.",
} as const;

/** The terminal card's button that ends one command (0.4.0 A6). */
export const COMMAND_WORDS = {
  kill: "Stop this command",
  stopping: "Stopping…",
  killTip: "Ends only this command. The reply goes on and is told you stopped it.",
  stoppedByYou: "Stopped by you",
} as const;

/** What the search services are called: as the app names them in a failed search's first line
 *  (`ProviderKind::label` in crates/search). */
export const SEARCH_SERVICE_NAME = {
  duckduckgo: "DuckDuckGo",
  brave: "Brave Search",
  tavily: "Tavily",
  searxng: "SearXNG",
} as const;

/** Under a search card whose service turned the search away (0.4.0 A6). */
export const SEARCH_FALLBACK = {
  lead: "Try another search service:",
  button: (name: string) => `Use ${name}`,
  done: (name: string) => `Searches now go to ${name}. Ask again to search with it.`,
  none: "No other search service is set up. Add a key or a SearXNG address in Settings.",
  openSettings: "Open search settings",
  failed: "The search service could not be changed. Try again, or change it in Settings.",
} as const;

/** [0.4.0 B1] Undoing what a reply changed in files ("Undo file changes" under the reply). */
export const UNDO = {
  summary: (n: number) => (n === 1 ? "This reply changed 1 file" : `This reply changed ${n} files`),
  button: "Undo file changes",
  title: "Undo this reply's file changes?",
  intro: "These files go back to how they were before this reply:",
  created: "Made by this reply. It goes to the Trash.",
  edited: "Changed by this reply. The earlier version comes back.",
  deleted: "Deleted by this reply. It comes back.",
  noCopy: "No copy was kept, so this one can't be undone.",
  commands: "Commands this reply ran can't be undone here.",
  confirm: "Undo changes",
  keep: "Keep changes",
  undone: "File changes undone",
  /** One line after an undo: "Put back 2 files. Moved 1 to the Trash. Left 1 alone: it changed after this reply." */
  report: (r: UndoReport): string => {
    const files = (n: number) => (n === 1 ? "1 file" : `${n} files`);
    const parts: string[] = [];
    if (r.restored.length > 0) parts.push(`Put back ${files(r.restored.length)}.`);
    if (r.removed.length > 0) parts.push(`Moved ${r.removed.length} to the Trash.`);
    const left = r.skipped.filter((s) => s.why !== "alreadyUndone");
    if (left.length > 0) {
      const why = [...new Set(left.map((s) => UNDO.skipped[s.why]))].join("; ");
      parts.push(`Left ${left.length} alone: ${why}.`);
    }
    return parts.join(" ");
  },
  skipped: {
    changedSince: "it changed after this reply",
    noCopy: "no copy was kept",
    copyMissing: "its saved copy is gone",
    alreadyUndone: "already undone",
    failed: "it could not be written",
  },
  othersOnly: (n: number) => (n === 1 ? "This reply moved or deleted 1 item" : `This reply moved or deleted ${n} items`),
  folderDeleted: "Folder moved to the Trash. Restore it from the Trash.",
  moved: "Moved. Move it back yourself.",
  // [0.5.0 B8.1]
  changed: (n: number) => (n === 1 ? "1 file changed" : `${n} files changed`),
  undoneShort: "Undone",
  redo: "Redo",
  changedSinceUndo: "it changed after the undo",
  redoReport: (r: UndoReport): string => {
    const files = (n: number) => (n === 1 ? "1 file" : `${n} files`);
    const parts: string[] = [];
    if (r.restored.length > 0) parts.push(`Put back ${files(r.restored.length)}.`);
    if (r.removed.length > 0) parts.push(`Moved ${r.removed.length} to the Trash.`);
    const left = r.skipped.filter((s) => s.why !== "alreadyUndone");
    if (left.length > 0) {
      const names = left.map((s) => s.path.split(/[/\\]/).pop() ?? s.path).join(", ");
      const why = [
        ...new Set(
          left.map((s) => (s.why === "changedSince" ? UNDO.changedSinceUndo : UNDO.skipped[s.why])),
        ),
      ].join("; ");
      parts.push(`Left ${names} alone: ${why}.`);
    }
    return parts.join(" ");
  },
  viewChanges: "View changes",
  notText: "This file is not text, so its changes can't be shown.",
  // [0.5.0 B8.4]
  diffTitle: "Changes in this reply",
  close: "Close",
  diffChanged: "This file changed after the reply, so its changes can't be shown.",
  diffNoCopy: "No copy of this file was kept, so its changes can't be shown.",
  diffTooLarge: "This file is too large to show its changes.",
  diffCut: "Only the start of the changes is shown.",
} as const;

/** [0.4.0 B1] The question before Regenerate or Edit and resend runs again over a reply that
 *  changed files. */
export const AGAIN = {
  titleRegenerate: "Run this reply again?",
  titleEdit: "Send the edited message?",
  bodyRegenerate:
    "The reply you are replacing changed files on this computer. Running again does not undo that.",
  bodyEdit:
    "The replies after this message changed files on this computer. Sending the edit does not undo that.",
  filesIntro: (n: number) => (n === 1 ? "1 file it changed:" : `${n} files it changed:`),
  othersIntro: "Folders it deleted or things it moved:",
  commands: (n: number) =>
    n === 1
      ? "It also ran 1 command, which can't be undone here."
      : `It also ran ${n} commands, which can't be undone here.`,
  tip: "To put the files back first, cancel and use Undo file changes under the reply.",
  runRegenerate: "Run again",
  runEdit: "Send edit",
  cancel: "Cancel",
} as const;

/** [0.4.1] Talk mode: the talk panel's one line (store/talk.ts), what Talk needs before it
 *  starts, and why it paused. The microphone's errors keep `DICTATE`'s words. */
export const TALK = {
  /** What it is doing, one at a time. */
  checking: "Getting ready...",
  listening: "Listening",
  hearing: "Hearing you",
  turning: DICTATE.turning,
  thinking: "Thinking...",
  speaking: "Speaking",
  waiting: "Waiting for you to answer on screen",
  /** [0.5.0 A8.1] Shown in place of the line for 2.5 s when Talk dropped words it heard as likely
   *  made up (store/talk.ts). Shown on screen, never spoken. */
  notCaught: "I didn't catch that",
  /** [0.5.0 A8.3] Shown once under the panel's line the first time Talk starts on this computer. */
  headphonesTip: "Headphones work best. With speakers, speak up to interrupt.",
  /** [0.5.0 B5] Heading shown when Talk is paused; the pause sentences below no longer repeat it. */
  pausedTitle: "Paused",
  paused: "Tap the circle to talk again.",
  /** After 60 seconds with nothing said: the microphone is let go. */
  pausedIdle: "Tap the circle to talk again.",
  /** What Talk needs before it starts (the panel lists each, with its size). */
  needs: "Talk needs a few things first.",
  needSpeech: (size: string | null) =>
    size === null ? "The speech model, to hear you." : `The speech model, to hear you (${size}).`,
  needVoice: (size: string | null) =>
    size === null ? "A voice model, to answer aloud." : `A voice model, to answer aloud (${size}).`,
  needChat: "A chat model for this chat.",
  /** No speech model is offered for this build. */
  noSpeechOffer: DICTATE.noOffer,
  /** No voice model is suggested to download. */
  noVoiceOffer: "Get a voice model in Voice.",
  /** Why it paused. `why` is the engine's or the app's own words. [0.5.0 B5] */
  heardFailed: (why: string) => `Your speech could not be turned into text. ${why}`.trim(),
  /** Turning the speech into text did not answer in time (60 s). [0.5.0 B5] */
  turningTimeout: "Turning your speech into text took too long. Tap the circle to try again.",
  sendFailed: (why: string) => `The message was not sent. ${why}`.trim(),
  replyFailed: (why: string) => `The reply stopped. ${why}`.trim(),
  voiceFailed: (why: string) => `The reply could not be read aloud. ${why}`.trim(),
  /** A reply was still being written (one Talk did not send) when Talk had words to send. [0.5.0 B5] */
  busy: "A reply is still being written. Wait for it, then tap the circle.",
  /** After a pause line, when the words heard were not sent and were put in the chat box, which
   *  shows them once Talk ends (re-review N-2). */
  wordsKept: "Your words are in the chat box.",
  /** The microphone's own failures, in `DICTATE`'s words. [0.5.0 B5] */
  micFailed: (why: string) => why,
  /** The chat box's Talk button: its name and tooltip (T5), and its wide-box word (B4.1). */
  button: "Talk with the model",
  word: "Talk",
  /** The talk panel: its name for a screen reader, End, and the hint under it: Esc, and what a
   *  tap on the circle does now (interrupts the reply, or starts again). */
  panel: "Talk",
  end: "End",
  hint: "Esc to end",
  hintInterrupt: "Esc to end · Tap the circle to interrupt the reply",
  hintAgain: "Esc to end · Tap the circle to talk again",
  /** The circle's name while a tap interrupts the reply, and while a tap starts again. */
  interrupt: "Interrupt",
  again: "Talk again",
  /** A need's button: the speech model and the voice model download in place; the chat model is
   *  chosen in the model picker; with no voice model to suggest, Voice's Get models opens. */
  download: "Download",
  chooseModel: MODEL_PICKER.choose,
  /** [0.5.0 B5] Fix buttons on the paused Talk panel. */
  loadModel: "Load model",
  tryAgain: "Try again",
  /** The chat's model is chosen but not loaded (unloaded, another model loaded): load it, as the
   *  header's Load does. Its load failed: choose another, or load it again. */
  load: "Load",
  chooseOrLoad: "Choose or load a model",
  openVoice: "Open Voice",
  /** [0.5.0 A10] Under the Talk panel's line while the chat is in Full access: Talk sends what it
   *  hears without a check, and nothing asks before a command runs. */
  fullAccessWarning: "Full access is on: what Talk hears can run commands without asking.",
  /** [0.5.0 A10] Under the Talk panel's line while the chat is in Allow all. */
  allowAllWarning: "Allow all is on: what Talk hears can change files and run most commands without asking.",
  /** [0.5.0 A10] The button beside either warning: puts this chat back in Ask first. */
  askFirstHere: "Ask first for this chat",
  /** [0.6.0 D7.3] Screen-reader label for the partial live words shown under the circle. */
  liveWordsLabel: "Words heard so far",
} as const;

/** [0.5.0 B1] The chat header in a narrow window: one row, the rest in More. */
export const HEADER = {
  more: "More for this chat",
  /** B2.2 gives the wide Tools chip the same words. */
  tools: (n: number | null) => (n !== null && n > 0 ? `Tools (${n})` : "Tools"),
  toolsUnavailable: "Tools (unavailable)",
  folder: (name: string) => `Folder: ${name}`,
  chooseFolder: "Choose a folder…",
  thinking: (word: "on" | "off" | "low") => `Thinking ${word}`,
  systemPrompt: "System prompt…",
  panel: "Panel beside the chat",
  /** The approval chip's name when it shows only its icon. */
  approvalAskFirst: "Approval mode: Ask first",
  status: {
    /** The popover's name. */
    title: "Model status",
    ready: "Model ready",
    readyNote: "Model ready, with a note",
    loading: (pct: number | null) => (pct === null ? "Loading" : `${pct}%`),
    loadingName: (pct: number | null) => (pct === null ? "Loading the model" : `Loading the model, ${pct}%`),
    failed: "Didn't load",
    cantOpen: "Can't open",
    notLoaded: "Not loaded",
    unloading: "Unloading",
    waiting: "Waiting",
    /** An endpoint chat's chip, which holds only the meter. */
    memory: "How much it can remember",
  },
} as const;

/** [0.5.0 C2] Export a chat and export all chats (step 1). The `file` words are written into the
 *  exported files; the app sends them to chat_export.rs with each export. */
export const EXPORT_WORDS = {
  menuItem: "Export chat…",
  title: "Export this chat",
  titleAll: "Export all chats",
  format: "Format",
  markdown: "Markdown",
  markdownHint: "A text file that most apps open.",
  webPage: "Web page",
  webPageHint: "One file that opens in any browser, without the internet.",
  pdf: "PDF",
  pdfHint: "Opens the page so you can print it. Choose Save as PDF there.",
  attachments: "Include attached files and artifacts",
  reasoning: "Include the model's thinking",
  tools: "Include tool details",
  toolsHint: "One line for each tool the model used.",
  export: "Export…",
  chooseFolder: "Choose a folder…",
  cancel: "Cancel",
  close: "Close",
  saved: (path: string) => `Saved to ${path}`,
  browserOpened: "Your browser opened the chat. Print it from there to save a PDF.",
  sectionTitle: "Your chats and data",
  exportAll: "Export all chats…",
  exportAllHint: "Saves every chat as a file you can open anywhere.",
  exportingAll: (done: number, total: number) => `Saving chats: ${done} of ${total}`,
  exportedAll: (n: number, folder: string) =>
    n === 1 ? `Saved 1 chat to ${folder}.` : `Saved ${n} chats to ${folder}.`,
  exportAllFailed: (titles: string) => `These could not be saved: ${titles}.`,
  andMore: (n: number) => `and ${n} more`,
  noChats: "There are no chats to export yet.",
  file: {
    you: "You",
    assistant: "Assistant",
    thinking: "Thinking",
    tool: "Tool",
    sources: "Sources",
    artifacts: "Artifacts",
    model: "Model:",
    started: "Started",
    attached: "Attached:",
    notKept: "(no longer kept)",
    pictureTooBig: "Picture left out (too big):",
    appFolder: "(the app's folder)",
    untitled: "Chat",
    allFolder: "harnessUI chats",
  },
  // [0.5.0 C2.6]
  backup: "Back up my data…",
  backupTitle: "Back up your data",
  backupHint: "One file with your chats, the files attached to them and your voices.",
  backupNote: "This file holds your chats and voices without a password. Keep it somewhere private.",
  backupLeavesOut:
    "Downloaded models, imported skills and saved keys (in your system's keychain) are not in the backup. You may need to add keys again after restoring.",
  includeGallery: (size: string | null) =>
    size ? `Include Studio pictures and videos (${size})` : "Include Studio pictures and videos",
  save: "Save backup…",
  backingUp: (pct: number) => `Backing up… ${pct}%`,
  backedUp: (path: string, size: string) => `Saved backup (${size}) to ${path}.`,
  missing: (n: number) =>
    n === 1
      ? "1 file was missing and is not in the backup."
      : `${n} files were missing and are not in the backup.`,
  restore: "Restore from a backup…",
  restoreTitle: "Restore from a backup",
  restoreSummary: (date: string, version: string, chats: number, voices: number) =>
    `Backup from ${date} (version ${version}): ${chats === 1 ? "1 chat" : `${chats} chats`}, ${voices === 1 ? "1 voice" : `${voices} voices`}.`,
  withGallery: "Studio pictures and videos are included.",
  restoreAsk:
    "Restore this backup? Your chats, voices and Studio history are replaced by the ones in the backup, and the app restarts. Instructions for every chat and most settings stay as they are. A copy of what you have now is kept next to it.",
  restoreSafety:
    "For safety, tool servers that differ from yours come back turned off and without saved keys, pages made in chats wait until you allow their scripts, and the model only gets folders already approved on this computer. Only restore a backup you made yourself.",
  restoreButton: "Restore and restart",
  restoreTooNew:
    "This backup was made by a newer version of harnessUI. Update harnessUI first, then restore it.",
  restoreBroken: "This file is not a valid harnessUI backup or it is damaged.",
  restoreBusy: "Wait until the reply, Studio, Voice and downloads have finished, then restore.",
  preparing: (pct: number) => `Getting the backup ready… ${pct}%`,
  backupBusy: "A backup or restore is already running.",
  restoreSpace: (size: string) =>
    `There isn't enough free space to restore this backup. It needs ${size}.`,
  chooseAgain: "Choose the backup again.",
  voiceFolderMissing: "The Voice folder's drive isn't connected. Connect it, then restore.",
} as const;

/** [0.6.0 C17] "How it answers" in a local model's settings. */
export const ANSWER_STYLE = {
  heading: "How it answers",
  sliderLabel: "Answer style",
  precise: "Precise",
  creative: "Creative",
  avoidRepeating: "Avoid repeating",
  avoidRepeatingHint: "Nudges the model away from repeating the same words or phrases.",
  reset: "Reset",
  fromMaker: (v: number) => `Recommended by the model's maker: ${v}`,
  fromModel: (v: number) => `Model's own default: ${v}`,
  fromProfile: (v: number) => `Set by Model check: ${v}`,
  notSet: "Not set: the model's own default is used.",
  yourChoice: (v: number) => `Your choice: ${v}`,
} as const;

/** [0.6.0 C18] The chat header's Thinking menu and how long a reply thought. */
export const THINKING_HEADER = {
  button: (level: string) => `Thinking: ${level}`,
  off: "Off",
  low: "Low",
  short: "Short",
  medium: "Medium",
  long: "Long",
  modelSetting: "Model's setting",
  thinking: "Thinking",
  thoughtFor: (ms: number | null | undefined): string => {
    if (ms === null || ms === undefined || ms < 0) return "Thinking";
    if (ms < 1000) return "Thought for a moment";
    const totalSec = Math.round(ms / 1000);
    if (totalSec < 60) return totalSec === 1 ? "Thought for 1 second" : `Thought for ${totalSec} seconds`;
    const min = Math.floor(totalSec / 60);
    const sec = totalSec % 60;
    return sec === 0 ? `Thought for ${min} min` : `Thought for ${min} min ${sec} s`;
  },
} as const;

/** [0.6.0 C16] Editing a selected part of an artifact from its source view. */
export const ARTIFACT_EDIT = {
  save: "Save as new version",
  discard: "Discard changes",
  keysHint: "Tab indents. Press Escape, then Tab, to leave the box.",
  barLabel: "Change selected text",
  changeThis: "Change this…",
  changePlaceholder: "What should change?",
  send: "Send",
  cancel: "Cancel",
  shorter: "Shorter",
  simpler: "Simpler",
  fixMistakes: "Fix mistakes",
  translateTo: "Translate to…",
  translatePlaceholder: "Another language",
  unsaved: "Save or discard your edits first.",
  noTools: "This model can't change artifacts.",
  tooLong: "Select less text to change it this way.",
  busy: "Wait for the reply to finish.",
  message: {
    header: (title: string, id: number) => `In artifact "${title}" (id ${id}), change only this selected part:`,
    lineNotUnique: (n: number) =>
      `(It starts on line ${n}. The same text appears elsewhere too, so put a little of the text around it in old_text.)`,
    useUpdateArtifact: "Use update_artifact with old_text so only this part changes.",
    instruction: {
      shorter: "Make this part shorter while keeping its meaning.",
      simpler: "Rewrite this part in simpler, clearer words.",
      fixMistakes: "Fix any spelling, grammar, or other mistakes in this part.",
      translate: (language: string) => `Translate this part into ${language}.`,
    },
  },
} as const;

/** [0.6.0 E6.4] Settings → What this app contacted. */
export const NETWORK_CONTACTS = {
  tab: "What this app contacted",
  title: "What this app contacted",
  intro:
    "Every time harnessUI tried to reach another computer since it started. Only the time, reason and server address are kept, in memory only — never what was sent, never paths or keys, and cleared when you quit.",
  columns: {
    when: "When",
    why: "Why",
    address: "Address",
  },
  refresh: "Refresh",
  empty: "Nothing has left this computer since harnessUI started.",
  outside:
    "Not in this list: the agent's browser, git commands, the update download, external MCP server programs, and terminal commands.",
  reason: {
    ModelSearchAndDownload: "Searching for or downloading a model",
    BackendDownload: "Downloading a graphics engine",
    CatalogRefresh: "Refreshing the model list",
    UpdateCheck: "Checking for updates",
    RemoteEndpoint: "Chatting with an endpoint",
    RemoteMcpServer: "Talking to a remote MCP server",
    LocalEndpointProbe: "Looking for Ollama or LM Studio",
    WebSearch: "Web search",
    ReadingSources: "Reading a web page or documentation",
    Studio: "Studio with a cloud endpoint",
    StudioOnThisComputer: "Studio, getting a model or its engine",
    Voice: "Voice, getting a voice model",
    SpeechModel: "Getting the speech model",
    ReverseEngineeringDownload: "Downloading reverse-engineering tools",
    AgentBrowserDownload: "Downloading the agent's browser",
    MyComputers: "My computers (paired on the same network)",
    MyComputersRelay: "My computers relay (use from anywhere)",
  } as Record<string, string>,
  relative: (atMs: number, nowMs: number = Date.now()): string => {
    const diffSec = Math.max(0, Math.round((nowMs - atMs) / 1000));
    if (diffSec < 45) return "Just now";
    const diffMin = Math.round(diffSec / 60);
    if (diffMin === 1) return "1 minute ago";
    if (diffMin < 60) return `${diffMin} minutes ago`;
    const diffHr = Math.round(diffMin / 60);
    if (diffHr === 1) return "1 hour ago";
    if (diffHr < 24) return `${diffHr} hours ago`;
    const diffDays = Math.round(diffHr / 24);
    return diffDays === 1 ? "1 day ago" : `${diffDays} days ago`;
  },
} as const;

/** [0.6.0 E4.2] Per-chat browser isolation, Keep sign-ins, and Clear saved sign-ins. */
export const BROWSER_CHATS = {
  settingsLine:
    "Each chat gets its own browser in memory, so cookies and sign-ins in one chat are never seen in another and are forgotten when the chat is deleted, the browser restarts or the app quits. It never sees your own browser's cookies, logins or history. Form submissions and leaving a site always ask.",
  keepLabel: "Keep sign-ins for this chat",
  keepHelp:
    "Off by default: this chat's browser forgets cookies and sign-ins when the chat is deleted, the browser restarts or the app quits. Turn on to use the saved profile on disk (shared only with other chats that turn this on).",
  savedHeading: "Saved sign-ins",
  savedHelp:
    "Only chats with Keep sign-ins for this chat turned on use the saved profile on disk. Clearing it signs those chats out and deletes only the app's own browser profile folder.",
  clearButton: "Clear saved sign-ins",
  clearing: "Clearing…",
  clearConfirm:
    "Clear saved sign-ins? This stops the agent's browser if it is running and deletes the app's saved browser profile folder (cookies and sign-ins kept by chats with Keep sign-ins on). Your own browser is not touched.",
  cleared: "Saved sign-ins were cleared.",
} as const;

/** [0.6.0 CN1.15] Every word shown by Connect Part 1 & Part 2 (Settings → My computers, pairing dialogs,
 *  model menu, chat header chip, host using bar, status corner, and computer failure messages). */
export const CONNECT = {
  tab: "My computers",
  title: "My computers",
  intro:
    "Use a model loaded on one of your computers from another on the same WiFi, or away from home when you switch on Use from anywhere. Your chats, files, tools and keys stay on the computer you sit at.",
  thisComputer: "This computer",
  nameLabel: "Name of this computer",
  nameEmpty: "Give this computer a name.",
  sharingSwitch: "Let my other computers use this computer's models",
  sharingHelp:
    "Off by default. Only computers you pair with can reach this one, encrypted, on the same network.",
  stateReady: "Ready on this network",
  stateOff: "Off",
  stateBlocked: "Blocked",
  allowRemoteLoad: "Let them choose which model is loaded here",
  allowRemoteLoadHelp:
    "Off by default. Paired computers can ask this one to load another of your installed chat models.",
  autoStopLabel: "Stop sharing after no use",
  autoStopHour: "1 hour",
  autoStopDay: "1 day",
  autoStopNever: "Never",
  keepAwake: "Keep this computer awake while sharing is on",
  keepAwakeHelp:
    "Prevents sleep while sharing is on. A sleeping computer can't be woken from another one.",
  pairedComputers: "Paired computers",
  nonePaired: "No computers paired yet.",
  pairButton: "Pair with another computer",
  canUseMine: "Can use this computer",
  iUseTheirs: "Use its models from here",
  remove: "Remove",
  removeConfirm: (name: string) =>
    `Remove ${name}? It will no longer be able to use this computer, and you won't be able to use its models until you pair again.`,
  removeConfirmButton: "Remove",
  cancel: "Cancel",

  routeLan: "on the same network",
  routeDirect: "over a direct connection",
  routeRelay: "through a relay",
  connectedLan: "Connected now · on the same network",
  connectedDirect: "Connected now · direct connection",
  connectedRelay: "Connected now · through a relay",
  connecting: "Connecting…",
  notConnected: "Not connected",
  unreachableShort: "Can't be reached",
  notSharingShort: "Sharing is off",
  notAllowedShort: "Not allowed",
  removedShort: "Removed on the other computer",
  newerShort: "Has a newer harnessUI",
  olderShort: "Has an older harnessUI",
  noModelShort: "No model loaded",

  pairTitle: "Pair with another computer",
  chooseShow: "Show a code on this computer",
  chooseShowHelp: "Let another computer use this one's models.",
  chooseJoin: "Scan or type the code from the other computer",
  chooseJoinHelp: "Use the other computer's models from here.",
  showSteps:
    "On your other computer, open Settings → My computers → Pair with another computer, then scan this picture, type the six numbers, or paste the copied code.",
  worksOnceFor: (time: string) => `Works once, for ${time} more.`,
  sameNetworkNote: "Both computers must be on the same network unless Use from anywhere is switched on.",
  codeExpired: "This code expired.",
  showNewCode: "Show a new code",
  scanTab: "Scan the picture",
  typeTab: "Type the numbers",
  scanLine1: "Hold the other computer's code in front of the camera.",
  scanLine2: "The camera is used only while this tab is open, and nothing is saved.",
  noCamera: "No camera was found on this computer. Type the six numbers or paste the code instead.",
  cameraDenied:
    "Camera access was denied. Allow the camera in system settings, or type the six numbers or paste the code instead.",
  nearbyLabel: "Computers showing a code on this network",
  nearbyEmpty: "No computer is showing a code on this network yet.",
  nearbyRefresh: "Look again",
  codeInputLabel: "Six-digit code",
  codeInputPlaceholder: "123 456",
  pairAction: "Pair",
  dontPairAction: "Don't pair",
  hostQuestion: (name: string) => `${name} wants to pair with this computer`,
  checkCodeLabel: "Check that both screens show this code",
  waitingForHost: (name: string) => `Waiting for ${name} to press Pair…`,
  pairedSuccess: (name: string) => `Paired with ${name}.`,
  done: "Done",

  refusalExpired: "This code expired. Show a new code and try again.",
  refusalWrong: "Those numbers didn't match. Check them and try again.",
  refusalUsed: "This code was already used. Show a new code to pair another computer.",
  refusalDeclined: "Pairing wasn't accepted on the other computer. Nothing was saved.",
  refusalTimedOut: "The other computer didn't answer in time. Try again.",
  refusalTooManyTries: "Too many wrong tries. The code closed — show a new one to try again.",
  refusalTooManyCodes: "You've opened many codes in the last hour. Wait a while before showing another.",
  refusalNotGenuine: (name: string) => `This doesn't look like ${name}. Nothing was saved.`,
  refusalUnreachable:
    "Couldn't reach the other computer. Check that both are on the same network and not behind a VPN.",
  newerCode:
    "This code comes from a newer harnessUI. Update this computer, or type the numbers instead.",
  tooManyComputers:
    "You've paired 16 computers, the most harnessUI keeps. Remove one before pairing another.",
  pairKeychain:
    "The system keychain didn't save the pairing, so nothing was kept. Unlock the keychain and pair again.",

  modelOnComputer: (model: string, computer: string) => `${model} — on ${computer}`,
  loadOnComputer: (computer: string) => `Load a model on ${computer}…`,
  loadOnComputerTitle: (computer: string) => `Load a model on ${computer}`,
  loadOnComputerEmpty: "No other chat models are installed there.",
  loadingModelOn: (model: string, computer: string) => `Loading ${model} on ${computer}…`,
  chipTooltip: (computer: string, routePhrase: string) =>
    `Thinking happens on ${computer}, ${routePhrase}. Your files, tools and chats stay on this computer.`,
  usingBar: (name: string) => `${name} is using this graphics card.`,
  usingBarStop: "Stop",
  usingBarStopped: "Sharing is off.",
  usingBarSwitchOn: "Switch on again",
  usedBy: (name: string) => `Used by ${name}`,
  queueWaiting: (computer: string) => `Waiting for ${computer} to finish another reply…`,
  loadedNotice: (guest: string, model: string) => `${guest} loaded ${model} on this computer.`,
  autoStoppedNotice: "Sharing switched off automatically after no paired computer used it.",

  endpointsManaged: "Managed in Settings → My computers.",
  otherAppsSeeMyComputers: "To use this computer from your other computers, see My computers.",
  tunnelKeyMissing:
    "This computer's key is missing from the keychain. Remove it in Settings → My computers, then pair again.",
  unreachableNext:
    "Wake it or open harnessUI there, then choose Regenerate. Or pick a model on this computer.",

  errUnreachable: (name: string) => `${name} can't be reached right now.`,
  errNotSharing: (name: string) =>
    `${name} has sharing switched off. Switch it on there in Settings → My computers.`,
  errNotAllowed: (name: string) =>
    `${name} isn't allowing this computer to use its models. Allow it there in Settings → My computers.`,
  errRemoved: (name: string) =>
    `${name} removed this computer. Pair again if you want to use it.`,
  errNewer: (name: string) =>
    `${name} has a newer harnessUI. Update this computer to keep using it.`,
  errOlder: (name: string) =>
    `${name} has an older harnessUI. Update harnessUI there to keep using it.`,
  errBusy: (name: string) => `${name} is busy with other requests right now. Try again in a moment.`,
  errBusyHere: (name: string) => `${name} is writing a reply. Try again when it's done.`,
  modelChanged: (name: string) => `${name} switched to another model mid-reply.`,
  stoppedThere: (name: string) => `${name} stopped sharing mid-reply.`,

  noticeMacTitle: "macOS will ask for Local Network access",
  noticeMacBody:
    "Allow harnessUI to find devices on local networks so your computers can find each other on the same WiFi.",
  noticeWinTitle: "Windows Firewall may ask to allow harnessUI",
  noticeWinBody:
    "Tick Private networks and choose Allow so your other computers on the same WiFi can reach this one.",
  noticeContinue: "Continue",
  blockedLocalNetwork:
    "macOS blocked Local Network access for harnessUI. Turn it on in System Settings → Privacy & Security → Local Network, then restart harnessUI.",
  openSystemSettings: "Open System Settings",
  blockedPublicProfile:
    "This network is marked Public in Windows, which hides this computer from your others. Set this network to Private in Windows Settings → Network & internet, or allow Public networks in Windows Firewall.",
  blockedFirewall:
    "No paired computer has been able to reach this one. Check that Windows Firewall allows harnessUI on Private networks and that neither computer is on a VPN.",

  // [0.5.0 CN2.13] Words for using from anywhere (Connect Part 2 relay).
  relaySwitch: "Use from anywhere",
  relaySwitchHelp:
    "Off by default. Reach your paired computers when they are not on the same WiFi by using one relay you choose.",
  relayNoticeTitle: "What a relay can and cannot see",
  relayNoticeBody:
    "Your chats stay encrypted end to end between your computers; a relay cannot read or change them. It can see both computers' public internet addresses and when they talk.",
  relayKindN0: "n0's free public relay",
  relayKindOwn: "My own relay",
  n0Who:
    "n0's relay is run by n0, the company that makes iroh, the connection library harnessUI uses. It passes your computers' messages along without being able to read them. It sees both computers' internet addresses and when they talk.",
  relayRegionLabel: "Region",
  relayRegionPlaceholder: "Choose a region…",
  relayRegionUse1: "North America, east",
  relayRegionUsw1: "North America, west",
  relayRegionEuc1: "Europe",
  relayRegionAps1: "Asia and Pacific",
  relayChooseRegionFirst: "Choose a region first.",
  relayUrlLabel: "Relay address",
  relayUrlPlaceholder: "https://relay.example.com",
  relaySave: "Save relay",
  relayStateConnecting: "Connecting to the relay…",
  relayStateReady: "Ready from anywhere",
  relayStateUnreachable: "Can't reach the relay. Your home network still works.",
  relayStateRefused:
    "Your relay refused this computer. Put this computer's id on the relay's list, then try again.",
  relayStateCertificate:
    "Your relay's certificate couldn't be checked. Check the relay's address.",
  relayBadAddress:
    "That isn't a relay address this app can use. It must start with https:// and name the server.",
  thisComputerId: "This computer's id",
  copy: "Copy",
  copied: "Copied",
  sameRelayOffer: (name: string) => `Use the same relay as ${name}?`,
  useSameRelay: "Use the same relay",
  copyCode: "Copy code",
  pasteTab: "Paste the code instead",
  pasteInputLabel: "Code from the other computer",
  pasteInputPlaceholder: "HUI1-…",
  pasteNotOurs: "That isn't a harnessUI pairing code.",
  relayNeededPrompt:
    "This code uses a relay this computer isn't set to use. Use the same relay?",
  typedSameNetworkLine:
    "Typing the numbers works only when both computers are on the same network. Away from home, scan the picture or paste the code.",
  ownRelayReminder:
    "Before pairing through your own relay, put this computer's id on your relay's list of allowed computers.",
} as const;

// 0.6.5 (A1.7): crash recovery and start-up notice bars in AppNotices.
export const CRASH_NOTICE = {
  title: "harnessUI quit unexpectedly last time.",
  body: "Nothing you typed was sent anywhere. Details are in the log folder.",
  openLogs: "Open logs folder",
} as const;

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export const START_NOTICE = {
  dismiss: "Dismiss",
  fromCopy: (date: string) =>
    `The file that held your chats was damaged, so harnessUI started from the copy made on ${date}. The damaged file is kept in the app's data folder.`,
  fresh:
    "The file that held your chats was damaged, so harnessUI started fresh, with no chats or settings. The damaged file is kept in the app's data folder.",
  setAside: "Files the chats no longer use were moved to set-aside folders, not deleted.",
  dbProblem:
    "harnessUI found damage in the file that holds your chats while copying it today. Your earlier copies were kept.",
  restored: (date: string) =>
    `Your data was restored from the backup made on ${date}. What you had before is kept in the app's data folder.`,
  newServices: (list: string) =>
    `Check these services before you use them. Their address is new on this computer: ${list}.`,
  serversOff: (list: string) =>
    `These tool servers came back turned off: ${list}. Turn them on in Settings if you trust them.`,
  serversKeys: (list: string) =>
    `These tool servers came back without their saved keys: ${list}. Add them again with their keys in Settings.`,
  keysCleared: (list: string) =>
    `Add the saved key again for ${list}: the address in the backup is different.`,
  foldersDropped: (n: number) =>
    `${plural(n, "approved folder", "approved folders")} from the backup ${n === 1 ? "was" : "were"} not kept. Approve ${n === 1 ? "it" : "them"} again if the model still needs ${n === 1 ? "it" : "them"}.`,
  pathsCleared: (n: number) =>
    `${plural(n, "Studio result or attached file", "Studio results or attached files")} ${n === 1 ? "is" : "are"} not on this computer and ${n === 1 ? "shows" : "show"} as missing.`,
  keptExisting: (n: number) =>
    `${plural(n, "file", "files")} ${n === 1 ? "was" : "were"} already here and ${n === 1 ? "was" : "were"} left as ${n === 1 ? "it is" : "they are"}.`,
  notPlaced: (n: number) =>
    `${plural(n, "file", "files")} could not be put back. They are in the app's data folder, in a folder named restore-leftover.`,
  andMore: (n: number) => `and ${n} more`,
  restoreFailed: "The restore could not finish, so nothing was changed.",
  restoreFailedKeychain:
    "harnessUI could not reach your system's keychain. Some saved keys may need to be added again.",
  restorePartial:
    "The restore was cut short. Your chats were restored, but some files may not have been put back. They are in the app's data folder, in a folder named restore-leftover.",
} as const;

// [0.6.5 C23] Choose a model's chat format by hand in More options.
export const CHAT_FORMAT = {
  label: "Chat format",
  automatic: "Automatic",
  hint: "Only needed if a model's own template is broken. Changing it may stop tools from working.",
} as const;

// [0.6.5 B14] Composer "+" menu, "/" list, and empty-chat links.
export const COMPOSER_ACTION_WORDS = {
  addLabel: "Add to this message",
  addWord: "Add",
  attach: "Attach files…",
  attachHint: "Pictures, PDFs or text files",
  folder: "Add a folder…",
  folderHint: "Let this chat read and edit files in a folder",
  skill: "Use a skill",
  skillHint: "Insert a skill instruction",
  skillsOff: "Skills are off in this chat.",
  openTools: "Open Tools…",
  noSkills: "No enabled skills.",
  tools: "Tools…",
  toolsHint: "Turn tools and folders on or off for this chat",
  instructions: "Instructions for this chat…",
  instructionsHint: "Set a system prompt for this chat",
  whatCanItDo: "What can this chat do?",
  shortcuts: "Keyboard shortcuts",
  placeholderNoFolder: "Ask anything, type / for actions, or @ to mention a file",
  slashLabel: "Actions and prompts",
  groupActions: "Actions",
  groupSkills: "Skills",
  groupSavedPrompts: "Saved prompts",
  groupMcpFrom: (server: string) => `From ${server}`,
  noMatches: "Nothing matches.",
  mcpResourcesGroup: "From MCP servers",
  defaultMcpMessage: "Please use the attached prompt.",
} as const;

// [0.6.5 C5] Saved prompts and MCP prompts/resources.
export const SAVED_PROMPT_WORDS = {
  tab: "Saved prompts",
  heading: "Saved prompts",
  lead: "Reusable starting messages you pick from / in any chat. Unlike pinned instructions — which stay in the background of every reply — a saved prompt puts text in the message box for you to edit and send.",
  add: "New prompt",
  restoreStarters: "Put the starters back",
  edit: "Edit",
  duplicate: "Duplicate",
  delete: "Delete",
  deleteConfirm: (name: string) => `Delete "${name}"?`,
  startsNewChat: "Starts a new chat",
  startsNewChatWith: (model: string) => `Starts a new chat with ${model}`,
  empty: "No saved prompts yet.",
  nameLabel: "Name",
  textLabel: "Prompt text",
  textHint: "Use {blank} for a word to fill in each time (up to 5). Write {{ or }} for literal braces.",
  personaHeading: "Start a new chat (optional)",
  personaHint: "Leave these blank to insert into your current chat. Pick a model or write instructions to start a new chat instead.",
  modelLabel: "Model",
  modelNone: "Current chat's model",
  instructionsLabel: "Instructions for the new chat",
  toolsLabel: "Tools for the new chat",
  toolsHint: "Optional. Does not change the tools other new chats start with.",
  save: "Save",
  cancel: "Cancel",
  fillSubmit: "Insert",
  fillStartChat: "Start chat",
  mcpFromOutside: (server: string) => `From ${server}, outside text`,
  mcpPreviewNote: "Exactly the text shown here will be attached as outside text.",
  mcpTruncated: "This text was cut at 64 KB.",
  mcpAttach: "Attach",
  mcpArgsPreview: "Preview",
  badBrace: "An opening brace { needs a matching } with 1 to 30 letters, digits or spaces. Write {{ for a literal brace.",
  tooManyBlanks: "A saved prompt can have at most 5 blanks.",
  modelGone: "That model is no longer available. Edit the saved prompt to pick another model.",
  tooLongForModel: "That attached item is too long for this model's memory.",
} as const;

// [0.6.5 C3] Projects.
export const PROJECT_WORDS = {
  newProject: "New project",
  projects: "Projects",
  editProject: "Edit project…",
  deleteProject: "Delete project…",
  moveToProject: "Move to project…",
  removeFromProject: "Remove from project",
  newChatIn: (name: string) => `New chat in ${name}`,
  showAll: (n: number) => `Show all (${n})`,
  showLess: "Show less",
  fromProject: "From the project",
  projectHeading: (name: string) => `From the project "${name}"`,
  projectTag: (name: string) => `Project: ${name}`,
  scopeChat: "This chat",
  scopeProject: "This project",
  scopeEveryChat: "Every chat",
  newChatsOnlyNote: "Changes to the default model or tools affect new chats in this project only.",
  deleteConfirmTitle: (name: string) => `Delete "${name}"?`,
  deleteConfirmBody: "Its chats stay in your chat list. Its project pins and folder approval are removed.",
  moveFolderConfirmTitle: (name: string) => `Move chat to "${name}"?`,
  moveFolderConfirmBody: (folder: string) =>
    `This chat will receive the project's pinned instructions and access to ${folder}.`,
  tooManyPins: "This chat would have more than 20 pinned instructions in that project. Remove some pins first.",
  nameLabel: "Name",
  folderLabel: "Folder",
  chooseFolder: "Choose folder…",
  removeFolder: "Remove folder",
  noFolder: "None",
  modelLabel: "Default model",
  modelNone: "No default model",
  toolsLabel: "Tools for new chats",
  pinsLabel: "Pinned instructions",
  libraryLabel: "Library",
  libraryShared: "Use Your library (shared across chats)",
  libraryOwn: "Own library for this project",
  libraryOwnHint: "Chats in this project search only the folders added here. Switching back removes the project's index; your files are never touched.",
  save: "Save",
  create: "Create project",
  cancel: "Cancel",
} as const;

// [0.5.0 C1] Settings → Library and Project library folder list.
export const LIBRARY_WORDS = {
  navName: "Library",
  intro:
    "Choose folders of your own documents. The model can then find the passages that answer your question by what they mean.",
  privacy:
    "Your files are read on this computer. A chat that uses a cloud model sends it the passages it finds.",
  kinds: "Reads PDFs with text, Word files (.docx), Markdown and plain text.",
  where:
    "The index lives in the app's database on this computer and holds passages from your files. Deleting it never changes your files.",
  addFolder: "Add a folder…",
  remove: "Remove",
  removeAsk: (name: string) =>
    `Stop using ${name} in the library? Its passages leave the index; the files stay where they are.`,
  ready: (n: number) => (n === 1 ? "1 file ready" : `${n} files ready`),
  folderMissing: "Not found right now. Its passages are kept until it is back.",
  noOffer: "Searching by meaning needs a library model, and none is offered yet.",
  needsModel: "Searching by meaning needs the library model.",
  getModel: (size: string) => `Get the library model (${size})`,
  gettingModel: (pct: number) => `Getting the library model… ${pct}%`,
  devModel: "Test library model (development build)",
  reading: (done: number, total: number) => `Reading your files: ${done} of ${total}`,
  waitingForReply: "Paused while a reply is being written",
  paused: "Paused",
  pause: "Pause",
  resume: "Resume",
  upToDate: (n: number, when: string) => `${n === 1 ? "1 file" : `${n} files`} ready · checked ${when}`,
  rescan: "Check for changes now",
  skipped: (n: number) => (n === 1 ? "1 file skipped" : `${n} files skipped`),
  showWhich: "Show which",
  hideSkipped: "Hide",
  reason: {
    scanned: "No text found: it may be a scan",
    too_big: "Too large to read",
    locked: "Protected by a password",
    unreadable: "Could not be read",
    full: "The library is full (100,000 passages)",
    online_only: "Kept online only. It is read once it is downloaded to this computer.",
    failed: "The library model could not read it; it is tried again at the next check",
  },
  deleteIndex: "Delete the index",
  deleteIndexAsk:
    "Delete the whole index? Your folders stay listed and are read again. Your files are not touched.",
  refused: {
    broad: "Choose a folder inside your home folder, not a whole drive or the home folder itself.",
    own: "That folder holds the app's own files or saved keys. Choose another one.",
    overlap: "That folder overlaps one already in the library.",
  },
  rerankOffer: (size: string) => `Rank the passages found with a second small model (${size})`,
  rerankReady: "Passages found are ranked by the second model.",
  removeModel: "Remove model",
  confirm: "Confirm",
  cancel: "Cancel",
  emptyFolders: "No folders added yet.",
} as const;

// [0.5.0 C1] Chat-side library citations, Sources tab, Tools panel, and approval card.
export const LIBRARY_SOURCE_WORDS = {
  openFile: "Open file",
  showInFolder: "Show in folder",
  page: (n: number) => `p. ${n}`,
  found: (n: number) =>
    n === 0 ? "No passage in your library matches" : n === 1 ? "Found 1 passage" : `Found ${n} passages`,
  cloudLine: "This chat uses a cloud model, so the passages found are sent to it.",
  toolsNote: "Finds passages in the folders you chose in Settings → Library.",
  folderLabel: "Folder",
  pageLabel: "Page",
  passageHeading: "Passage given to the model",
} as const;

// [0.5.0 D3.2] Idle unload of the local chat model.
export const IDLE_UNLOAD_WORDS = {
  label: "Unload when not in use",
  help: "Hands the graphics card back to Studio, Voice and games when you have not chatted for a while. When you next send a message, the model loads before it answers, a wait of a few seconds. An open Talk or settings window for this model counts as use.",
  never: "Never",
  afterMinutes: (n: number) => `After ${n} minutes`,
  headerIdle: (n: number) => `Unloaded: not used for ${n} minutes`,
  headerIdleShort: (n: number) => `Unloaded · ${n} min`,
  composerIdleHint: "Send loads the model again before it answers, which takes a few seconds.",
} as const;

// 0.5.0 (E3.6, E3.9): confined terminal commands
export const CONFINE = {
  switchLabel: "Run terminal commands unconfined",
  switchHelp:
    "When this is off, a command can change files only in this chat's folders and the temporary folders, and goes online only when you allow it for that command. When it is on, commands can change any of your files and use the internet. Turn it on only for a tool that does not work confined.",
  readsNote: "Confined commands can still read your files.",
  notOnThisSystem:
    "On this system terminal commands are not confined: they can change any of your files and use the internet.",
  badge: "Unconfined",
  badgeTitle: "Terminal commands can change any of your files and go online without asking.",
  cardNote: "This command wants to go online. The permission is for this one command.",
  allowWithInternet: "Allow once with internet",
  allowNoInternet: "Allow once (no internet)",
} as const;

// 0.5.0 (E5.5): the Run scripts note
export const RUN_SCRIPTS = {
  /** The proxy runs and this system's web views use it. */
  sealed:
    "The model wrote this page after reading files, web pages or tool results in this chat, so its scripts are off. Scripts in a preview stay inside the app: the window has no way to reach the internet, so they cannot send anything out. Run the scripts if you trust what the model read.",
  /** macOS 13, or a run where the app could not open its local port. */
  open:
    "The model wrote this page after reading files, web pages or tool results in this chat, so its scripts are off. A script in a preview cannot load anything or read your files, but it can connect to a server, and the server's name can carry a little data out. Run the scripts if you trust what the model read.",
} as const;

// 0.5.0 (E9.5): Settings → Computer use → Test the clicks
export const CLICK_TEST = {
  button: "Test the clicks",
  help: "Shows the model five pictures with a red ring and asks it to click the centre. Only the pictures go to the model: the mouse does not move and nothing is clicked.",
  askRemote: (service: string) =>
    `The five test pictures will be sent to ${service}. They show a red ring on a plain background, nothing from your screen.`,
  send: "Send",
  cancel: "Cancel",
  round: (n: number) => `Round ${n} of 5`,
  noAnswer: "The model did not answer with a click.",
  result: (hits: number, grid: string) => `${hits} of 5 rings hit using ${grid}.`,
  better: (grid: string) => `With ${grid} it would hit more.`,
  use: (model: string) => `Use this grid for ${model}`,
} as const;

const COMPARE_NUMBER_WORDS: Record<number, string> = {
  2: "two",
  3: "three",
  4: "four",
  5: "five",
  6: "six",
  7: "seven",
  8: "eight",
  9: "nine",
};

/** [0.5.0 B20.4] Models → Compare: what it is for. */
export const COMPARE_WORDS = {
  purpose: (limit: number) =>
    `Put up to ${COMPARE_NUMBER_WORDS[limit] ?? limit} models side by side to see which fits this computer best.`,
} as const;

/** [0.5.0 B7] Collapsed row for two or more consecutive tool calls. */
export const TOOL_GROUP = {
  used: (n: number) => `Used ${n} tools`,
  using: (n: number) => `Using ${n} tools…`,
  failed: (n: number) => `${n} failed`,
  waiting: (n: number) => `${n} waiting for you`,
  /** The row's accessible name: "Used 5 tools, 1 failed, 1 waiting for you". */
  name: (head: string, parts: string[]) => [head, ...parts].join(", "),
} as const;

/** [0.5.0 B17] Chat's Browse: what to show, and the way to the other sections' Get models. */
export const BROWSE_SHOW_WORDS = {
  label: "Show",
  chat: "Chat",
  voice: "Voice",
  pictures: "Pictures",
  voiceCard: "Models that speak or listen are found and kept in Voice.",
  voiceOpen: "Open Voice's Get models",
  picturesCard: "Picture and video models are found and kept in Studio.",
  picturesOpen: "Open Studio's Get models",
  everyGguf: "Show every GGUF repository",
  chatOnly: "Show chat models only",
} as const;

/** [0.5.0 B17] The strip's name for screen readers. */
export const HARDWARE_STRIP_WORDS = { label: "This computer" } as const;

/** [0.5.0 B16] Settings in plain words: one sentence under each page's title, and reworded controls. */
export const SETTINGS_PLAIN_WORDS = {
  advanced: "Advanced",
  leads: {
    general: "How the app looks, its limits for each reply, updates and your data.",
    prompts: "Reusable prompts and personas you can start from the message box.",
    runtime: "How models run on this computer: the engine, the graphics card and the first model.",
    endpoints: "Model servers, on this computer or online, that chats can use.",
    huggingface: "Your Hugging Face access, for gated models and quicker downloads.",
    studio: "Where pictures and videos are made, what they may cost, and where they are kept.",
    voice: "Voices, reading aloud, dictation and Talk.",
    permissions: "What the model may do without asking, which folders it may use, and the stop key.",
    browser: "The browser the model uses to read web pages.",
    computer: "Whether the model may look at the screen and use the mouse and keyboard.",
    git: "What the model's git commands may use.",
    search: "The web search the model can use.",
    library: "Folders the model can search to answer questions from your own files.",
    mcp: "Extra tools from MCP servers you add.",
    skills: "Instructions the model can load when a task calls for them.",
    reverse: "Tools the model can use to look inside programs.",
    otherApps: "Coding apps on this computer that can use a model from this app.",
    myComputers: "Use a model on another computer you own, on your network or over a relay.",
    audit: "A record of every tool the model used.",
    network: "Every server this app has contacted, and why.",
    diagnostics: "Checks and logs to look at, or send, when something goes wrong.",
  },
  sameCall: {
    legend: "Stop a model that repeats itself",
    label: "Stop after the same tool call this many times in a row",
    help: "The model gets a warning first; any number from 2 to 100, normally 5.",
  },
  remoteCtx: {
    label: "How much a server's model remembers, when the server doesn't say",
    help: "Only for servers that don't say and weren't given a size with Edit; too high, and older messages can be lost.",
    option: (tokens: string, isDefault: boolean) => (isDefault ? `${tokens} (default)` : tokens),
  },
  terminalEnv: {
    title: "Terminal environment",
    help: "Commands run without variables whose names look secret (*_TOKEN, *_KEY, *_SECRET, *PASSWORD*); list any they still need, knowing the model can see them.",
    field: "Variables passed through",
  },
} as const;




