// Plain words for local runtimes, backends, load stages, errors, speedups, and cloud/local marks.
import { APP_NAME } from "../app";
import { isMacNow } from "../shortcut";
import type {
  BackendKind,
  CantOpenWhy,
  ContextSource,
  FileCheck,
  GpuUse,
  LoadFailure,
  LoadStage,
  MeasuredSpeed,
  ThinkingLimit,
  UpdateStatus,
  Verdict,
} from "../types";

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

export function count(n: number): string {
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
      return stage.memory ? SPEEDUP_WORDS.loadedWithoutMemory : SPEEDUP_WORDS.loadedWithout;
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
  /** Left out for memory: the file itself is fine. */
  loadedWithoutMemory: "The model loaded without its speed-up file: there wasn't enough memory for it too.",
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


export /** "username and email", "username, email and company". */
function andList(items: readonly string[]): string {
  return items.length <= 1 ? (items[0] ?? "") : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}
