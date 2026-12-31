// Plain words for local model catalogs, licences, hardware verdicts, downloads, and model pickers.
import type {
  CannotRunReason,
  FileLabel,
  Licence,
  MediaKind,
  NotReadReason,
  PartRole,
  PartSource,
  RecipeKind,
  SdVersion,
  SearchFilter,
  Verdict as StudioVerdict,
} from "../../components/studio/types";
import { formatCount, formatEta } from "../format";
import { shortcut } from "../shortcut";
import type { DownloadGroup, DownloadStatus, Verdict } from "../types";
import { aboutWords, andList, count } from "./runtime";
import {
  MODEL_SHEET,
  SETTING_WORDS,
  STUDIO_SETTINGS,
  STUDIO_TABS,
  STUDIO_TIME,
  STUDIO_TOPBAR,
} from "./studio";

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
  if ("upscaler" in label) return `Upscaler (${label.upscaler.scale}×)`;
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
  if ("upscaler" in verdict) return `Upscaler (${verdict.upscaler.scale}×)`;
  return FILE_LABEL.cannotRun(verdict.cannotRun.reason);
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

/** 0.8.0: Power & Quality categorization and capability filters for Recommended models in Get models. */
export const MODEL_TIERS = {
  groupByLabel: "Organize by",
  groupBy: {
    power: "Power needed",
    quality: "Quality",
    all: "All",
  },
  filterLabel: "Filter by capability",
  allCapabilities: "All",
  clearFilter: "Show all models",
  noneMatchFilter: "No recommended models match this filter right now.",
  vramTag: (gb: number) => `${gb} GB+`,
  power: {
    light: {
      title: "Light · 6–8 GB",
      badge: "Light",
      subtitle: "Runs on everyday laptops, 8 GB GPUs & 16 GB Apple Silicon",
    },
    everyday: {
      title: "Everyday · 12–16 GB",
      badge: "Everyday",
      subtitle: "Great balance for 12–16 GB GPUs & 24 GB Apple Silicon",
    },
    heavy: {
      title: "High power · 16–24 GB",
      badge: "High power",
      subtitle: "Built for RTX 4090 / 5090 & 32–48 GB Apple Silicon",
    },
    workstation: {
      title: "Workstation · 24–32+ GB",
      badge: "Workstation",
      subtitle: "Maximum fidelity on 32+ GB GPUs & 64 GB+ unified memory",
    },
  },
  quality: {
    flagship: {
      title: "Flagship quality",
      badge: "Flagship",
      subtitle: "Best-in-class open models rivaling top cloud studios",
    },
    high: {
      title: "High quality",
      badge: "High quality",
      subtitle: "Crisp detail, strong motion, and faster turnaround",
    },
    fast: {
      title: "Fast & lightweight",
      badge: "Fast",
      subtitle: "Rapid iterations and low hardware requirements",
    },
  },
  capability: {
    nativeAudio: { filter: "With sound", badge: "Stereo audio" },
    motionRemix: { filter: "Video remix", badge: "Video remix" },
    omniRef: { filter: "Multi-ref", badge: "Omni-ref" },
    startEndFrames: { filter: "Start & end frames", badge: "Start/end frames" },
    audioDriven: { filter: "Sound to video", badge: "Sound to video" },
    imageEdit: { filter: "Photo editing", badge: "Photo edit" },
    typography: { filter: "Text & posters", badge: "Sharp text" },
    fast: { filter: "Fast", badge: "Fast" },
  },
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
  if ("upscaler" in verdict) return `Upscaler (${verdict.upscaler.scale}×)`;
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
  clearSearch: "Clear search",
  searching: "Searching Hugging Face…",
  quickSearchLabel: "Popular model families",
  quickSearches: ["Qwen", "Llama", "Gemma", "DeepSeek", "Mistral", "Phi"] as readonly string[],
  emptyInstalledTitle: "No chat models installed yet",
  emptyInstalledHint: "Pick a recommended model that fits your computer, or search Hugging Face.",
  browseCta: "Browse models to download",
  filterInstalledPlaceholder: "Filter installed models…",
  filterInstalledLabel: "Filter installed models",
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

/** A benchmark that ran to its end, but whose results could not be saved. */
export const BENCHMARK_NOT_SAVED = {
  message: "These results could not be saved on this computer. They are gone once you leave this page.",
  nextStep: "See that the disk has free space, then run the benchmark again.",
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
  filterPlaceholder: "Filter models…",
  filterLabel: "Filter models in this list",
  clearFilter: "Clear filter",
  noMatches: (q: string) => `No models match “${q}”.`,
  searchHub: (q: string) => `Search Hugging Face for “${q}”`,
  emptyHint: "No models on this computer yet.",
  browseModels: "Browse models to download…",
  // [1.1.0 V5] Under the loaded model's row, in the words of the header's menu; `unloadName`
  // says to a screen reader which model it unloads.
  unload: "Unload to free memory",
  unloadName: (name: string) => `Unload to free memory: ${name}`,
} as const;

