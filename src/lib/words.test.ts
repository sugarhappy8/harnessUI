import { describe, expect, it } from "vitest";
import type { BackendKind, ContextSource, FitResult, LoadFailure, LoadStage, ModelBusy, Verdict } from "./types";
import {
  AGAIN,
  UNDO,
  aboutWords,
  adjustmentWords,
  automaticResult,
  BACKEND_WORDS,
  backendWords,
  BUSY_QUESTIONS,
  busyQuestion,
  CONTEXT_SOURCE_WORDS,
  deviceLabel,
  FIT_WORDS,
  fitLine,
  gpuHelp,
  gpuLabel,
  GPU_USE_WORDS,
  FASTER_REPLIES_LABEL,
  HELP,
  IMAGE_FILE_WORDS,
  LOAD_FAILURE_WORDS,
  loadStageWords,
  NOTIFY_WORDS,
  readyLine,
  readyLineParts,
  stepDownAction,
  SLOW_WORDS,
  slowSpeedWords,
  THINKING_WORDS,
  TOO_LARGE_LINE,
  tokensWithWords,
  upgradeNoteWords,
  switchWaitingReason,
  waitingWords,
  wordsPerSecond,
  amountGb,
  getListWords,
  listsUpdatedWords,
  madeWords,
  STUDIO_DELETE,
  STUDIO_TILE,
  STUDIO_REFS,
  GET_MODELS,
  VERDICT,
  verdictBadgeWords,
  updatedWhen,
  DOWNLOAD_LOCAL,
  INSTALLED_STUDIO_LINE,
  amountNumber,
  appleLimitWords,
  barLegend,
  barTitle,
  capacityGb,
  customPlacementWords,
  CUSTOM_PLACEMENT_HELP,
  expertLayersWords,
  expertsAfterLayersNote,
  fineChoiceWords,
  fineHelp,
  fineLabels,
  fineNotes,
  fineSummary,
  freeAfterLoading,
  layersOfWords,
  leaveFreeWords,
  legendWords,
  modelUsesWords,
  needsWords,
  partsTotal,
  percentWords,
  pictureCaption,
  pictureLayerWords,
  pictureSourceWords,
  pictureWarning,
  placementWords,
  threadsOfWords,
  USAGE_MENU,
  usageGapWords,
  usageIcons,
  usageLine,
  usageParts,
  wontFitQuestion,
  FILE_LABEL,
  fileLabelWords,
  KIND_WORD,
  parameterWords,
  SLOT_LABEL,
  typeName,
  verdictWords,
  VERSION_NAME,
} from "./words";
import { computerBar, gb, graphicsBar, picture, placement, usage } from "../components/fine.fixtures";

const BACKENDS: BackendKind[] = ["cpu", "vulkan", "cuda", "rocm", "metal"];

// One example of every failure. A Record keyed by the code makes the compiler refuse a
// missing one, so a new failure in the contract fails here first.
const FAILURES: Record<LoadFailure["code"], LoadFailure> = {
  out_of_memory: { code: "out_of_memory" },
  invalid_device: { code: "invalid_device", device: "Vulkan1" },
  missing_runtime_dll: { code: "missing_runtime_dll" },
  port_in_use: { code: "port_in_use" },
  model_file_invalid: { code: "model_file_invalid" },
  unknown_architecture: { code: "unknown_architecture" },
  context_too_large: { code: "context_too_large" },
  image_file_invalid: { code: "image_file_invalid" },
  speedup_file_invalid: { code: "speedup_file_invalid" },
  unknown: { code: "unknown" },
};

// Every stage, with every backend and failure where a stage carries them.
const STAGES: Record<LoadStage["kind"], LoadStage[]> = {
  starting: [{ kind: "starting" }],
  readingModel: [{ kind: "readingModel" }],
  readingImageReader: [{ kind: "readingImageReader" }],
  readingSpeedUp: [{ kind: "readingSpeedUp" }],
  loading: [{ kind: "loading" }],
  restarting: [{ kind: "restarting", attempt: 1, max: 3 }],
  retryingWithoutSaveMemory: BACKENDS.map((backend) => ({ kind: "retryingWithoutSaveMemory", backend })),
  retryingWithLessGpu: BACKENDS.flatMap((backend) => [
    { kind: "retryingWithLessGpu" as const, backend },
    // 0.0.6 item 6: after a placement chosen in Fine control, with and without a layer count.
    { kind: "retryingWithLessGpu" as const, backend, custom: true, chosenLayers: 40 },
    { kind: "retryingWithLessGpu" as const, backend, custom: true },
  ]),
  steppingDown: BACKENDS.flatMap((from) =>
    BACKENDS.flatMap((to) => Object.values(FAILURES).map((reason) => ({ kind: "steppingDown" as const, from, to, reason }))),
  ),
  retryingWithoutFastAttention: BACKENDS.map((backend) => ({ kind: "retryingWithoutFastAttention", backend })),
  retryingWithoutImageFile: [{ kind: "retryingWithoutImageFile" }, { kind: "retryingWithoutImageFile", memory: true }],
  retryingWithoutSpeedUp: [{ kind: "retryingWithoutSpeedUp" }, { kind: "retryingWithoutSpeedUp", memory: true }],
};

const SOURCES: Record<ContextSource, true> = {
  automatic: true,
  modelSetting: true,
  defaultSetting: true,
  trainedLimit: true,
};
const VERDICTS: Record<Verdict, true> = { green: true, yellow: true, red: true };

/** No identifier on screen: no snake_case, no lower-case backend name, no device name. */
function plain(text: string) {
  expect(text.trim().length).toBeGreaterThan(0);
  expect(text).not.toMatch(/_/);
  expect(text).not.toMatch(/\b(vulkan|cuda|rocm|metal|cpu|gpu)\b/);
  expect(text).not.toMatch(/Vulkan\d|ROCm\d|CUDA\d/);
  expect(text).not.toMatch(/!/);
}

describe("plain words", () => {
  it("gives token counts with words, as the specification writes them", () => {
    expect(tokensWithWords(8192)).toBe("8,192 tokens, about 6,000 words");
    expect(tokensWithWords(24_576)).toBe("24,576 tokens, about 18,000 words");
    expect(tokensWithWords(32_768)).toBe("32,768 tokens, about 24,000 words");
    expect(aboutWords(1000)).toBe(700);
    expect(aboutWords(0)).toBe(0);
  });

  it("names every backend without its identifier alone", () => {
    for (const k of BACKENDS) {
      expect(BACKEND_WORDS[k]).toBeTruthy();
      expect(backendWords(k)).not.toBe(k);
    }
    expect(backendWords("vulkan")).toBe("Graphics card (Vulkan)");
    expect(backendWords("cuda")).toBe("NVIDIA graphics card (CUDA)");
    expect(backendWords("rocm")).toBe("AMD graphics card (ROCm)");
    expect(backendWords("metal")).toBe("Apple graphics (Metal)");
    expect(backendWords("cpu")).toBe("Processor only (slower)");
    expect(backendWords(null)).toBe("Automatic");
    expect(GPU_USE_WORDS).toEqual({ all: "All of it", fit: "As much as fits", off: "Don't use it" });
    expect(THINKING_WORDS).toEqual({ noLimit: "Default", short: "Short", medium: "Medium", long: "Long" });
  });

  it("has a plain phrase for every load stage, backend and failure", () => {
    for (const examples of Object.values(STAGES)) {
      for (const s of examples) plain(loadStageWords(s));
    }
    for (const f of Object.keys(FAILURES) as LoadFailure["code"][]) plain(LOAD_FAILURE_WORDS[f]);
    for (const s of Object.keys(SOURCES) as ContextSource[]) plain(CONTEXT_SOURCE_WORDS[s]);
    for (const v of Object.keys(VERDICTS) as Verdict[]) plain(FIT_WORDS[v]);
    expect(loadStageWords({ kind: "restarting", attempt: 2, max: 3 })).toContain("2 of 3");
    expect(loadStageWords({ kind: "readingModel" })).toBe("Reading the model file");
    expect(loadStageWords({ kind: "readingImageReader" })).toBe("Loading the image reader");
  });

  it("explains every change a load had to make, in the specification's words", () => {
    for (const kind of [
      "retryingWithoutSaveMemory",
      "retryingWithLessGpu",
      "steppingDown",
      "restarting",
      "retryingWithoutFastAttention",
      "retryingWithoutImageFile",
    ] as const) {
      for (const s of STAGES[kind]) {
        const words = adjustmentWords(s);
        expect(words, JSON.stringify(s)).not.toBeNull();
        plain(words ?? "");
      }
    }
    for (const kind of ["starting", "readingModel", "readingImageReader", "loading"] as const) {
      for (const s of STAGES[kind]) expect(adjustmentWords(s)).toBeNull();
    }
    expect(adjustmentWords({ kind: "retryingWithoutSaveMemory", backend: "vulkan" })).toBe(
      "Save memory doesn't work with this graphics card, so it was turned off for this load.",
    );
    expect(
      adjustmentWords({ kind: "steppingDown", from: "vulkan", to: "cpu", reason: { code: "out_of_memory" } }),
    ).toBe("Running on the processor because the graphics card ran out of memory. Reload to try the graphics card again.");
    expect(
      adjustmentWords({ kind: "steppingDown", from: "rocm", to: "vulkan", reason: { code: "missing_runtime_dll" } }),
    ).toContain("Reload");
  });

  it("says why Save memory was turned off where the load ran: the model on the processor, the card on a card", () => {
    expect(adjustmentWords({ kind: "retryingWithoutSaveMemory", backend: "cpu" })).toBe(
      "Save memory doesn't work with this model, so it was turned off for this load.",
    );
    expect(adjustmentWords({ kind: "retryingWithoutSaveMemory", backend: "metal" })).toBe(
      "Save memory doesn't work with this model on Apple graphics, so it was turned off for this load.",
    );
    for (const backend of ["vulkan", "cuda", "rocm"] as const) {
      expect(adjustmentWords({ kind: "retryingWithoutSaveMemory", backend })).toBe(
        "Save memory doesn't work with this graphics card, so it was turned off for this load.",
      );
    }
    expect(adjustmentWords({ kind: "retryingWithLessGpu", backend: "vulkan" })).toBe(
      "The graphics card ran out of memory, so part of the model runs on the processor. Replies are slower.",
    );
    expect(adjustmentWords({ kind: "retryingWithLessGpu", backend: "metal" })).toBe(
      "Apple graphics ran out of memory, so part of the model runs on the processor. Replies are slower.",
    );
  });

  it("says why a model loaded without its speed-up file", () => {
    expect(adjustmentWords({ kind: "retryingWithoutSpeedUp" })).toBe(
      "The model loaded without its speed-up file, which could not be read.",
    );
    // Left out for memory: the file is fine, and the note says so.
    expect(adjustmentWords({ kind: "retryingWithoutSpeedUp", memory: true })).toBe(
      "The model loaded without its speed-up file: there wasn't enough memory for it too.",
    );
  });

  it("says a model loaded without its image file, in the words promised to the owner, without jargon", () => {
    expect(adjustmentWords({ kind: "retryingWithoutImageFile" })).toBe(
      "Loaded without image input: the image file next to this model couldn't be read.",
    );
    expect(loadStageWords({ kind: "retryingWithoutImageFile" })).toBe("Trying again without the image file");
    // [P2 review m11] Left out for memory: the file is fine, and the note says so.
    expect(adjustmentWords({ kind: "retryingWithoutImageFile", memory: true })).toBe(
      "Loaded without image input: there wasn't enough memory for the image file too.",
    );
    expect(loadStageWords({ kind: "retryingWithoutImageFile", memory: true })).toBe(
      "Trying again without the image file",
    );
    expect(LOAD_FAILURE_WORDS.image_file_invalid).toBe("could not read the image file");
    for (const text of [
      adjustmentWords({ kind: "retryingWithoutImageFile" }) ?? "",
      loadStageWords({ kind: "retryingWithoutImageFile" }),
      ...Object.values(IMAGE_FILE_WORDS),
    ]) {
      plain(text);
      expect(text).not.toMatch(/mmproj|projector|CLIP|vision encoder/i);
    }
  });

  it("words a step-down by its reason, with an action that can help", () => {
    const down = (reason: LoadFailure, from: BackendKind = "vulkan"): LoadStage => ({ kind: "steppingDown", from, to: "cpu", reason });
    expect(adjustmentWords(down({ code: "context_too_large" }))).toBe(
      "Running on the processor because the graphics card ran out of memory. Reload to try the graphics card again.",
    );
    expect(adjustmentWords(down({ code: "invalid_device", device: "Vulkan1" }))).toBe(
      "Running on the processor because the chosen graphics card was not found. Choose another in Model settings.",
    );
    expect(adjustmentWords(down({ code: "model_file_invalid" }))).toBe(
      "Running on the processor because the graphics card could not load this model.",
    );
    expect(adjustmentWords(down({ code: "port_in_use" }))).toBe(
      "Running on the processor because the graphics card could not get the connection it needs. Reload to try the graphics card again.",
    );
    expect(adjustmentWords(down({ code: "unknown" }, "metal"))).toBe(
      "Running on the processor because Apple graphics stopped while loading. Reload to try Apple graphics again.",
    );
    expect(loadStageWords(down({ code: "invalid_device", device: "Vulkan1" }))).toBe(
      "The chosen graphics card was not found, so trying the processor",
    );
    expect(loadStageWords(down({ code: "model_file_invalid" }))).toBe("The graphics card could not load this model, so trying the processor");
    expect(stepDownAction({ code: "out_of_memory" })).toBe("reload");
    expect(stepDownAction({ code: "context_too_large" })).toBe("reload");
    expect(stepDownAction({ code: "invalid_device", device: "Vulkan1" })).toBe("settings");
    expect(stepDownAction({ code: "model_file_invalid" })).toBeNull();
    // A kind this version does not know fails the same on every backend: nothing to reload.
    expect(stepDownAction({ code: "unknown_architecture" })).toBeNull();
    // Reload only where the sentence says to.
    for (const f of Object.values(FAILURES)) {
      expect(adjustmentWords(down(f))?.includes("Reload") ?? false, f.code).toBe(stepDownAction(f) === "reload");
    }
  });

  it("words the slow states with a reason and words per second", () => {
    expect(SLOW_WORDS.partial).toBe(
      "Part of the model runs on the processor, so replies are slower. Save memory or a smaller memory size lets more fit on the graphics card.",
    );
    expect(SLOW_WORDS.afterRestart).toBe("The first reply after a restart takes longer while the model rereads the chat.");
    expect(slowSpeedWords(4)).toBe(
      "Replies are slow here (about 3 words a second). The graphics card may be short of memory. Try a smaller memory size or a smaller model.",
    );
    expect(wordsPerSecond(4)).toBe("about 3 words a second");
    expect(wordsPerSecond(1.2)).toBe("about 1 word a second");
    expect(wordsPerSecond(0.5)).toBe("less than 1 word a second");
  });

  it("writes the ready line, the Automatic result and the panel's fixed lines", () => {
    expect(readyLine(32_768, "automatic")).toBe("Remembers about 24,000 words (Automatic)");
    expect(readyLine(8192, null)).toBe("Remembers about 6,000 words");
    expect(readyLine(8192, "modelSetting")).toBe("Remembers about 6,000 words (set for this model)");
    // The shorter forms a crowded header shows, the number always whole.
    expect(readyLineParts(32_768, "automatic")).toEqual({
      remembers: "Remembers about 24,000 words",
      reason: " (Automatic)",
      about: "About 24,000 words",
      words: "24,000 words",
    });
    expect(readyLineParts(8192, null).reason).toBe("");
    expect(automaticResult(24_576)).toBe("Automatic: 24,576 tokens, about 18,000 words, on this computer right now");
    expect(TOO_LARGE_LINE).toBe(
      "Too large for this computer, even with the shortest memory. Try Save memory, As much as fits, or a smaller download.",
    );
    expect(upgradeNoteWords(16_384)).toBe(
      "Every model now uses the size you chose before (16,384 tokens, about 12,000 words). Choose Automatic to let the app pick the largest size that fits.",
    );
    expect(HELP.context).toBe(
      "How much of the chat the model can see at once. When a chat gets longer than this, older messages are summarised automatically so it can keep going.",
    );
    expect(gpuHelp(false)).toBe(
      "The graphics card is much faster than the processor. As much as fits puts the rest on the processor, which is slower.",
    );
    expect(HELP.saveMemory).toBe("Lets the model remember more in the same memory. Answers may be slightly less accurate.");
    expect(HELP.keepInMemory).toBe(
      "Stops the computer from moving the model out of memory, so replies don't pause after a break. Other programs get less memory. Not recommended with 16 GB or less.",
    );
    expect(HELP.thinking).toBe("Longer thinking can give better answers but takes more time.");
    expect(gpuLabel(false)).toBe("Use the graphics card");
    expect(gpuLabel(true)).toBe("Use Apple graphics");
    expect(gpuHelp(true)).not.toContain("graphics card");
  });

  // [0.5.0 D1.1] Faster replies: plain words, the row's label and its help line.
  it("says Faster replies in plain words and says it reloads the model", () => {
    expect(FASTER_REPLIES_LABEL).toBe("Faster replies");
    expect(HELP.fasterReplies).toBe(
      "Guesses the next words from text already in the chat. It can speed up rewriting a file and uses almost no extra memory. Changing it reloads the model.",
    );
    for (const line of [FASTER_REPLIES_LABEL, HELP.fasterReplies]) {
      expect(line).not.toMatch(/speculat|n-gram|ngram|draft|token|mtp|Ctrl\+/i);
    }
  });

  it("labels a graphics card by its own name and memory, never by its device id", () => {
    expect(
      deviceLabel({ name: "Vulkan0", description: "AMD Radeon RX 9070 XT", totalMib: 16_384, freeMib: 15_000, recommended: true }),
    ).toBe("AMD Radeon RX 9070 XT · 16 GB (recommended)");
    expect(
      deviceLabel({ name: "Vulkan1", description: "AMD Radeon(TM) Graphics", totalMib: 2048, freeMib: 0, recommended: false }),
    ).toBe("AMD Radeon(TM) Graphics · 2 GB");
    expect(deviceLabel({ name: "Vulkan2", description: "", totalMib: 0, freeMib: 0, recommended: false })).toBe("Graphics card 3");
  });

  it("asks the D3 question for what is using the model", () => {
    const busy = (b: Partial<ModelBusy>): ModelBusy => ({ chatTurns: 0, modelChecks: 0, otherApps: 0, ...b });
    expect(busyQuestion(busy({}))).toBeNull();
    expect(busyQuestion(busy({ chatTurns: 1 }))).toBe("A reply is being written. Stop it and restart the model?");
    expect(busyQuestion(busy({ otherApps: 2 }))).toBe(
      "Another app is using the model. Stop its request and restart the model?",
    );
    expect(busyQuestion(busy({ pairedComputers: 1 }))).toBe(BUSY_QUESTIONS.pairedComputer);
    expect(busyQuestion(busy({ otherApps: 1, pairedComputers: 1 }))).toBe(BUSY_QUESTIONS.otherApp);
    expect(busyQuestion(busy({ pairedComputers: 1, modelChecks: 1 }))).toBe(BUSY_QUESTIONS.pairedComputer);
    expect(busyQuestion(busy({ modelChecks: 1 }))).toBe("A model check is running. Stop it and restart the model?");
    expect(busyQuestion(busy({ chatTurns: 1, otherApps: 1 }))).toBe(BUSY_QUESTIONS.reply);
    expect(waitingWords("reload", busy({ chatTurns: 1 }))).toBe("Restarts when the reply ends");
    expect(waitingWords("reload", null)).toBe("Restarts when the reply ends");
    expect(waitingWords("reload", busy({ otherApps: 1 }))).toBe("Restarts when the other app's request ends");
    expect(waitingWords("reload", busy({ pairedComputers: 1 }))).toBe("Restarts when the other computer's request ends");
    expect(waitingWords("unload", busy({ modelChecks: 1 }))).toBe("Unloads when the model check ends");
    expect(waitingWords("switch", busy({ chatTurns: 1 }))).toBe("Changes the model when the reply ends");
  });

  it("says unload, not restart, in the D3 question before an unload (1.1.0 V5)", () => {
    const busy = (b: Partial<ModelBusy>): ModelBusy => ({ chatTurns: 0, modelChecks: 0, otherApps: 0, ...b });
    expect(busyQuestion(busy({}), "unload")).toBeNull();
    expect(busyQuestion(busy({ chatTurns: 1 }), "unload")).toBe("A reply is being written. Stop it and unload the model?");
    expect(busyQuestion(busy({ otherApps: 1 }), "unload")).toBe(
      "Another app is using the model. Stop its request and unload the model?",
    );
    expect(busyQuestion(busy({ pairedComputers: 1 }), "unload")).toBe(
      "One of your other computers is using the model. Stop its request and unload the model?",
    );
    expect(busyQuestion(busy({ modelChecks: 1 }), "unload")).toBe("A model check is running. Stop it and unload the model?");
  });

  it("[0.3.0 F2] the message box of the chat a waiting switch loads says what the header's line says", () => {
    const busy = (b: Partial<ModelBusy>): ModelBusy => ({ chatTurns: 0, modelChecks: 0, otherApps: 0, ...b });
    expect(switchWaitingReason(busy({ chatTurns: 1 }))).toBe("The model changes when the reply ends.");
    expect(switchWaitingReason(null)).toBe("The model changes when the reply ends.");
    expect(switchWaitingReason(busy({ otherApps: 1 }))).toBe("The model changes when the other app's request ends.");
    expect(switchWaitingReason(busy({ pairedComputers: 1 }))).toBe("The model changes when the other computer's request ends.");
    expect(switchWaitingReason(busy({ modelChecks: 1 }))).toBe("The model changes when the model check ends.");
    // The same thing waited for as the header's line, whoever uses the model.
    for (const b of [
      null,
      busy({}),
      busy({ chatTurns: 1, otherApps: 1 }),
      busy({ otherApps: 2 }),
      busy({ pairedComputers: 1 }),
      busy({ modelChecks: 1 }),
    ]) {
      const what = waitingWords("switch", b).replace("Changes the model when ", "");
      expect(switchWaitingReason(b)).toBe(`The model changes when ${what}.`);
    }
  });
});

describe("0.0.6 item 6: plain words for Fine control, the picture and the usage line", () => {
  it("counts memory the way Task Manager does: capacities whole from 10 GB, amounts with one decimal", () => {
    expect(capacityGb(gb(15.9))).toBe("16 GB");
    expect(capacityGb(gb(32))).toBe("32 GB");
    expect(capacityGb(gb(7.46))).toBe("7.5 GB");
    expect(capacityGb(gb(2))).toBe("2 GB");
    expect(amountGb(gb(11.7))).toBe("11.7 GB");
    expect(amountGb(gb(12.0))).toBe("12 GB");
    expect(amountGb(gb(0.04))).toBe("0 GB");
    expect(amountNumber(gb(12.63))).toBe("12.6");
    // A number that is not a finite amount of zero or more is shown as nothing used.
    expect(amountGb(Number.NaN)).toBe("0 GB");
    expect(amountGb(-5)).toBe("0 GB");
    // The device label rounds the same way: a 15.9 GB card reads 16 GB here and in the usage line.
    expect(deviceLabel({ name: "Vulkan0", description: "AMD Radeon RX 9070 XT", totalMib: 16_304, freeMib: 0, recommended: false })).toBe(
      "AMD Radeon RX 9070 XT · 16 GB",
    );
    expect(deviceLabel({ name: "Vulkan1", description: "Small", totalMib: 7640, freeMib: 0, recommended: false })).toBe("Small · 7.5 GB");
  });

  it("words the two new retries, with Mac and processor versions", () => {
    expect(loadStageWords({ kind: "retryingWithoutFastAttention", backend: "vulkan" })).toBe("Trying again without Fast attention");
    expect(adjustmentWords({ kind: "retryingWithoutFastAttention", backend: "vulkan" })).toBe(
      "Fast attention doesn't work with this graphics card, so it was turned off for this load.",
    );
    expect(adjustmentWords({ kind: "retryingWithoutFastAttention", backend: "metal" })).toBe(
      "Fast attention doesn't work with Apple graphics, so it was turned off for this load.",
    );
    expect(adjustmentWords({ kind: "retryingWithoutFastAttention", backend: "cpu" })).toBe(
      "Fast attention doesn't work with this model, so it was turned off for this load.",
    );
    const custom: LoadStage = { kind: "retryingWithLessGpu", backend: "vulkan", custom: true, chosenLayers: 40 };
    expect(loadStageWords(custom)).toBe("Trying again with As much as fits");
    expect(adjustmentWords(custom)).toBe(
      "The 40 layers you chose didn't fit on the graphics card, so As much as fits was used for this load. Choose fewer layers in Fine control.",
    );
    expect(adjustmentWords({ kind: "retryingWithLessGpu", backend: "vulkan", custom: true })).toBe(
      "Your Fine control choices didn't fit on the graphics card, so As much as fits was used for this load.",
    );
    expect(adjustmentWords({ kind: "retryingWithLessGpu", backend: "metal", custom: true, chosenLayers: 1 })).toBe(
      "The 1 layer you chose didn't fit on Apple graphics, so As much as fits was used for this load. Choose fewer layers in Fine control.",
    );
    // Without `custom` (old JSON, or All of it) WP2's words stay.
    expect(loadStageWords({ kind: "retryingWithLessGpu", backend: "vulkan" })).toBe(
      "Trying again with part of the model on the processor",
    );
  });

  it("has the exact labels, help lines and notes of Fine control, and Mac versions that never say graphics card", () => {
    expect(fineLabels(false)).toEqual({
      layers: "Layers on the graphics card",
      experts: "Expert parts on the processor",
      kv: "Conversation memory on the graphics card",
      threads: "Processor threads",
      fastAttention: "Fast attention",
      leaveFree: "Leave free on the graphics card",
    });
    expect(fineLabels(true)).toEqual({
      layers: "Layers on Apple graphics",
      experts: "Expert parts on the processor",
      kv: "Conversation memory with Apple graphics",
      threads: "Processor threads",
      fastAttention: "Fast attention",
      leaveFree: "Memory to leave free",
    });
    const help = fineHelp(false, null);
    expect(help.layers).toBe(
      "The model is built from layers. Layers on the graphics card run much faster than on the processor, as long as they fit in its memory. The rest run on the processor.",
    );
    expect(help.experts).toBe(
      "This model is a mixture of experts: it has many expert parts but uses only a few of them for each word. Keeping expert parts on the processor frees a lot of graphics memory and is often only a little slower. Automatic keeps them on the graphics card with All of it, and moves them first when As much as fits needs room.",
    );
    expect(help.kv).toBe(
      "Where the model keeps the chat it is working on. On the graphics card is faster. Keeping it in computer memory leaves more room for layers on the graphics card, but replies slow down as the chat grows.",
    );
    expect(help.threads).toBe(
      "How many of the processor's threads the model may use for the parts that run on the processor. Automatic is usually fastest. Fewer keeps the computer more responsive for other work.",
    );
    expect(help.fastAttention).toBe(
      "A faster way for the model to look back over the chat that also uses less memory. Automatic turns it on where the graphics card supports it.",
    );
    expect(help.leaveFree).toBe(
      "With As much as fits, this much graphics memory is left free for the screen and other programs, such as games or video. More free memory means fewer layers on the graphics card.",
    );
    const mac = fineHelp(true, gb(10.7));
    expect(mac.layers).toBe(
      "The model is built from layers. Layers on Apple graphics run much faster than on the processor, as long as they fit in Apple graphics' share of memory (up to 10.7 GB here). The rest run on the processor.",
    );
    expect(mac.kv).toBe(
      "On a Mac the processor and Apple graphics share one memory. Keeping the conversation with the processor leaves Apple graphics more of its share (up to 10.7 GB here) for layers, but replies slow down as the chat grows.",
    );
    expect(mac.fastAttention).toBe(
      "A faster way for the model to look back over the chat that also uses less memory. Automatic turns it on where Apple graphics supports it.",
    );
    expect(mac.leaveFree).toBe(
      "With As much as fits, this much of Apple graphics' share of memory is left free for other programs. More free memory means fewer layers on Apple graphics.",
    );
    expect(mac.experts).toBe(
      "This model is a mixture of experts: it has many expert parts but uses only a few of them for each word. Keeping expert parts on the processor frees a lot of Apple graphics' share of memory and is often only a little slower. Automatic keeps them on Apple graphics with All of it, and moves them first when As much as fits needs room.",
    );
    expect(fineHelp(true, null).layers).toContain("share of memory. The rest");
    // A Mac's help lines, labels and notes say Apple graphics, never graphics card (checklist 19).
    for (const text of [...Object.values(mac), ...Object.values(fineLabels(true)), ...Object.values(fineNotes(true))]) {
      expect(text, text).not.toMatch(/graphics card/);
    }
    expect(fineNotes(false)).toEqual({
      gpuOff: "Not used while Use the graphics card is Don't use it.",
      leaveFreeAll: "Only used with As much as fits.",
      leaveFreeCustom: "Not used while you choose the layers or expert parts yourself.",
      expertsNoLayers: "Not used while no layers are on the graphics card.",
      noGraphics: "Not used without a graphics card.",
    });
    expect(fineNotes(true).gpuOff).toBe("Not used while Use Apple graphics is Don't use it.");
    expect(fineNotes(true).noGraphics).toBe("Not used without Apple graphics.");
    expect(expertsAfterLayersNote(32, 41)).toBe(
      "The first 9 layers already run on the processor. Only expert parts of later layers free graphics memory.",
    );
    expect(expertsAfterLayersNote(40, 41)).toBe(
      "The first layer already runs on the processor. Only expert parts of later layers free graphics memory.",
    );
    const choices = fineChoiceWords(false);
    expect(choices.layersAuto).toBe("Automatic (follows Use the graphics card)");
    expect(fineChoiceWords(true).layersAuto).toBe("Automatic (follows Use Apple graphics)");
    expect(choices.kvAuto).toBe("Yes, faster (Automatic)");
    expect(choices.kvComputer).toBe("No, keep it in computer memory");
    expect(fineChoiceWords(true).kvComputer).toBe("No, keep it with the processor");
    expect(choices.onForSaveMemory).toBe("On (Save memory needs it)");
    expect(choices.leaveFreeAuto).toBe("Automatic (1 GB)");
    expect([512, 2048, 4096].map(leaveFreeWords)).toEqual(["0.5 GB", "2 GB", "4 GB"]);
    expect(layersOfWords(30, 41)).toBe("30 of 41 layers");
    expect(expertLayersWords(20, 48)).toBe("the first 20 of 48 layers");
    expect(threadsOfWords(8, 16)).toBe("8 of 16 threads");
    expect(customPlacementWords(30, 41)).toBe("Custom: 30 of 41 layers (set in Fine control)");
    expect(customPlacementWords(null, 41)).toBe("Custom: expert parts on the processor (set in Fine control)");
    expect(CUSTOM_PLACEMENT_HELP).toBe("Fine control sets where the model goes. Choose another option here to go back to it.");
  });

  it("sums the closed section: layers on the card, and changed", () => {
    expect(fineSummary(picture(), false, false)).toBe("Fine control · 30 of 41 layers on the graphics card");
    expect(fineSummary(picture(), false, true)).toBe("Fine control · 30 of 41 layers on the graphics card · changed");
    expect(fineSummary(picture({ layersAbout: true }), true, false)).toBe("Fine control · About 30 of 41 layers on Apple graphics");
    expect(fineSummary(picture({ graphics: null, layersOnGraphics: 0 }), false, true)).toBe(
      "Fine control · On the processor only · changed",
    );
    expect(fineSummary(null, false, true)).toBe("Fine control · changed");
    expect(fineSummary(picture({ layersOnGraphics: 41 }), false, false)).toBe("Fine control · All 41 layers on the graphics card");
  });

  it("says where the layers go in the picture, for every placement", () => {
    expect(pictureLayerWords(picture({ layersOnGraphics: 41 }), false)).toBe("All 41 layers on the graphics card.");
    expect(pictureLayerWords(picture(), false)).toBe("30 of 41 layers on the graphics card, 11 on the processor.");
    expect(pictureLayerWords(picture({ layersAbout: true, custom: false }), false)).toBe(
      "About 30 of 41 layers on the graphics card. The rest run on the processor. The exact number is decided when the model loads.",
    );
    expect(pictureLayerWords(picture({ graphics: null, layersOnGraphics: 0 }), false)).toBe("On the processor only.");
    expect(pictureLayerWords(picture({ layersOnGraphics: 41, expertLayersOnProcessor: 20 }), false)).toBe(
      "All 41 layers on the graphics card. Expert parts of 20 layers stay on the processor.",
    );
    expect(
      pictureLayerWords(picture({ units: 49, layersOnGraphics: 49, layersAbout: true, expertLayersOnProcessor: 19 }), false),
    ).toBe(
      "All 49 layers on the graphics card. Expert parts of about 19 layers stay on the processor. The exact split is decided when the model loads.",
    );
    // A Mac: one bar, no graphics bar, but layers on Apple graphics.
    expect(pictureLayerWords(picture({ unified: true, graphics: null }), true)).toBe(
      "30 of 41 layers on Apple graphics, 11 on the processor.",
    );
    expect(pictureLayerWords(picture({ units: null }), false)).toBeNull();
  });

  it("has a source line for every answer", () => {
    const off = { measuring: false, fineOpen: false };
    expect(pictureSourceWords({ kind: "measured" }, off)).toBe("Worked out for these settings.");
    expect(pictureSourceWords({ kind: "estimate", why: "quick" }, off)).toBe(
      "Rough estimate from the model file. Open Fine control to work out exact figures.",
    );
    expect(pictureSourceWords({ kind: "estimate", why: "quick" }, { measuring: true, fineOpen: true })).toBe(
      "Working out exact figures…",
    );
    // Fine control is open and the answer is still the quick estimate: it could not be worked out.
    expect(pictureSourceWords({ kind: "estimate", why: "quick" }, { measuring: false, fineOpen: true })).toBe(
      "Rough estimate from the model file. Exact figures couldn't be worked out for this file.",
    );
    expect(pictureSourceWords({ kind: "estimate", why: "failed" }, off)).toBe(
      "Rough estimate from the model file. Exact figures couldn't be worked out for this file.",
    );
    expect(pictureSourceWords({ kind: "estimate", why: "timedOut" }, off)).toBe(
      "Rough estimate from the model file. Working them out took too long.",
    );
    expect(pictureSourceWords({ kind: "estimate", why: "noTool", backend: "rocm" }, off)).toBe(
      "Rough estimate from the model file. The AMD graphics card (ROCm) download can't work out exact figures.",
    );
    expect(pictureSourceWords({ kind: "estimate", why: "noTool", backend: "vulkan" }, off)).toBe(
      "Rough estimate from the model file. Exact figures can't be worked out with this download.",
    );
    expect(pictureSourceWords({ kind: "estimate", why: "notReadable" }, off)).toBe(
      "Rough estimate. The model file's details couldn't be read.",
    );
    expect(pictureCaption(false)).toBe("Memory is counted the way Task Manager counts it, so it can differ from the download size.");
    expect(pictureCaption(true)).toContain("Activity Monitor");
  });

  it("gives each bar a title, a legend that adds up to the whole, and what it needs", () => {
    const g = graphicsBar();
    expect(barTitle(g, "graphics")).toBe("Graphics card · AMD Radeon RX 9070 XT · 16 GB");
    expect(barTitle(graphicsBar({ name: " " }), "graphics")).toBe("Graphics card · 16 GB");
    expect(barTitle(computerBar(), "computer")).toBe("Computer memory · 32 GB");
    expect(barTitle(computerBar({ totalBytes: gb(16) }), "shared")).toBe("Memory · shared by the processor and Apple graphics · 16 GB");
    expect(barLegend(g).map(legendWords)).toEqual([
      "Model 9.9 GB",
      "Conversation memory 1.2 GB",
      "Working space 0.6 GB",
      "Other programs 0.9 GB",
      "Free after loading 3.3 GB",
    ]);
    // The parts add up to the card's memory (the worked example: 15.9 GB).
    const sum = barLegend(g).reduce((a, i) => a + i.bytes, 0);
    expect(Math.abs(sum - g.totalBytes)).toBeLessThan(gb(0.01));
    expect(barLegend(computerBar()).map(legendWords)).toEqual([
      "Model 4.1 GB",
      "Conversation memory 0.4 GB",
      "Working space 0.3 GB",
      "Other programs 12 GB",
      "Free after loading 15.1 GB",
    ]);
    expect(needsWords(g)).toBe("Needs about 11.7 GB of the 15 GB free now.");
    expect(needsWords(graphicsBar({ freeAfterUnload: true }))).toBe(
      "Needs about 11.7 GB of the 15 GB free once the loaded model is unloaded.",
    );
    const reader = graphicsBar({ need: { model: gb(9.9), context: gb(1.2), compute: gb(0.6), imageReader: gb(0.9) } });
    expect(barLegend(reader).map(legendWords)).toContain("Image reader 0.9 GB");
    // More than is free: nothing is left, and the legend says no free part.
    const over = graphicsBar({ need: { model: gb(14), context: gb(1.2), compute: gb(0.6), imageReader: 0 } });
    expect(freeAfterLoading(over)).toBe(0);
    expect(barLegend(over).some((i) => i.part === "free")).toBe(false);
    expect(partsTotal({ model: gb(1), context: Number.NaN, compute: -1, imageReader: gb(1) })).toBe(gb(2));
    expect(appleLimitWords(gb(10.7))).toBe("Apple graphics can use up to 10.7 GB");
  });

  // 0.0.7 review m7: the saved copies of a long chat are their own item, up to how much,
  // never "Conversation memory", and "Free after loading" is what loading leaves.
  it("shows the saved copies of long chats apart on the computer's bar", () => {
    const withCopies = computerBar({ copiesBytes: gb(2.5) });
    expect(barLegend(withCopies).map(legendWords)).toEqual([
      "Model 4.1 GB",
      "Conversation memory 0.4 GB",
      "Working space 0.3 GB",
      "Other programs 12 GB",
      "Saved copies of long chats (up to 2.5 GB)",
      "Free after loading 15.1 GB",
    ]);
    expect(needsWords(withCopies)).toBe(needsWords(computerBar()));
    // None, nothing to show, or an older answer without the figure.
    for (const copiesBytes of [0, Number.NaN, -1, undefined]) {
      expect(barLegend(computerBar({ copiesBytes })).some((i) => i.part === "copies")).toBe(false);
    }
  });

  // Round 2: the computer's memory could not be read: no size, no free figure, no "other
  // programs", and the needs line says so instead of "of the 0 GB free".
  it("says when the computer's memory couldn't be read", () => {
    const unknown = computerBar({ totalBytes: 0, freeBytes: 0, otherBytes: 0, copiesBytes: gb(2.5) });
    expect(barTitle(unknown, "computer", true)).toBe("Computer memory");
    expect(barTitle(unknown, "shared", true)).toBe("Memory · shared by the processor and Apple graphics");
    expect(barLegend(unknown, true).map(legendWords)).toEqual([
      "Model 4.1 GB",
      "Conversation memory 0.4 GB",
      "Working space 0.3 GB",
      "Saved copies of long chats (up to 2.5 GB)",
    ]);
    expect(needsWords(unknown, true)).toBe("Needs about 4.8 GB. The computer's memory couldn't be read.");
    // Known: as before.
    expect(barTitle(computerBar(), "computer", false)).toBe("Computer memory · 32 GB");
    expect(needsWords(computerBar(), false)).toBe(needsWords(computerBar()));
  });

  it("warns once, with the figures, and with Mac words", () => {
    const opts = { apple: false, saveMemory: false };
    expect(pictureWarning(picture({ fits: "fits" }), opts)).toBeNull();
    expect(pictureWarning(picture({ fits: "partial" }), opts)).toBeNull();
    // 0.0.7 review M2: yellow only because not even one saved copy fits what is left.
    for (const fits of ["fits", "partial"] as const) {
      expect(pictureWarning(picture({ fits, copiesShort: true, computer: computerBar({ copiesBytes: gb(1.5) }) }), opts)).toBe(
        "Long chats will use about 1.5 GB more of the computer's memory, which may not have that much free.",
      );
    }
    expect(pictureWarning(picture({ fits: "fits", copiesShort: false, computer: computerBar({ copiesBytes: gb(1.5) }) }), opts)).toBeNull();
    const big = picture({
      fits: "wontFitGraphics",
      custom: false,
      graphics: graphicsBar({ need: { model: gb(13.8), context: gb(1.2), compute: gb(0.6), imageReader: 0 } }),
    });
    expect(pictureWarning(big, opts)).toBe(
      "This probably won't fit in the graphics card's memory: it needs about 15.6 GB and 15 GB is free. Choose As much as fits, or turn on Save memory.",
    );
    expect(pictureWarning({ ...big, custom: true }, opts)).toBe(
      "This probably won't fit in the graphics card's memory: it needs about 15.6 GB and 15 GB is free. Choose fewer layers or keep expert parts on the processor in Fine control, or turn on Save memory.",
    );
    // Save memory already on: the warning does not ask for it again.
    expect(pictureWarning(big, { apple: false, saveMemory: true })).toBe(
      "This probably won't fit in the graphics card's memory: it needs about 15.6 GB and 15 GB is free. Choose As much as fits.",
    );
    const all = picture({
      fits: "wontFitAtAll",
      graphics: graphicsBar({ freeBytes: gb(15.0), need: { model: gb(16), context: gb(1), compute: gb(1), imageReader: 0 } }),
      computer: computerBar({ freeBytes: gb(15.2), need: { model: gb(18), context: gb(1), compute: gb(1), imageReader: 0 } }),
    });
    expect(pictureWarning(all, opts)).toBe(
      "This probably needs more memory than this computer has free: about 38 GB, with 30.2 GB free. Choose less to remember, or a smaller download.",
    );
    expect(pictureWarning(picture({ fits: "tight" }), opts)).toBe(
      "It only just fits. Programs that use the graphics card, such as games or video, may stop it from loading.",
    );
    const mac = picture({ fits: "wontFitGraphics", custom: false, unified: true, graphics: null, graphicsLimitBytes: gb(10.7) });
    expect(pictureWarning(mac, { apple: true, saveMemory: false })).toBe(
      "This probably won't fit in Apple graphics' share of memory: it needs about 4.8 GB and 10.7 GB is free. Choose As much as fits, or turn on Save memory.",
    );
    expect(pictureWarning(picture({ fits: "tight" }), { apple: true, saveMemory: false })).toBe(
      "It only just fits. Programs that use Apple graphics, such as games or video, may stop it from loading.",
    );
    expect(wontFitQuestion(false)).toBe(
      "This probably won't fit in the graphics card's memory. If it doesn't, the model won't load, or part of it moves to the processor, which is slower.",
    );
    expect(wontFitQuestion(true)).toBe(
      "This probably won't fit in Apple graphics' share of memory. If it doesn't, the model won't load, or part of it moves to the processor, which is slower.",
    );
  });

  it("says where the loaded model went, in every variant", () => {
    expect(placementWords(placement(), false)).toBe("30 of 41 layers on the graphics card, 11 on the processor.");
    expect(placementWords(placement({ layersOnGraphics: 41 }), false)).toBe("All 41 layers on the graphics card.");
    expect(placementWords(placement({ layersAbout: true, custom: false }), false)).toBe(
      "About 30 of 41 layers on the graphics card, the rest on the processor.",
    );
    expect(placementWords(placement({ graphics: null, layersOnGraphics: 0 }), false)).toBe("On the processor only.");
    expect(placementWords(placement({ units: 49, layersOnGraphics: 49, layersAbout: true, expertLayersOnProcessor: 19 }), false)).toBe(
      "All 49 layers on the graphics card. Expert parts of about 19 layers are on the processor.",
    );
    expect(placementWords(placement({ units: 49, layersOnGraphics: 49, expertLayersOnProcessor: 20 }), false)).toBe(
      "All 49 layers on the graphics card. Expert parts of 20 layers are on the processor.",
    );
    expect(
      placementWords(
        placement({ layersOnGraphics: null, graphics: { name: "x", use: { model: gb(12.1), context: 0, compute: 0, imageReader: 0 } } }),
        false,
      ),
    ).toBe("About 12.1 GB of the model is on the graphics card, the rest on the processor.");
    // Only amounts known: "the rest on the processor" only when part of it is (As much as
    // fits, or expert parts chosen in Fine control); All of it puts all its layers on the card.
    expect(placementWords(placement({ custom: false, layersAbout: true, layersOnGraphics: null }), false)).toBe(
      "About 9.9 GB of the model is on the graphics card, the rest on the processor.",
    );
    expect(placementWords(placement({ custom: false, layersAbout: false, layersOnGraphics: null, units: null }), false)).toBe(
      "About 9.9 GB of the model is on the graphics card.",
    );
    expect(placementWords(placement({ custom: false, layersAbout: false, layersOnGraphics: null, units: null }), true)).toBe(
      "About 9.9 GB of the model is on Apple graphics.",
    );
    expect(placementWords(placement(), true)).toBe("30 of 41 layers on Apple graphics, 11 on the processor.");
    expect(modelUsesWords(placement().graphics!.use)).toBe(
      "The model uses 11.7 GB: 9.9 GB for itself, 1.2 GB conversation memory, 0.6 GB working space",
    );
    expect(modelUsesWords({ model: gb(1), context: gb(1), compute: gb(1), imageReader: gb(0.9) })).toBe(
      "The model uses 3.9 GB: 1 GB for itself, 1 GB conversation memory, 1 GB working space, 0.9 GB image reader",
    );
  });

  it("writes the usage line in each width, with Mac wording and missing figures", () => {
    const now = usage();
    expect(usageLine(now, "wide")).toBe("Graphics card 63% · 12.6 of 16 GB · Processor 12% · Memory 16.8 of 32 GB");
    expect(usageLine(now, "medium")).toBe("Graphics card 63% · 12.6/16 GB · Processor 12% · Memory 16.8/32 GB");
    expect(usageLine(now, "small")).toBe("Graphics card 63% · Processor 12% · Memory 53%");
    // The small bars beside the figures say the same, and draw nothing for a missing one.
    expect(usageParts(now, "wide").map((p) => [p.kind, p.share && Math.round(p.share * 100)])).toEqual([
      ["graphics", 63],
      ["graphicsMemory", 79],
      ["processor", 12],
      ["memory", 53],
    ]);
    expect(usageParts({ ...now, processorPercent: { kind: "measuring" } }, "small")[1]!.share).toBeNull();
    expect(usageIcons(now)).toEqual([
      { kind: "graphics", value: "63%", label: "Graphics card 63% busy" },
      { kind: "processor", value: "12%", label: "Processor 12% busy" },
      { kind: "memory", value: "53%", label: "Memory 53% in use" },
    ]);
    const mac = usage({
      unified: true,
      graphics: {
        kind: "value",
        value: { name: "Apple M2", busyPercent: { kind: "value", value: 40 }, memoryUsedBytes: { kind: "value", value: gb(6.1) }, memoryTotalBytes: gb(10.7) },
      },
      memory: { kind: "value", value: { usedBytes: gb(11.2), totalBytes: gb(16) } },
    });
    expect(usageLine(mac, "wide")).toBe("Apple graphics 40% · Processor 12% · Memory 11.2 of 16 GB");
    expect(usageLine(mac, "small")).toBe("Apple graphics 40% · Processor 12% · Memory 70%");
    // The first sample, and half a reading.
    const first = usage({ processorPercent: { kind: "measuring" } });
    expect(usageLine(first, "wide")).toBe("Graphics card 63% · 12.6 of 16 GB · Processor … · Memory 16.8 of 32 GB");
    const noBusy = usage();
    if (noBusy.graphics.kind === "value") noBusy.graphics.value.busyPercent = { kind: "notAvailable", why: "systemGivesNone" };
    expect(usageLine(noBusy, "wide")).toBe("Graphics card – · 12.6 of 16 GB · Processor 12% · Memory 16.8 of 32 GB");
    const noMemory = usage();
    if (noMemory.graphics.kind === "value") noMemory.graphics.value.memoryUsedBytes = { kind: "notAvailable", why: "readFailed" };
    expect(usageLine(noMemory, "wide")).toBe("Graphics card 63% · – of 16 GB · Processor 12% · Memory 16.8 of 32 GB");
    expect(usageIcons(noBusy)[0]).toEqual({ kind: "graphics", value: "–", label: "Graphics card: not available" });
    // No graphics card: the graphics part is left out.
    const none = usage({ graphics: { kind: "notAvailable", why: "noGraphicsCard" } });
    expect(usageLine(none, "wide")).toBe("Processor 12% · Memory 16.8 of 32 GB");
    expect(usageIcons(none).map((i) => i.kind)).toEqual(["processor", "memory"]);
    expect(usageLine(usage({ graphics: { kind: "notAvailable", why: "notReadHere" } }), "small")).toBe(
      "Graphics card – · Processor 12% · Memory 53%",
    );
    expect(percentWords({ kind: "value", value: 140 })).toBe("100%");
    expect(percentWords({ kind: "value", value: Number.NaN })).toBe("–");
  });

  it("says why a figure is missing, on its own row", () => {
    expect(usageGapWords("systemGivesNone", "graphicsBusy", false)).toBe("This computer doesn't tell apps how busy its graphics card is.");
    expect(usageGapWords("systemGivesNone", "graphicsMemory", false)).toBe(
      "This computer doesn't tell apps how much of its graphics memory is in use.",
    );
    expect(usageGapWords("systemGivesNone", "graphicsBusy", true)).toBe("This Mac doesn't tell apps how busy Apple graphics is.");
    expect(usageGapWords("notReadHere", "graphicsBusy", false)).toBe("harnessUI can't read this graphics card on this system yet.");
    expect(usageGapWords("readFailed", "processor", false)).toBe("Couldn't read this just now.");
    expect(USAGE_MENU).toEqual({
      title: "This computer right now",
      privacy: "Read on this computer only while you can see it. Nothing is sent anywhere.",
    });
    for (const gap of ["noGraphicsCard", "systemGivesNone", "notReadHere", "readFailed"] as const) {
      for (const what of ["graphicsBusy", "graphicsMemory", "processor", "memory"] as const) {
        plain(usageGapWords(gap, what, false));
        expect(usageGapWords(gap, what, true)).not.toMatch(/graphics card's|its graphics card/);
      }
    }
  });
});

describe("compare-fit-words: \"Will it fit on this computer?\" in plain words", () => {
  const GIB = 1024 ** 3;
  // The 0.0.4 sentence the backend still sends: never shown.
  const fit = (over: Partial<FitResult>): FitResult => ({
    verdict: "green",
    neededBytes: 4.1 * GIB,
    availableBytes: 14.6 * GIB,
    suggestedCtx: null,
    partialOffload: false,
    device: "graphicsCard",
    computerBytes: 0,
    computerFreeBytes: 0,
    computerShort: false,
    sentence: "Needs about 4.4 GB; your GPU has 15.7 GB free. Fits.",
    ...over,
  });

  it("says what it needs and what is free where it would run, counted the way Task Manager counts memory", () => {
    expect(fitLine(fit({}))).toBe("Needs about 4.1 GB; this computer has 14.6 GB free on the graphics card.");
    expect(fitLine(fit({ device: "appleGraphics", availableBytes: 10.7 * GIB }))).toBe(
      "Needs about 4.1 GB; Apple graphics can use up to 10.7 GB on this Mac.",
    );
    expect(fitLine(fit({ device: "processor", availableBytes: 11.2 * GIB }))).toBe(
      "Needs about 4.1 GB; this computer has 11.2 GB free. It would run on the processor.",
    );
  });

  it("says what a yellow or red verdict means, with token counts in words, and never repeats the verdict", () => {
    const card = "this computer has 14.6 GB free on the graphics card.";
    expect(fitLine(fit({ verdict: "yellow", neededBytes: 9.5 * GIB, suggestedCtx: 16384 }))).toBe(
      `Needs about 9.5 GB; ${card} It has room if it remembers up to 16,384 tokens, about 12,000 words.`,
    );
    expect(fitLine(fit({ verdict: "yellow", neededBytes: 18.3 * GIB, partialOffload: true }))).toBe(
      `Needs about 18.3 GB; ${card} Part of it would run on the processor, which is slower.`,
    );
    expect(fitLine(fit({ verdict: "yellow", neededBytes: 14 * GIB }))).toBe(`Needs about 14 GB; ${card} It only just fits.`);
    expect(fitLine(fit({ verdict: "red", neededBytes: 48 * GIB }))).toBe(
      `Needs about 48 GB; ${card} There is not enough memory free for it, even with part of it in the computer's memory.`,
    );
    // On the processor some memory is kept for other programs, so "has more free than it
    // needs" can still be too large: said, not left as a puzzle. A model too large to run
    // is never said to run on the processor (compare-fit-minors).
    expect(fitLine(fit({ verdict: "red", device: "processor", neededBytes: 10.5 * GIB, availableBytes: 11.2 * GIB }))).toBe(
      "Needs about 10.5 GB; this computer has 11.2 GB free. There is not enough memory free to run it on the processor. Part of that memory is kept free for other programs.",
    );
    for (const verdict of Object.keys(VERDICTS) as Verdict[]) {
      for (const device of ["graphicsCard", "appleGraphics", "processor"] as const) {
        for (const extra of [{}, { suggestedCtx: 8192 }, { partialOffload: true }]) {
          const line = fitLine(fit({ verdict, device, ...extra }));
          plain(line);
          expect(line).not.toMatch(/Fits|GPU|CPU|context|layer|your /);
          // Token counts always come with words, never as a bare number.
          expect(line).not.toMatch(/\d{4}/);
          expect(line.endsWith(".")).toBe(true);
        }
      }
    }
  });

  // compare-fit-minors (2): "It would run on the processor" only when it would run.
  it("says a model runs on the processor only when it would, and what is short when it is too large", () => {
    const cpu = { device: "processor" as const, availableBytes: 11.2 * GIB };
    expect(fitLine(fit({ ...cpu, verdict: "red", neededBytes: 12.5 * GIB }))).toBe(
      "Needs about 12.5 GB; this computer has 11.2 GB free. There is not enough memory free to run it on the processor.",
    );
    expect(fitLine(fit({ ...cpu, verdict: "red", neededBytes: 12.5 * GIB, suggestedCtx: 8192 }))).toBe(
      "Needs about 12.5 GB; this computer has 11.2 GB free. There is not enough memory free to run it on the processor. " +
        "It has room if it remembers up to 8,192 tokens, about 6,000 words.",
    );
    expect(fitLine(fit({ ...cpu, verdict: "yellow", neededBytes: 9 * GIB, suggestedCtx: 8192 }))).toBe(
      "Needs about 9 GB; this computer has 11.2 GB free. It would run on the processor. " +
        "It has room if it remembers up to 8,192 tokens, about 6,000 words.",
    );
    expect(fitLine(fit({ device: "appleGraphics", availableBytes: 10.7 * GIB, verdict: "red", neededBytes: 30 * GIB }))).toBe(
      "Needs about 30 GB; Apple graphics can use up to 10.7 GB on this Mac. There is not enough memory free for it on this Mac.",
    );
    for (const device of ["graphicsCard", "appleGraphics", "processor"] as const) {
      for (const extra of [{}, { suggestedCtx: 8192 }, { neededBytes: 9 * GIB }, { computerBytes: 3 * GIB }]) {
        const red = fitLine(fit({ verdict: "red", device, ...extra }));
        expect(red).not.toMatch(/would run|It only just fits|which is slower/);
        expect(red).toMatch(/There is not enough memory free/);
        expect(fitLine(fit({ verdict: "green", device, ...extra })).includes("It would run on the processor.")).toBe(device === "processor");
      }
    }
  });

  // 0.0.7 review (M2, m3, m5): the saved copies of a long chat are never part of the need or
  // of the computer's part, never make a model too large, and are said apart.
  it("says the saved copies of long chats apart, never as the computer's part", () => {
    // Part of it on the processor (an estimate without the model's placement): the need and
    // the card's free memory, then why it is yellow; no "in all" split made of the copies.
    const partial = fit({ verdict: "yellow", neededBytes: 14.1 * GIB, availableBytes: 12 * GIB, partialOffload: true, copiesBytes: 2.5 * GIB });
    expect(fitLine(partial)).toBe(
      "Needs about 14.1 GB; this computer has 12 GB free on the graphics card. Part of it would run on the processor, which is slower.",
    );
    // Yellow only because not even one copy fits what is left: said, never "only just fits".
    const short = fit({ verdict: "yellow", copiesBytes: 1.5 * GIB, copiesShort: true });
    expect(fitLine(short)).toBe(
      "Needs about 4.1 GB; this computer has 14.6 GB free on the graphics card. " +
        "Long chats will use about 1.5 GB more of the computer's memory, which may not have that much free.",
    );
    // Copies that fit: nothing more to say.
    expect(fitLine(fit({ copiesBytes: 2.5 * GIB }))).toBe("Needs about 4.1 GB; this computer has 14.6 GB free on the graphics card.");
    // The computer's memory could not be read.
    expect(fitLine(fit({ computerUnknown: true, copiesBytes: 2.5 * GIB }))).toBe(
      "Needs about 4.1 GB; this computer has 14.6 GB free on the graphics card. The computer's memory couldn't be read. " +
        "Long chats will use up to 2.5 GB of it.",
    );
    expect(fitLine(fit({ computerUnknown: true }))).toBe(
      "Needs about 4.1 GB; this computer has 14.6 GB free on the graphics card. The computer's memory couldn't be read.",
    );
    // An answer without the fields reads as before.
    expect(fitLine(fit({ verdict: "yellow" }))).toContain("It only just fits.");
    for (const line of [fitLine(short), fitLine(partial)]) {
      plain(line);
      expect(line).not.toMatch(/checkpoint|KV|cache|SWA|context|in all/i);
    }
  });

  // compare-fit-minors (1): with part of the model in the computer's memory, the line
  // gives the whole need and how it is split, never only the card's share.
  it("gives the whole need and how it is split when part of it is in the computer's memory", () => {
    // `installed_answers_follow_the_one_verdict`: As much as fits on a 4 GB card.
    const partial = fit({ verdict: "yellow", neededBytes: 2.7 * GIB, availableBytes: 3.7 * GIB, computerBytes: 1.9 * GIB, partialOffload: true });
    expect(fitLine(partial)).toBe(
      "Needs about 4.6 GB in all: 2.7 GB on the graphics card, which has 3.7 GB free, and 1.9 GB in the computer's memory. " +
        "Part of it would run on the processor, which is slower.",
    );
    // All of it on the card but its input part, which stays in the computer's memory.
    expect(fitLine(fit({ neededBytes: 4.1 * GIB, computerBytes: 0.3 * GIB }))).toBe(
      "Needs about 4.4 GB in all: 4.1 GB on the graphics card, which has 14.6 GB free, and 0.3 GB in the computer's memory.",
    );
    // A computer's part too small to show is left out; on Apple graphics and the processor
    // the amount already counts all of it.
    expect(fitLine(fit({ computerBytes: 0.01 * GIB }))).toBe("Needs about 4.1 GB; this computer has 14.6 GB free on the graphics card.");
    expect(fitLine(fit({ device: "appleGraphics", availableBytes: 10.7 * GIB, computerBytes: 2 * GIB }))).toBe(
      "Needs about 4.1 GB; Apple graphics can use up to 10.7 GB on this Mac.",
    );
    // Whenever part of it would run on the processor on a graphics card, the line names
    // the computer's part, so "needs less than is free" never stands alone.
    const splits: [number, number, number][] = [
      [2.7, 3.7, 1.9],
      [13.6, 14.6, 6.4],
      [6.6, 6.5, 0.3],
    ];
    for (const [needed, free, computer] of splits) {
      const line = fitLine(fit({ verdict: "yellow", neededBytes: needed * GIB, availableBytes: free * GIB, computerBytes: computer * GIB, partialOffload: true }));
      expect(line).toContain(`${computer} GB in the computer's memory`);
      expect(line).toContain(`Needs about ${Math.round((needed + computer) * 10) / 10} GB in all`);
      plain(line);
      expect(line).not.toMatch(/Fits|GPU|CPU|context|layer|your /);
    }
  });

  // compare-fit-minors r2: on a graphics card a model is too large either because its part
  // in the computer's memory does not fit there (the backend's `computerShort`: always so
  // with As much as fits, whose card share leaves room on the card) or because the whole
  // does not fit even with part of it in the computer's memory. The line says which, and
  // gives the computer's free memory as Settings for this model's second bar does.
  it("says the computer's memory is short when its part does not fit there, with how much is free", () => {
    // As much as fits: the card's share fits its free memory; the computer's part does not.
    expect(
      fitLine(
        fit({
          verdict: "red",
          neededBytes: 2.7 * GIB,
          availableBytes: 3.7 * GIB,
          computerBytes: 1.9 * GIB,
          computerFreeBytes: 1.5 * GIB,
          computerShort: true,
          partialOffload: true,
        }),
      ),
    ).toBe(
      "Needs about 4.6 GB in all: 2.7 GB on the graphics card, which has 3.7 GB free, and 1.9 GB in the computer's memory. " +
        "The computer's memory has 1.5 GB free, not enough for its part.",
    );
    // Fine control with part of it kept in the computer's memory: the card could hold all
    // of it, and the computer's memory has more free than its part needs, less what is kept
    // for other programs. Said, as on the processor, not left as a puzzle.
    expect(
      fitLine(
        fit({ verdict: "red", neededBytes: 5 * GIB, computerBytes: 5 * GIB, computerFreeBytes: 6 * GIB, computerShort: true }),
      ),
    ).toBe(
      "Needs about 10 GB in all: 5 GB on the graphics card, which has 14.6 GB free, and 5 GB in the computer's memory. " +
        "The computer's memory has 6 GB free, not enough for its part. Part of that memory is kept free for other programs.",
    );
    // A shorter memory that leaves room still follows.
    expect(
      fitLine(
        fit({
          verdict: "red",
          neededBytes: 2.7 * GIB,
          availableBytes: 3.7 * GIB,
          computerBytes: 1.9 * GIB,
          computerFreeBytes: 1.5 * GIB,
          computerShort: true,
          suggestedCtx: 8192,
        }),
      ),
    ).toBe(
      "Needs about 4.6 GB in all: 2.7 GB on the graphics card, which has 3.7 GB free, and 1.9 GB in the computer's memory. " +
        "The computer's memory has 1.5 GB free, not enough for its part. It has room if it remembers up to 8,192 tokens, about 6,000 words.",
    );
    // The whole does not fit even with part of it in the computer's memory, whose part
    // fits: the sentence about the whole stays.
    expect(
      fitLine(
        fit({ verdict: "red", neededBytes: 9 * GIB, availableBytes: 3.7 * GIB, computerBytes: 0.3 * GIB, computerFreeBytes: 3 * GIB }),
      ),
    ).toBe(
      "Needs about 9.3 GB in all: 9 GB on the graphics card, which has 3.7 GB free, and 0.3 GB in the computer's memory. " +
        "There is not enough memory free for it, even with part of it in the computer's memory.",
    );
    // Only a graphics card's Too large names the computer's part; elsewhere the amount
    // already counts all of it, and a model that fits is never said to be short.
    for (const device of ["appleGraphics", "processor"] as const) {
      const line = fitLine(fit({ verdict: "red", device, computerFreeBytes: 1.5 * GIB, computerShort: true }));
      expect(line).toMatch(/There is not enough memory free/);
      expect(line).not.toMatch(/for its part/);
    }
    for (const verdict of ["green", "yellow"] as const) {
      expect(fitLine(fit({ verdict, computerBytes: 1.9 * GIB, computerFreeBytes: 1.5 * GIB, computerShort: true }))).not.toMatch(
        /not enough|for its part/,
      );
    }
    const short: [number, number][] = [
      [1.9, 1.5],
      [5, 6],
      [0.3, 0.2],
    ];
    for (const [computer, free] of short) {
      const line = fitLine(
        fit({ verdict: "red", neededBytes: 2.7 * GIB, computerBytes: computer * GIB, computerFreeBytes: free * GIB, computerShort: true }),
      );
      expect(line).toContain(`The computer's memory has ${free} GB free, not enough for its part.`);
      expect(line).not.toMatch(/There is not enough memory free|would run|which is slower/);
      expect(line.includes("Part of that memory is kept free for other programs.")).toBe(computer <= free);
      plain(line);
      expect(line).not.toMatch(/Fits|GPU|CPU|context|layer|your /);
    }
  });
});

describe("0.1.0 Studio: the saved lists in plain words", () => {
  const now = new Date(2026, 10, 18, 12).getTime();

  it("names the day a list was saved, with the year only when it is not this year", () => {
    expect(listsUpdatedWords("OpenRouter", new Date(2026, 10, 17, 9).getTime(), now)).toBe("OpenRouter's lists updated 17 Nov");
    expect(listsUpdatedWords("OpenAI", new Date(2025, 0, 3).getTime(), now)).toBe("OpenAI's lists updated 3 Jan 2025");
    expect(listsUpdatedWords("OpenAI", null, now)).toBe("OpenAI's lists: none saved yet");
  });

  it("offers an endpoint's lists by what its company makes", () => {
    expect(getListWords("OpenRouter", "openrouter")).toBe("Get OpenRouter's picture and video models");
    expect(getListWords("Work key", "openai")).toBe("Get Work key's picture models");
  });
});

describe("0.1.0 Studio: the viewer and the gallery in plain words", () => {
  it("says when a run was made with the day, the year and the time", () => {
    expect(madeWords(new Date(2026, 10, 17, 14, 2).getTime())).toBe("17 Nov 2026 14:02");
    expect(madeWords(new Date(2025, 0, 3, 9, 30).getTime())).toBe("3 Jan 2025 09:30");
  });

  it("names what a delete removes by how many and of which kind", () => {
    expect(STUDIO_DELETE.title(1, ["image"])).toBe("Delete this picture?");
    expect(STUDIO_DELETE.title(1, ["video"])).toBe("Delete this video?");
    expect(STUDIO_DELETE.title(3, ["image", "image", "image"])).toBe("Delete 3 pictures?");
    expect(STUDIO_DELETE.title(2, ["video", "video"])).toBe("Delete 2 videos?");
    expect(STUDIO_DELETE.title(2, ["image", "video"])).toBe("Delete 2 results?");
  });

  it("puts the pieces components join together in words, here and not in the components", () => {
    expect(GET_MODELS.gpu("Radeon RX 7600", "8 GB")).toBe("Radeon RX 7600 · 8 GB graphics memory");
    expect(DOWNLOAD_LOCAL.verdictLine("video", "you may use them commercially")).toBe(
      "Videos you make: you may use them commercially",
    );
    expect(STUDIO_REFS.chooseFor("Start frame")).toBe(`Start frame: ${STUDIO_REFS.choose}`);
    expect(INSTALLED_STUDIO_LINE.lead(2, 12e9)).toBe(`${INSTALLED_STUDIO_LINE.models(2, 12e9)} · `);
  });

  it("reads a tile's prompt cut to its start, never the whole of a long one", () => {
    const short = "A lighthouse on a rocky coast at dusk";
    expect(STUDIO_TILE.open("image", 2, 4, short)).toBe(`Open picture 2 of 4: ${short}`);
    const long = `A lighthouse on a rocky coast at dusk, in watercolour, ${"waves crashing ".repeat(2000)}`;
    const open = STUDIO_TILE.open("image", 2, 4, long);
    expect(open).toBe("Open picture 2 of 4: A lighthouse on a rocky coast at dusk, in watercolour, waves crashing wa…");
    expect(STUDIO_TILE.select("video", 1, 1, long)).toBe(
      "Select video: A lighthouse on a rocky coast at dusk, in watercolour, waves crashing wa…",
    );
    // On one line, and never half of a character.
    expect(STUDIO_TILE.open("image", 1, 1, "two\nlines")).toBe("Open picture: two lines");
    const emoji = "🌊".repeat(100);
    expect(STUDIO_TILE.open("image", 1, 1, emoji)).toBe(`Open picture: ${"🌊".repeat(72)}…`);
    expect(STUDIO_TILE.open("image", 1, 1, "  ")).toBe("Open picture");
  });
});

describe("a repository's file labels (Task S6)", () => {
  it("says what each file is, with the model type and never the engine's words", () => {
    expect(FILE_LABEL.works("SDXL", "picture", null, 0)).toBe("Works in Studio · SDXL picture model");
    expect(FILE_LABEL.works(typeName("wan2", "wan22-t2v"), "video", "high", 14_288_000_000)).toBe(
      "Works in Studio · Wan 2.2 video model, 14B, high-noise part",
    );
    expect(FILE_LABEL.lora("FLUX.1")).toBe("LoRA for FLUX.1");
    expect(FILE_LABEL.lora(null)).toBe("LoRA for an unknown model type");
    expect(FILE_LABEL.extra("vae")).toBe("Extra file · Decoder (VAE)");
    expect(FILE_LABEL.cannotRun("lumina2")).toBe(
      "Can't run in Studio: This is a Lumina 2 model, which the Studio engine can't run",
    );
    expect(FILE_LABEL.cannotRun("pickle")).toBe("Can't run in Studio: Studio can't read .ckpt files");
    expect(FILE_LABEL.notRead("needsToken")).toBe("Add a Hugging Face token in Settings to read this file");
    expect(FILE_LABEL.notRead("needsTerms")).toBe("Accept the model's terms on Hugging Face first");
    expect(FILE_LABEL.notRead("budget")).toBe("Not read: Studio reads 24 files per repository");
    expect(FILE_LABEL.notRead("failed")).toBe("Couldn't read this file");
  });

  it("says a file packed for another program can't run, by its format and never as a model that works", () => {
    // The 0.2.1 page called the owner's 3.7 GB bitsandbytes file "Fits", and offered it.
    expect(FILE_LABEL.cannotRun("bnb4")).toBe(
      "Can't run in Studio: This file is packed in a 4-bit format made for another program (bitsandbytes), which the Studio engine can't read",
    );
    expect(FILE_LABEL.cannotRun("bnb8")).toBe(
      "Can't run in Studio: This file is packed in an 8-bit format made for another program (bitsandbytes), which the Studio engine can't read",
    );
    expect(FILE_LABEL.cannotRun("torchao")).toBe(
      "Can't run in Studio: This file is packed in a format made for another program (torchao), which the Studio engine can't read",
    );
    expect(FILE_LABEL.cannotRun("nvfp4")).toBe(
      "Can't run in Studio: This file is packed in a 4-bit format made for another program (NVFP4), which the Studio engine can't read",
    );
    expect(verdictBadgeWords({ cannotRun: { reason: "bnb4", version: "qwen-image-2.1" } }, true)).toBe(
      "Can't run: 4-bit bitsandbytes",
    );
    expect(verdictBadgeWords({ cannotRun: { reason: "bnb8", version: null } }, true)).toBe("Can't run: 8-bit bitsandbytes");
    expect(verdictBadgeWords({ cannotRun: { reason: "torchao", version: null } }, true)).toBe("Can't run: torchao file");
    expect(verdictBadgeWords({ cannotRun: { reason: "nvfp4", version: null } }, true)).toBe("Can't run: 4-bit NVFP4");
    expect(fileLabelWords({ cannotRun: { reason: "bnb4", version: "qwen-image-2.1" } }, "nf4/model.safetensors")).not.toMatch(
      /Works|Fits/,
    );
  });

  it("names a pickle file's own extension, and a file's type by its recipe first", () => {
    expect(fileLabelWords({ cannotRun: { reason: "pickle", version: null } }, "weights/model.PTH")).toBe(
      "Can't run in Studio: Studio can't read .pth files",
    );
    const kontext = {
      works: { version: "flux", recipe: "flux1-kontext", kind: "pictureEdit", part: null, parameters: 0, folder: false },
    } as const;
    expect(fileLabelWords(kontext, "k.gguf")).toBe("Works in Studio · FLUX.1 Kontext picture edit model");
    expect(fileLabelWords({ lora: { base: "sdxl" } }, "x.safetensors")).toBe("LoRA for SDXL");
    expect(typeName("qwen-image", "qwen-image-edit-2509")).toBe("Qwen-Image Edit");
    expect(typeName("ltxav", "ltx25-dev")).toBe("LTX-2.5");
    expect(typeName("ltxav", "ltx23-dev")).toBe("LTX-2.3");
    expect(typeName("wan2.2-ti2v", null)).toBe("Wan 2.2 5B");
  });

  it("a search hit's verdict reads as a file's label; a name that says nothing, nothing", () => {
    expect(verdictWords({ works: { version: "sdxl", kind: "picture", recipe: null } })).toBe(
      "Works in Studio · SDXL picture model",
    );
    // Final review, area 3, I3: Wan 2.2 A14B reads as `wan2`; its recipe names it.
    expect(verdictWords({ works: { version: "wan2", kind: "video", recipe: "wan22-t2v" } })).toBe(
      "Works in Studio · Wan 2.2 video model",
    );
    expect(verdictWords({ lora: { base: null } })).toBe("LoRA for an unknown model type");
    expect(verdictWords({ cannotRun: { reason: "svd", version: null } })).toBe(
      "Can't run in Studio: This is a Stable Video Diffusion model, which the Studio engine can't run",
    );
    expect(verdictWords("unknown")).toBeNull();
  });

  it("every version, kind and slot has its words, none an engine identifier", () => {
    for (const [word, name] of Object.entries(VERSION_NAME)) {
      expect(name, word).not.toBe("");
      expect(name, word).not.toBe(word);
    }
    expect(Object.keys(VERSION_NAME)).toHaveLength(62);
    expect(Object.values(KIND_WORD)).toEqual(["picture", "picture edit", "video"]);
    expect(Object.keys(SLOT_LABEL)).toHaveLength(16);
    expect(SLOT_LABEL.t5xxl).toBe("Text encoder (T5-XXL)");
    expect(SLOT_LABEL.llm).toBe("Text encoder (language model)");
    expect(SLOT_LABEL.tokenizer).toBe("Tokenizer");
  });

  it("writes a model's parameters as people read them", () => {
    expect(parameterWords(14_288_000_000)).toBe("14B");
    expect(parameterWords(2_567_000_000)).toBe("2.6B");
    expect(parameterWords(860_000_000)).toBe("860M");
  });
});

describe("Get models' words (Task U5)", () => {
  it("a result's verdict badge says what Studio can do with it, in short, never the engine's words", () => {
    expect(verdictBadgeWords({ works: { version: "sdxl", kind: "picture", recipe: "sdxl-checkpoint" } }, true)).toBe(
      "Works in Studio · SDXL",
    );
    expect(verdictBadgeWords({ works: { version: "wan2", kind: "video", recipe: "wan22-t2v" } }, true)).toBe(
      "Works in Studio · Wan 2.2",
    );
    expect(verdictBadgeWords({ works: { version: "wan2", kind: "video", recipe: null } }, false)).toBe(
      "Works in Studio · Wan 2.1",
    );
    expect(verdictBadgeWords({ lora: { base: "flux" } }, false)).toBe("LoRA for FLUX.1");
    expect(verdictBadgeWords({ lora: { base: null } }, true)).toBe("LoRA for an unknown model type");
    expect(verdictBadgeWords({ cannotRun: { reason: "lumina2", version: null } }, true)).toBe("Can't run: Lumina 2");
    expect(verdictBadgeWords("unknown", false)).toBe("Open to check");
    expect(verdictBadgeWords("unknown", true)).toBe("Not recognised");
    const reasons = [
      "lumina2", "ltxVideo09", "hunyuanVideo1", "svd", "unknownWeights", "sharded", "pickle", "noSha", "adapter",
      "needsControlFrames", "needsAudio", "upscaler", "folderModel", "notThisEngine", "ltx2", "bnb4", "bnb8", "torchao",
      "nvfp4",
    ] as const;
    for (const reason of reasons) {
      const words = VERDICT.cantRun(reason);
      expect(words).toMatch(/^Can't run: \S/);
      // No engine identifier: none of the camelCase reason words.
      if (/[A-Z]/.test(reason)) expect(words, reason).not.toContain(reason);
      expect(words.length, reason).toBeLessThanOrEqual(36);
    }
  });

  it("says when a result was updated, from today to years ago", () => {
    const now = new Date(2026, 10, 25, 12).getTime();
    const day = 86_400_000;
    expect(updatedWhen(now - 3_600_000, now)).toBe("today");
    expect(updatedWhen(now + 3_600_000, now)).toBe("today");
    expect(updatedWhen(now - day, now)).toBe("yesterday");
    expect(updatedWhen(now - 3 * day, now)).toBe("3 days ago");
    expect(updatedWhen(now - 8 * day, now)).toBe("a week ago");
    expect(updatedWhen(now - 26 * day, now)).toBe("3 weeks ago");
    expect(updatedWhen(now - 40 * day, now)).toBe("a month ago");
    expect(updatedWhen(now - 200 * day, now)).toBe("6 months ago");
    expect(updatedWhen(now - 800 * day, now)).toBe("2 years ago");
    expect(GET_MODELS.updated(updatedWhen(now - 3 * day, now))).toBe("updated 3 days ago");
    expect(GET_MODELS.downloads(48_213)).toBe("48.2k downloads");
    expect(GET_MODELS.likes(1)).toBe("1 like");
  });
});

describe("Studio's words for LoRAs, importing and set-up (Task S12)", () => {
  it("keep the briefed wording", async () => {
    const w = await import("./words");
    expect(w.LORAS).toMatchObject({
      title: "LoRAs",
      add: "Add",
      remove: "Remove",
      strength: "Strength",
      highNoise: "High-noise part",
      mayNotFit: "may not fit this model",
      none: "No LoRAs yet",
      unknownType: "LoRA for an unknown model type",
    });
    expect(w.IMPORT.copy).toBe("Copy it into Studio's models folder");
    expect(w.SETUP.untested).toBe("untested set-up");
    expect(w.LOCAL_WARNING.mayNotFit("it needs 24 GB")).toBe(
      "May not fit this computer: it needs 24 GB. It may fail or be very slow.",
    );
    expect(w.INPUT_ROLE.label).toMatchObject({ source: "Picture to change", mask: "Mask", control: "Control picture" });
    expect(w.STUDIO_REFS.role).toBe(w.INPUT_ROLE.label);
  });

  // Task M1 (Task P1's minor): a reason that is a whole sentence already ends with its full stop,
  // and the warning read "… than this computer has.. It may fail or be very slow."
  it("ends each sentence of the fit warning with one full stop, whatever the reason ends with", async () => {
    const { LOCAL_WARNING } = await import("./words");
    expect(LOCAL_WARNING.mayNotFit("It needs more memory than this computer has.")).toBe(
      "May not fit this computer: It needs more memory than this computer has. It may fail or be very slow.",
    );
    expect(LOCAL_WARNING.mayNotFit("Choose this model's type and files first.")).toBe(
      "May not fit this computer: Choose this model's type and files first. It may fail or be very slow.",
    );
    expect(LOCAL_WARNING.mayNotFit("needs 6 GB of graphics memory")).toBe(
      "May not fit this computer: needs 6 GB of graphics memory. It may fail or be very slow.",
    );
    // A reason that ends with a question or an exclamation mark, or with spaces, keeps its own.
    expect(LOCAL_WARNING.mayNotFit("Is the graphics card in use?")).toBe(
      "May not fit this computer: Is the graphics card in use? It may fail or be very slow.",
    );
    expect(LOCAL_WARNING.mayNotFit("it needs 24 GB. ")).toBe("May not fit this computer: it needs 24 GB. It may fail or be very slow.");
    for (const reason of ["a", "a.", "a. ", "a..", "a?", "a!", "a…"]) {
      expect(LOCAL_WARNING.mayNotFit(reason), reason).not.toMatch(/\.\.|[.?!…]\./u);
    }
  });

  it("no wording says a model is not for this computer", async () => {
    const w = (await import("./words")) as Record<string, unknown>;
    const found: string[] = [];
    const seen = new Set<unknown>();
    // Every string reachable from the exports; a function is called with a few plain arguments.
    const walk = (v: unknown, depth: number): void => {
      if (typeof v === "string") found.push(v);
      else if (depth > 6 || v === null || seen.has(v)) return;
      else if (typeof v === "function") {
        seen.add(v);
        for (const args of [["x"], ["x", 1], [1, 2], [1], [null], []]) {
          try {
            walk((v as (...a: unknown[]) => unknown)(...args), depth + 1);
          } catch {
            // Not that shape of argument.
          }
        }
      } else if (typeof v === "object") {
        seen.add(v);
        for (const x of Object.values(v)) walk(x, depth + 1);
      }
    };
    for (const v of Object.values(w)) walk(v, 0);
    expect(found.length).toBeGreaterThan(1000);
    expect(found.filter((t) => /Not for this computer/i.test(t))).toEqual([]);
    expect(found.filter((t) => t.includes("needs a graphics card or an Apple-silicon Mac"))).toEqual([]);
  });

  it("word every reason a set-up can meet, none as its code", async () => {
    const w = await import("./words");
    for (const text of [...Object.values(w.SETUP.problem), ...Object.values(w.SETUP.source)]) {
      expect(text).not.toMatch(/hf_|studio_|^[a-z]+-[a-z]+$/);
    }
    expect(Object.keys(w.SETUP.problem).sort()).toEqual(["hf_needs_terms", "hf_needs_token", "studio_setup_incomplete"]);
    expect(Object.keys(w.SETUP.source)).toHaveLength(9);
  });
});

describe("the detail panel's words (Task U6)", () => {
  it("keep the briefed wording", async () => {
    const w = await import("./words");
    expect(w.MODEL_DETAIL).toMatchObject({
      mainFile: "Main file",
      best: "Best for this computer",
      extras: "Extra files Studio adds",
      alreadyHere: "already on this computer",
      chooseFile: "Choose a file",
      download: "Download",
      needsToken: w.SETUP.problem.hf_needs_token,
      downloadLora: "Download LoRA",
    });
    expect(w.MODEL_DETAIL.total("4.6 GB")).toBe("Total to download: 4.6 GB");
    // The refused download's own sentence stays what it was (the backend's words).
    expect(w.SETUP.problem.studio_setup_incomplete).toBe("Choose a file for each part first.");
    expect(w.MODEL_DETAIL.duty("Keep the licence with the files.")).toBe("The licence asks you to keep the licence with the files.");
    expect(w.SETUP.anyway).toBe("Download file anyway");
    expect(w.SETUP.modelType).toBe("Model type");
  });

  it("name what is missing, and what is not known, instead of promising what Studio adds", async () => {
    const w = await import("./words");
    // The sentence under a Download that is off names the parts, each once, in plain words.
    expect(w.MODEL_DETAIL.missingWhy(["llm"])).toBe("Choose a file for the text encoder first.");
    expect(w.MODEL_DETAIL.missingWhy(["llm", "vae"])).toBe("Choose a file for the text encoder and the decoder first.");
    expect(w.MODEL_DETAIL.missingWhy(["llm", "t5xxl", "vae"])).toBe(
      "Choose a file for the text encoder and the decoder first.",
    );
    expect(w.MODEL_DETAIL.missingWhy(["clip-l", "clip-g", "vae"])).toBe(
      "Choose a file for the CLIP-L text encoder, the CLIP-G text encoder and the decoder first.",
    );
    expect(w.MODEL_DETAIL.missingWhy([])).toBe(w.SETUP.problem.studio_setup_incomplete);
    // A total with a part missing is a floor, and says so.
    expect(w.MODEL_DETAIL.totalSoFar("7.7 GB", 2)).toBe("At least 7.7 GB, and more once you choose the 2 missing files.");
    expect(w.MODEL_DETAIL.totalSoFar("7.7 GB", 1)).toBe("At least 7.7 GB, and more once you choose the missing file.");
    expect(w.MODEL_DETAIL.extrasNeeded).toBe("Files this model needs");
    expect(w.MODEL_DETAIL.noFile).toBe("Studio can't add this one. Choose a file.");
    expect(w.MODEL_DETAIL.noFile).not.toMatch(/yet/);
    expect(w.MODEL_DETAIL.fitLater).toBe("Fit is checked once every file is chosen.");
    // A recognised model with a part missing is not "Works".
    const needs = { needsFiles: { version: "qwen-image-2.1", kind: "picture", recipe: "qwen-image-21" } } as const;
    expect(w.verdictBadgeWords(needs, true)).toBe("Needs files · Qwen-Image 2.1");
    expect(w.verdictWords(needs)).toBe("Needs files · Qwen-Image 2.1");
    expect(w.verdictBadgeWords(needs, true)).not.toMatch(/Works/);
  });

  it("a set-up problem is found by its own code only", async () => {
    const { setupProblem } = await import("./words");
    expect(setupProblem("hf_needs_token")).toBe("hf_needs_token");
    expect(setupProblem("hf_needs_terms")).toBe("hf_needs_terms");
    expect(setupProblem("studio_setup_incomplete")).toBe("studio_setup_incomplete");
    // Not a set-up problem, nor a key every object has.
    for (const code of ["studio_disk_too_small", "toString", "constructor", "__proto__", "", null, undefined]) {
      expect(setupProblem(code)).toBeNull();
    }
  });
});

describe("Studio's download words (Task U7)", () => {
  it("keep the briefed wording", async () => {
    const { STUDIO_DOWNLOADS: d } = await import("./words");
    expect(d.indicator(2)).toBe("2 downloading");
    expect(d.indicatorReady(1)).toBe("1 ready");
    expect(d.progress("2.4 GB", "6.7 GB", "2 min left")).toBe("2.4 GB of 6.7 GB · 2 min left");
    expect(d.progress("2.4 GB", "6.7 GB", null)).toBe("2.4 GB of 6.7 GB");
    expect(d.pause("Z-Image Turbo")).toBe("Pause downloading Z-Image Turbo");
    expect(d.resume("Z-Image Turbo")).toBe("Resume downloading Z-Image Turbo");
    expect(d.cancel("Z-Image Turbo")).toBe("Cancel downloading Z-Image Turbo");
    expect(d.useIt).toBe("Use it");
    expect(d.ready).toBe("Ready");
    // Every state a download can be in has its words, or (downloading) the time left instead.
    expect(Object.keys(d.status).sort()).toEqual(
      ["cancelled", "cancelling", "done", "downloading", "error", "paused", "queued", "verifying"],
    );
  });
});

describe("the error boundaries' words (0.2.1)", () => {
  it("keep the briefed wording, plain, with no code names", async () => {
    const { CRASH } = await import("./words");
    const { APP_NAME } = await import("./app");
    expect(CRASH.title).toBe("Something went wrong drawing this screen");
    expect(CRASH.safe).toBe("Your saved chats, models and downloads are safe.");
    expect(CRASH.next).toBe(`Try again, or reload ${APP_NAME} if this keeps happening.`);
    expect(CRASH.nextAgain).toBe(`It happened again. Reload ${APP_NAME} to start this window afresh.`);
    expect(CRASH.panelAgain).toBe("It went wrong again. The rest of the app still works.");
    expect(CRASH.backToStudio).toBe("Back to Studio");
    expect(CRASH.panel(CRASH.where.workbench)).toBe("The side panel couldn't be shown.");
    expect(CRASH.tryAgain).toBe("Try again");
    expect(CRASH.reload).toBe(`Reload ${APP_NAME}`);
    expect(CRASH.details).toBe("Details");
    expect(CRASH.panel(CRASH.where.detail)).toBe("This model's page couldn't be shown.");
    const all = [
      CRASH.title, CRASH.safe, CRASH.next, CRASH.nextAgain, CRASH.tryAgain, CRASH.reload, CRASH.details,
      CRASH.panelNext, CRASH.panelAgain, CRASH.backToStudio,
      ...Object.values(CRASH.where).map((w) => CRASH.panel(w)),
    ];
    for (const text of all) {
      plain(text);
      // No component, file or error name on screen outside Details.
      expect(text).not.toMatch(/[A-Z][a-z]+[A-Z]\w*View|Detail\b|Boundary|\.tsx|TypeError|render/);
    }
  });
});

// 0.3.0 Voice (Task W1): the section's shell and first run. The design gives the title of the
// first run, the three processor notes and the buttons' names; they are pinned word for word.
describe("speaking instead of typing (0.4.0 B2)", () => {
  it("names the right settings page for the microphone on each system", async () => {
    const { DICTATE } = await import("./words");
    expect(DICTATE.denied(true)).toContain("System Settings > Privacy & Security > Microphone");
    expect(DICTATE.denied(false)).toContain("Settings > Privacy & security > Microphone");
    expect(DICTATE.shortcut(true)).toBe("Hold ⌘ Shift Space to speak");
    expect(DICTATE.shortcut(false)).toBe("Hold Ctrl Shift Space to speak");
    expect(DICTATE.listening("0:07")).toBe("Listening... 0:07");
  });

  it("says the download is once, and that it then works with no internet", async () => {
    const { DICTATE } = await import("./words");
    const need = DICTATE.needModel("1.0 GB");
    expect(need).toContain("(1.0 GB, free, one time)");
    expect(need).toContain("lets it hear you");
    expect(need).toContain("no internet");
    expect(DICTATE.file.tooBig("memo.mp3")).toBe("memo.mp3 is larger than 32 MB.");
  });

  it("says how the speech model's download in the line goes: checked, paused, failed (0.4.1 T1)", async () => {
    const { DICTATE } = await import("./words");
    expect(DICTATE.checkingModel).toBe("Checking the speech model...");
    expect(DICTATE.modelPaused(null)).toBe("The speech model's download is paused.");
    expect(DICTATE.modelPaused(34)).toBe("The speech model's download is paused at 34%.");
    expect(DICTATE.resume).toBe("Resume");
    expect(DICTATE.getModelFailed("Check your connection.")).toBe("The speech model didn't download. Check your connection.");
    expect(DICTATE.getModelFailed("")).toBe("The speech model didn't download.");
    expect(DICTATE.tryAgain).toBe("Try again");
  });

  it("are plain, with no code words and no em dash", async () => {
    const { DICTATE } = await import("./words");
    const all: string[] = [];
    const walk = (v: unknown) => {
      if (typeof v === "string") all.push(v);
      else if (typeof v === "function") all.push(String((v as (...a: unknown[]) => unknown)("x", "y")));
      else if (v && typeof v === "object") Object.values(v).forEach(walk);
    };
    walk(DICTATE);
    for (const text of all) {
      plain(text);
      expect(text).not.toMatch(/dictat|worklet|llama|ASR|mmproj|—/);
      expect(text).not.toContain("—");
    }
  });
});

describe("Talk's button and panel (0.4.1 T5)", () => {
  it("names the button, the panel, End and the circle in the design's words", async () => {
    const { TALK } = await import("./words");
    expect(TALK.button).toBe("Talk with the model");
    expect(TALK.panel).toBe("Talk");
    expect(TALK.end).toBe("End");
    expect(TALK.hint).toBe("Esc to end");
    expect(TALK.hintInterrupt).toBe("Esc to end · Tap the circle to interrupt the reply");
    expect(TALK.hintAgain).toBe("Esc to end · Tap the circle to talk again");
    expect(TALK.interrupt).toBe("Interrupt");
    expect(TALK.again).toBe("Talk again");
  });

  it("offers each need's way to get it", async () => {
    const { TALK, MODEL_PICKER } = await import("./words");
    expect(TALK.download).toBe("Download");
    expect(TALK.chooseModel).toBe(MODEL_PICKER.choose);
    expect(TALK.openVoice).toBe("Open Voice");
    expect(TALK.load).toBe("Load");
    expect(TALK.chooseOrLoad).toBe("Choose or load a model");
  });

  it("says where the words went when a pause kept them (re-review N-2)", async () => {
    const { TALK } = await import("./words");
    expect(TALK.wordsKept).toBe("Your words are in the chat box.");
    plain(TALK.wordsKept);
    expect(TALK.wordsKept).not.toContain("—");
  });

  it("are plain, with no code words and no em dash", async () => {
    const { TALK } = await import("./words");
    for (const text of [TALK.button, TALK.panel, TALK.end, TALK.hint, TALK.hintInterrupt, TALK.hintAgain, TALK.interrupt, TALK.again, TALK.download, TALK.chooseModel, TALK.load, TALK.chooseOrLoad, TALK.openVoice]) {
      plain(text);
      expect(text).not.toMatch(/dictat|worklet|VAD|ASR|—/);
    }
  });

  it("[A10] warns in the modes' own names, as the line under the box does, and offers Ask first", async () => {
    const { TALK } = await import("./words");
    const { APPROVAL_HINTS, modeLabel } = await import("../components/AllowAllButton");
    // The same opening as the line under the box, so a mode is never named two ways.
    expect(TALK.fullAccessWarning.startsWith(`${modeLabel("fullAccess")} is on:`)).toBe(true);
    expect(APPROVAL_HINTS.fullAccess.startsWith(`${modeLabel("fullAccess")} is on:`)).toBe(true);
    expect(TALK.allowAllWarning.startsWith(`${modeLabel("allowAll")} is on:`)).toBe(true);
    expect(APPROVAL_HINTS.allowAll.startsWith(`${modeLabel("allowAll")} is on:`)).toBe(true);
    expect(TALK.askFirstHere).toBe(`${modeLabel("ask")} for this chat`);
    // Each says what happens to what Talk hears, and that nothing (or little) asks first.
    expect(TALK.fullAccessWarning).toMatch(/what Talk hears can run commands without asking\.$/);
    expect(TALK.allowAllWarning).toMatch(/what Talk hears can change files and run most commands without asking\.$/);
    for (const text of [TALK.fullAccessWarning, TALK.allowAllWarning, TALK.askFirstHere]) {
      plain(text);
      expect(text).not.toMatch(/Ctrl|—/);
    }
  });

  it("[A8.3, B5] provides the headphones tip, paused heading, fix buttons, and drops leading Paused.", async () => {
    const { TALK } = await import("./words");
    expect(TALK.headphonesTip).toBe("Headphones work best. With speakers, speak up to interrupt.");
    expect(TALK.pausedTitle).toBe("Paused");
    expect(TALK.loadModel).toBe("Load model");
    expect(TALK.tryAgain).toBe("Try again");
    for (const text of [
      TALK.headphonesTip,
      TALK.pausedTitle,
      TALK.loadModel,
      TALK.tryAgain,
      TALK.paused,
      TALK.pausedIdle,
      TALK.turningTimeout,
      TALK.busy,
      TALK.sendFailed("No model."),
      TALK.replyFailed("Stopped."),
      TALK.heardFailed("Error."),
      TALK.voiceFailed("Error."),
      TALK.micFailed("No microphone."),
    ]) {
      plain(text);
      expect(text).not.toMatch(/^Paused\./);
    }
  });
});

describe("Voice's words (0.3.0)", () => {
  it("names Voice in the sidebar and the shortcut sheet, and in its crash notice", async () => {
    const { VOICE_NAV, CRASH } = await import("./words");
    expect(VOICE_NAV.name).toBe("Voice");
    // [0.5.0 B20.3] The tooltip is a function of the computer: Ctrl+J, or ⌘J on a Mac.
    expect(VOICE_NAV.titleFor(false)).toBe("Voice (Ctrl+J)");
    expect(VOICE_NAV.titleFor(true)).toBe("Voice (⌘J)");
    expect(CRASH.where.voice).toBe("Voice");
    expect(CRASH.panel(CRASH.where.voice)).toBe("Voice couldn't be shown.");
    expect(CRASH.backToVoice).toBe("Back to Voice");
    plain(CRASH.backToVoice);
  });

  it("says why Voice runs on the processor in the design's words (6.2)", async () => {
    const { VOICE } = await import("./words");
    expect(VOICE.processorNote).toEqual({
      chatFillsCard: "Voice runs on the processor because the chat model fills the graphics memory, so it is slower.",
      studioWorking: "Voice runs on the processor while Studio is working.",
      cardFailed: "Voice could not start on the graphics card, so it runs on the processor.",
    });
    for (const text of Object.values(VOICE.processorNote)) plain(text);
  });

  it("keeps the first run's, Get models', the card's and the placeholders' words", async () => {
    const { VOICE } = await import("./words");
    expect(VOICE.firstRun).toEqual({
      title: "Get a voice model",
      intro: "A voice model speaks your text on this computer: free, and nothing is sent.",
      // Task WW1: the strip over the clips once the last model is deleted.
      clipsStay: "Your clips stay here. To make new ones, get a voice model.",
      choose: "Choose a model",
    });
    expect(VOICE.getModels).toEqual({
      title: "Get models",
      subtitle: "Voice models that run on this computer: free, and private.",
      back: "Back",
      suggested: "Suggested",
      suggestedHint: "Voices let the app speak. To speak to it, get the speech model above.",
    });
    expect(VOICE.card.from("ggml-org/Kokoro-82M-GGUF")).toBe("ggml-org/Kokoro-82M-GGUF on Hugging Face");
    expect(VOICE.card.download).toBe("Download");
    expect(VOICE.card.installed).toBe("Installed");
    expect(VOICE.card.inUse).toBe("In use");
    expect(VOICE.card.topPick).toBe("Top pick");
    expect(VOICE.clips).toEqual({ title: "Clips", none: "Nothing made yet.", showOlder: "Show older" });
    expect(VOICE.composer.text).toBe("Text to speak");
    expect(VOICE.composer.placeholder).toBe("Type what the voice should say…");
    expect(VOICE.tryAgain).toBe("Try again");
    const all = [
      ...Object.values(VOICE.firstRun),
      ...Object.values(VOICE.getModels),
      VOICE.card.from("ggml-org/Kokoro-82M-GGUF"),
      VOICE.card.download,
      VOICE.card.installed,
      VOICE.card.inUse,
      ...Object.values(VOICE.clips),
      VOICE.composer.text,
      VOICE.composer.placeholder,
      VOICE.tryAgain,
    ];
    for (const text of all) plain(text);
  });

  // Task W2: the composer, the pickers, the clips and their player.
  it("keeps the composer's words: Create, the count, why Create is off, and the hints about lines with a name", async () => {
    const { VOICE } = await import("./words");
    const c = VOICE.composer;
    expect(c.region).toBe("Make a clip");
    expect(c.toolbar).toBe("Voice and model");
    expect(c.create).toBe("Create");
    expect(c.count(0)).toBe("0 characters");
    expect(c.count(1)).toBe("1 character");
    expect(c.count(12_345)).toBe("12,345 characters");
    expect(c.noText).toBe("Type some text first.");
    expect(c.noModel).toBe("Pick a voice model first.");
    // Design 6.4, word for word.
    expect(c.notCloning).toBe("This model can't use your voices. Pick a model that clones.");
    // A model that clones and has no voice of its own, with none of the person's chosen.
    expect(c.pickVoice).toBe("Pick a voice first.");
    // Over the backend's limit for one clip (Task X1), said with the limit itself (Task FW2).
    expect(c.tooLong(20_001, 20_000)).toBe("At most 20,000 characters. This has 20,001.");
    expect(c.tooLong(30_001, 30_000)).toBe("At most 30,000 characters. This has 30,001.");
    expect(c.namesHint("Mira", "Tom")).toBe(
      'Start a line with a voice\'s name, like "Mira:" or "Tom:", and that voice speaks the line.',
    );
    expect(c.namesPlain("Mira")).toBe(
      'Lines that start with a voice\'s name, like "Mira:", need a model that clones. This model reads them as plain text.',
    );
    expect(c.privacy).toBe("On this computer: your text and voices stay here");
    const all = [
      c.region, c.toolbar, c.create, c.count(2), c.noText, c.noModel, c.notCloning, c.pickVoice,
      c.tooLong(20_001, 20_000), c.namesHint("Mira", "Tom"), c.namesPlain("Mira"), c.privacy,
    ];
    for (const text of all) plain(text);
  });

  it("keeps the voice picker's and the model sheet's words", async () => {
    const { VOICE } = await import("./words");
    const p = VOICE.picker;
    expect(p.chip("Mira")).toBe("Voice: Mira");
    expect(p.yours).toBe("Your voices");
    // Design 6.4, word for word.
    expect(p.cantUseYours).toBe("This model can't use your voices. Pick a model that clones.");
    expect(p.getting).toBe("Getting this model's voices…");
    // The same, on the chip.
    expect(p.gettingShort).toBe("Getting voices…");
    // The chip with nothing chosen that the model can use; a model's one voice named "default";
    // and a model with one voice and nothing to pick.
    expect(p.pick).toBe("Pick a voice");
    // The same, while there is no voice to pick: nothing is offered that cannot be done.
    expect(p.none).toBe("No voices yet");
    expect(p.defaultVoice).toBe("Default voice");
    expect(p.oneVoice).toBe("One voice");
    // A model that clones and has no voice of its own, while the person has none either: with
    // the way to make one in the list, and without it (nothing points at a button that is not there).
    expect(p.noVoices).toBe("This model has no voices of its own. Make a voice from your audio to use it.");
    expect(p.noVoicesYet).toBe("This model has no voices of its own. It needs a voice made from your audio.");
    expect(p.make).toBe("Make a voice from your audio");
    expect(p.tryAgain).toBe("Try again");
    const m = VOICE.models;
    expect(m.chip("Kokoro 82M")).toBe("Model: Kokoro 82M");
    expect(m.choose).toBe("Choose a model");
    expect(m.sheet).toBe("Voice models");
    expect(m.here).toBe("On this computer");
    expect(m.tag).toBe("free · private · nothing is sent");
    // What a model does, in the verdict's words (design 6.3).
    expect(m.clones).toBe("Clones voices");
    expect(m.builtIn).toBe("Built-in voices");
    expect(m.oneVoice).toBe("One voice");
    expect(m.voices(54)).toBe("54 voices");
    expect(m.languages(10)).toBe("10 languages");
    expect(m.delete("Kokoro 82M")).toBe("Delete Kokoro 82M");
    expect(m.confirmDelete("Kokoro 82M")).toBe(
      "Delete Kokoro 82M? The files the app downloaded or copied for it are removed. Clips made with it stay.",
    );
    const all = [
      p.chip("Mira"), p.yours, p.cantUseYours, p.getting, p.gettingShort, p.pick, p.none, p.defaultVoice, p.oneVoice, p.noVoices, p.noVoicesYet,
      p.make, p.tryAgain,
      m.chip("Kokoro 82M"), m.choose, m.sheet, m.here, m.tag, m.clones, m.builtIn, m.oneVoice, m.voices(54), m.languages(10),
      m.delete("Kokoro 82M"), m.confirmDelete("Kokoro 82M"),
    ];
    for (const text of all) plain(text);
  });

  it("keeps a clip card's and the player's words", async () => {
    const { VOICE } = await import("./words");
    const c = VOICE.clip;
    // Design 6.5: "Speaking 3 of 12…".
    expect(c.speaking(3, 12)).toBe("Speaking 3 of 12…");
    expect(c.starting).toBe("Getting the voice ready…");
    // How long it has been spoken for, as Studio says it of a run.
    expect(c.soFar("0:42")).toBe("0:42 so far");
    expect(c.progress).toBe("Progress");
    expect(c.cancel).toBe("Cancel");
    expect(c.stopped(1, 2)).toBe("Stopped at 1 of 2");
    expect(c.saveAs).toBe("Save as…");
    expect(c.copyText).toBe("Copy text");
    expect(c.copied).toBe("Copied");
    expect(c.noCopy).toBe("The text could not be copied.");
    expect(c.makeAgain).toBe("Make again");
    expect(c.delete).toBe("Delete");
    // Task RW1: a clip made in an earlier Voice folder keeps its sound file there.
    expect(c.confirmDelete).toBe(
      "Delete this clip? Its sound file is removed from the Voice folder. A clip made in an earlier Voice folder keeps its sound file in that folder until the app starts with that Voice folder again. A copy you saved elsewhere stays.",
    );
    expect(c.soundNotFound).toBe(
      "The clip was deleted. Its sound file was not in the Voice folder: it stays in the earlier Voice folder it was made in until the app starts with that Voice folder again.",
    );
    expect(c.soundNotRemoved).toBe("The clip was deleted, but its sound file could not be removed from the Voice folder.");
    expect(c.details).toBe("Details");
    // A failed clip the backend gave no reason for: it still says so.
    expect(c.failed).toBe("This clip could not be made.");
    expect(c.failedNext).toBe("Try making it again.");
    expect(c.fileType).toBe("WAV audio");
    expect(c.fileName).toBe("Voice clip");
    expect(c.modelGone).toBe("The model it was made with is no longer on this computer, so the model chosen was left as it is.");
    // The voice could not be put back: what is chosen in its place, or that one must be picked
    // (a model with no voice of its own).
    expect(c.voiceGone).toBe("The voice it was made with was not found, so the model's default voice is chosen.");
    expect(c.voiceGonePick).toBe("The voice it was made with was not found. Pick another voice.");
    expect(c.joiner).toBe(" · ");
    const p = VOICE.player;
    expect(p.name).toBe("Player");
    expect(p.play).toBe("Play");
    expect(p.pause).toBe("Pause");
    expect(p.loading).toBe("Getting the clip…");
    expect(p.position).toBe("Position");
    expect(p.at("0:03", "0:42")).toBe("0:03 of 0:42");
    expect(p.shown("0:03", "0:42")).toBe("0:03 / 0:42");
    expect(p.speed("1.25×")).toBe("Speed: 1.25×");
    expect([0.75, 1, 1.25, 1.5].map(p.times)).toEqual(["0.75×", "1×", "1.25×", "1.5×"]);
    expect(p.cantPlay).toBe("This clip could not be played.");
    expect(p.tryAgain).toBe("Try again");
    const all = [
      c.speaking(3, 12), c.starting, c.soFar("0:42"), c.progress, c.cancel, c.stopped(1, 2), c.saveAs, c.copyText,
      c.copied, c.noCopy, c.makeAgain, c.delete, c.confirmDelete, c.details, c.failed, c.failedNext, c.fileType, c.fileName, c.modelGone,
      c.voiceGone, c.voiceGonePick, p.name, p.play, p.pause, p.loading, p.position, p.at("0:03", "0:42"), p.shown("0:03", "0:42"),
      p.speed("1×"), p.times(1.5), p.cantPlay, p.tryAgain,
    ];
    for (const text of all) plain(text);
  });
});

// 0.3.0 Voice (Task W3): the Make a voice dialog, the person's voices, and a sound's own button.
// The rulings give the gates' words; they are pinned word for word.
describe("Make a voice's words (0.3.0)", () => {
  it("keeps the dialog's steps, its limits and its gates", async () => {
    const { VOICE } = await import("./words");
    const m = VOICE.make;
    expect(m.title).toBe("Make a voice");
    expect(m.subtitle).toBe("From your own recordings, on this computer: nothing is sent.");
    expect(m.steps).toEqual({ add: "Add audio", choose: "Choose the clip", confirm: "Name and confirm" });
    expect(m.stepsLabel).toBe("Steps");
    expect([m.back, m.next, m.cancel, m.save]).toEqual(["Back", "Next", "Cancel", "Save"]);
    // 1. Add audio: the kinds of file (M4A is off in this version), the limits, the advice.
    expect(m.drop).toBe("Drop audio files here");
    expect(m.choose).toBe("Choose files");
    expect(m.fileType).toBe("Audio");
    expect(m.kinds).toBe("MP3, WAV, FLAC or OGG (Vorbis), up to 524 MB a file and 30 minutes in all.");
    expect(m.advice).toBe("1 to 2 minutes of clear speech by one person, with no music, makes the best voice.");
    expect(m.files).toBe("Files");
    expect(m.reading).toBe("Reading…");
    expect(m.readingAll).toBe("Reading the files…");
    expect(m.notAudio).toBe("This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).");
    // Task RW2: Opus sound (phone and chat voice notes) is not read; the backend says the same.
    expect(m.notOpus).toBe("Opus files can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).");
    expect(m.remove).toBe("Remove");
    expect(m.speechFound(0)).toBe("0 seconds of speech found.");
    expect(m.speechFound(1.4)).toBe("1 second of speech found.");
    expect(m.speechFound(31.5)).toBe("31 seconds of speech found.");
    expect(m.speechFound(150)).toBe("About 3 minutes of speech found.");
    expect(m.speechFound(70)).toBe("About 1 minute of speech found.");
    expect(m.noFiles).toBe("Add an audio file first.");
    expect(m.tooLittleSpeech).toBe("The files need at least 5 seconds of speech in all.");
    // The ruling's hint between 5 and 10 seconds of speech, word for word.
    expect(m.moreSpeech).toBe("More speech makes a better voice.");
    expect(m.tryAgain).toBe("Try again");
    // 2. Choose the clip.
    expect(m.chooseIntro).toBe(
      "The clearest speech is picked for you. Drag a part's ends or its middle to change it, or drag across a waveform to add a part.",
    );
    expect(m.keys).toBe("Arrow keys move it by a tenth of a second. Delete removes it.");
    expect(m.part(2)).toBe("Part 2");
    expect(m.partStart(2)).toBe("Start of part 2");
    expect(m.partEnd(2)).toBe("End of part 2");
    expect(m.removePart(2)).toBe("Remove part 2");
    expect(m.span("0:03.2", "0:12.6")).toBe("0:03.2 to 0:12.6");
    expect(m.addPart).toBe("Add a part");
    expect(m.partsFull).toBe("At most 15 parts.");
    expect(m.noRoom).toBe("No free second left for another part.");
    expect(m.picked("9.4")).toBe("9.4 of 15 seconds picked");
    // The ruling's limits: at most 15 seconds, at least 5.
    expect(m.tooLong).toBe("Pick at most 15 seconds of speech.");
    // Task RW3: the count is what the reference keeps, and says why parts count for less.
    expect(m.tooShort).toBe("Pick at least 5 seconds of speech. Quiet at the start and end is not counted.");
    expect(m.measuring).toBe("Measuring the parts…");
    expect(m.play).toBe("Play the reference");
    // 3. Name and confirm: the name's rules as the person types.
    expect(m.name).toBe("Name");
    expect(m.nameRules).toBe('Used in "Name:" lines. 1 to 40 characters, no colon.');
    expect(m.nameTaken("Mira")).toBe("You already have a voice called Mira.");
    expect(m.nameColon).toBe("A name can't have a colon in it.");
    expect(m.confirmClose).toBe("Close without making the voice? The parts you picked and the name are not kept.");
    expect(m.nameLong(41)).toBe("At most 40 characters. This has 41.");
    expect(m.needName).toBe("Name the voice first.");
    expect(m.language).toBe("Language");
    expect(m.notSet).toBe("Not set");
    expect(m.consentLoading).toBe("Getting the statement…");
    expect(m.needConsent).toBe("The statement has to be shown first.");
    expect(m.needTick).toBe("Tick the box to confirm.");
    expect(m.saving).toBe("Making the voice…");
    // After Save.
    expect(m.made("Ada")).toBe("Ada is ready.");
    expect(m.madeNote).toBe("It is saved on this computer with your other voices.");
    expect(m.sampleText).toBe("Hello. This is my new voice, made from my own recording.");
    expect(m.speaking("Chatterbox Turbo")).toBe("Speaking a sample with Chatterbox Turbo…");
    expect(m.playSample).toBe("Play the sample");
    expect(m.sampleFailed).toBe("The voice was made, but the sample could not be spoken.");
    expect(m.needCloner).toBe("To hear it, get a model that clones voices.");
    expect(m.useIt).toBe("Use this voice");
    expect(m.done).toBe("Done");
    const all = [
      m.title, m.subtitle, ...Object.values(m.steps), m.stepsLabel, m.back, m.next, m.cancel, m.save, m.drop, m.choose,
      m.fileType, m.kinds, m.advice, m.files, m.reading, m.readingAll, m.notAudio, m.remove, m.speechFound(31.5),
      m.speechFound(150), m.noFiles, m.tooLittleSpeech, m.moreSpeech, m.tryAgain, m.chooseIntro, m.keys, m.part(1),
      m.partStart(1), m.partEnd(1), m.removePart(1), m.span("0:01.0", "0:02.0"), m.addPart, m.partsFull, m.noRoom, m.picked("9.4"), m.tooLong,
      m.tooShort, m.measuring, m.play, m.name, m.nameRules, m.nameTaken("Mira"), m.nameColon, m.confirmClose, m.nameLong(41), m.needName, m.language,
      m.notSet, m.consentLoading, m.needConsent, m.needTick, m.saving, m.made("Ada"), m.madeNote, m.sampleText,
      m.speaking("Chatterbox Turbo"), m.playSample, m.sampleFailed, m.needCloner, m.useIt, m.done,
    ];
    for (const text of all) plain(text);
  });

  it("keeps the person's voices' words, the picker's Manage voices, the empty state's offer, and a sound's button", async () => {
    const { VOICE } = await import("./words");
    const v = VOICE.voices;
    expect(v.title).toBe("Your voices");
    expect(v.none).toBe("No voices yet.");
    expect(v.noneHint).toBe("Make one from a recording of your own.");
    expect(v.play).toBe("Play");
    expect(v.rename).toBe("Rename");
    expect(v.newName("Mira")).toBe("New name for Mira");
    expect(v.save).toBe("Save");
    expect(v.cancel).toBe("Cancel");
    expect(v.delete).toBe("Delete");
    expect(v.confirmDelete("Mira")).toBe(
      'Delete Mira? Its recording is removed from this computer. Clips made with it stay, marked "voice deleted".',
    );
    expect(VOICE.picker.manage).toBe("Manage voices");
    // Beside "Nothing made yet." with a model that clones and no voice of the person's.
    expect(VOICE.make.offer).toBe("This model can copy a voice from a recording of your own.");
    expect(VOICE.sound).toEqual({ stop: "Stop", cantPlay: "The sound could not be played." });
    const all = [
      v.title, v.none, v.noneHint, v.play, v.rename, v.newName("Mira"), v.save, v.cancel, v.delete, v.confirmDelete("Mira"),
      VOICE.picker.manage, VOICE.make.offer, VOICE.sound.stop, VOICE.sound.cantPlay,
    ];
    for (const text of all) plain(text);
  });

  it("words Get models' search, its verdicts, a model's page and Add a model file in the design's words (Task W5)", async () => {
    const { VOICE } = await import("./words");
    const { search, verdict, result, detail, add } = VOICE;
    expect(search).toEqual({
      label: "Search Hugging Face for voice models",
      placeholder: "Search voice models",
      search: "Search",
      sends: "Searching sends your words to huggingface.co.",
      results: "Found on Hugging Face",
      searching: "Searching…",
      none: expect.any(Function),
      found: expect.any(Function),
      tryAgain: "Try again",
    });
    // Task WW4 (P-6): each answer names the words searched for, so each search's is said.
    expect(search.found(1, "kokoro")).toBe("1 voice model found for “kokoro”.");
    expect(search.found(12, "kokoro")).toBe("12 voice models found for “kokoro”.");
    expect(search.none("x")).toBe("No voice models found for “x”.");
    // The verdict's words, exactly as design 6.3 and the brief list them.
    expect(verdict.works).toBe("Works in Voice");
    expect(verdict.clones).toBe("Clones voices");
    expect(verdict.builtIn).toBe("Built-in voices");
    expect(verdict.oneVoice).toBe("One voice");
    expect(verdict.joiner).toBe(" · ");
    expect(verdict.untried).toBe("Should work in Voice · not tried yet");
    expect(verdict.cantRun).toBe("Can't run in Voice");
    expect(verdict.notChecked).toBe("Not checked yet");
    expect(verdict.reasons).toEqual({
      noSpeechPart: "It has no speech part.",
      newerEngine: "It needs a newer version of the app. Check for updates.",
      songs: "It makes songs, not speech.",
      liveOnly: "It works only in live conversation.",
      noBackbone: "It has no model file to go with its speech part.",
      notRead: "Its files could not be read.",
    });
    expect(verdict.untriedTip).toBe("The voice engine lists this kind of model, but this app has not run one yet. If it fails, the engine's own words are shown.");
    expect(verdict.notCheckedTip).toBe("Its files have not been read yet. Open it to read them.");
    expect(result.licence("apache-2.0")).toBe("Licence: apache-2.0");
    expect(result.noLicence).toBe("No licence named");
    expect(result.gated).toBe("Gated");
    expect(detail.gatedBody).toBe("Its files are shown once Hugging Face lets this app read them.");
    expect(detail.files).toBe("Files");
    expect(detail.filesNote).toBe("A model file and its speech part, downloaded together.");
    expect(detail.model).toBe("Model file");
    expect(detail.speech).toBe("Speech part");
    expect(detail.fit).toEqual({
      comfortable: "Fits",
      tight: "Fits, but only just",
      tooBig: "May not fit",
      unknown: "Fit not known",
    });
    expect(detail.tooBig).toBe("This model may not fit this computer. It may fail or be very slow.");
    expect(detail.noPairs).toBe("This repository has no model file and speech part to download together.");
    expect(add.title).toBe("Add a model file");
    expect(add.fileType).toBe("Voice model");
    expect(add.tooMany).toBe("Choose one or two files: the model file and its speech part.");
    expect(add.reading).toBe("Reading the files…");
    expect(add.found).toBe("What was found");
    expect(add.notFound).toBe("Not found");
    expect(add.copy).toBe("Copy into the models folder");
    expect(add.inPlace).toBe("Use it where it is");
    expect(add.mode).toBe("How to add it");
    expect(add.adding).toBe("Adding…");
    expect(add.chooseOther).toBe("Choose other files");
    const all = [
      ...Object.values(search).filter((text) => typeof text === "string"),
      search.found(12, "kokoro"),
      search.none("x"),
      verdict.works, verdict.clones, verdict.builtIn, verdict.oneVoice, verdict.untried, verdict.cantRun, verdict.notChecked,
      verdict.untriedTip, verdict.notCheckedTip, ...Object.values(verdict.reasons),
      result.licence("mit"), result.noLicence, result.gated, detail.gatedBody,
      detail.files, detail.filesNote, detail.model, detail.speech, ...Object.values(detail.fit), detail.tooBig, detail.noPairs,
      add.title, add.fileType, add.tooMany, add.reading, add.found, add.notFound, add.copy, add.inPlace, add.mode,
      add.adding, add.chooseOther,
    ];
    for (const text of all) plain(text);
  });
});

describe("the message box's words (0.3.0 F3)", () => {
  it("say how many pictures and how many files one message takes, in the same way", async () => {
    const { COMPOSER_WORDS } = await import("./words");
    expect(COMPOSER_WORDS.tooManyPictures(8)).toBe("8 pictures at most in one message. The rest were not added.");
    expect(COMPOSER_WORDS.tooManyFiles(8)).toBe("8 files at most in one message. The rest were not added.");
    plain(COMPOSER_WORDS.tooManyFiles(8));
  });

  it("say what happened to a message the app kept without starting its reply", async () => {
    const { NO_REPLY_WORDS } = await import("./words");
    expect(NO_REPLY_WORDS.message).toBe("Your message was saved, but the reply did not start.");
    expect(NO_REPLY_WORDS.nextStep).toBe("Choose Continue to ask for the reply again.");
    plain(NO_REPLY_WORDS.message);
    plain(NO_REPLY_WORDS.nextStep);
  });

  it("say that the loaded model reads no pictures", async () => {
    const { COMPOSER_WORDS } = await import("./words");
    expect(COMPOSER_WORDS.cantReadPictures).toBe("This model can't read pictures");
    plain(COMPOSER_WORDS.cantReadPictures);
  });
});

// Task WW4 (P-10): the first-run screen's banner for a voice model's file.
describe("the first-run screen's words", () => {
  it("offer Voice instead, and say the chat can be set up later", async () => {
    const { FIRST_RUN } = await import("./words");
    expect(FIRST_RUN.openVoice).toBe("Open Voice instead");
    expect(FIRST_RUN.chatLater).toBe("You can set up the chat later in Settings.");
    for (const words of [FIRST_RUN.openVoice, FIRST_RUN.chatLater]) plain(words);
  });

  it("lead each row with what it is good for (three phrases at most) and its download size", async () => {
    const { firstRunLead } = await import("./words");
    expect(firstRunLead(["coding", "tools", "long-documents", "math", "speed"], 12e9)).toBe(
      "Good for coding, using tools and long documents · 12.0 GB download",
    );
    expect(firstRunLead(["coding", "nonsense_key"], 2e9)).toBe("Good for coding · 2.0 GB download");
    expect(firstRunLead([], 2e9)).toBe("A chat model · 2.0 GB download");
    plain(firstRunLead(["coding", "tools"], 5e9));
    plain(firstRunLead([], 5e9));
  });

  it("put licence and memory on a details line without quantization (0.5.0 B18.3)", async () => {
    const { firstRunDetails } = await import("./words");
    const s = { quant: "Q4_K_M", license: "apache-2.0", fits: true, memoryNeeded: 20e9, installed: false };
    expect(firstRunDetails(s)).toBe("Apache 2.0 · fits this computer");
    expect(firstRunDetails({ ...s, fits: false })).toBe("Apache 2.0 · needs about 20.0 GB of memory");
    expect(firstRunDetails({ ...s, installed: true })).toBe("Apache 2.0 · fits this computer · already downloaded");
  });

  it("pin the notices, file button, Details label and closing line (0.5.0 B18.3)", async () => {
    const { FIRST_RUN } = await import("./words");
    expect(FIRST_RUN.untestedRow).toBe("not yet tested on real hardware");
    expect(FIRST_RUN.untestedAll).toMatch(/none is preselected automatically/);
    expect(FIRST_RUN.publisherQuote).toBe("From the model's publisher");
    expect(FIRST_RUN.fileButton).toBe("Use a model file from this computer");
    expect(FIRST_RUN.details).toBe("Details");
    expect(FIRST_RUN.afterLine).toBe(
      "Next: chat in Chat, make pictures in Studio, make speech in Voice. Models are always under the Models button.",
    );
    for (const words of [
      FIRST_RUN.untestedRow,
      FIRST_RUN.untestedAll,
      FIRST_RUN.publisherQuote,
      FIRST_RUN.fileButton,
      FIRST_RUN.details,
      FIRST_RUN.afterLine,
    ])
      plain(words);
  });
});

// [WW2] The chat's own words that are not the message box's, pinned word for word.
describe("the chat's words (WW2)", () => {
  it("say a model did not load, and the step that can fix it", async () => {
    const { CHAT_WORDS } = await import("./words");
    expect(CHAT_WORDS.loadFailed("Restart the app.")).toBe("The model didn't load. Restart the app.");
    expect(CHAT_WORDS.loadAgain).toBe("Choose Try again above.");
    expect(CHAT_WORDS.loadAnother).toBe("Choose another model at the top.");
    for (const words of [CHAT_WORDS.loadFailed(CHAT_WORDS.loadAgain), CHAT_WORDS.loadAnother]) plain(words);
  });

  it("say a reply waits for an answer, who wrote each message, and name the blocks that scroll", async () => {
    const { CHAT_WORDS } = await import("./words");
    // Task WW4 (P-8): what waits is named, from its card's own title (the newest when several).
    expect(CHAT_WORDS.approvalsWaiting(1, "Run a command")).toBe(
      "The reply is waiting for your approval: “Run a command”. The question is at the end of the chat.",
    );
    expect(CHAT_WORDS.approvalsWaiting(2, "Write notes.md")).toBe(
      "The reply is waiting for 2 approvals. The newest is “Write notes.md”. The questions are at the end of the chat.",
    );
    // A title that ends its own sentence keeps one full stop.
    expect(CHAT_WORDS.approvalsWaiting(1, " Run a command. ")).toBe(
      "The reply is waiting for your approval: “Run a command”. The question is at the end of the chat.",
    );
    expect(CHAT_WORDS.you).toBe("You");
    expect(CHAT_WORDS.app).toBe("harnessUI");
    expect(CHAT_WORDS.code).toBe("Code");
    // Task WW4 (P-7): a code block's region is named with its fence's language, when it has one.
    expect(CHAT_WORDS.codeIn("rust")).toBe("Code, rust");
    expect(CHAT_WORDS.codeIn(null)).toBe("Code");
    expect(CHAT_WORDS.table).toBe("Table");
    expect(CHAT_WORDS.action).toBe("The action in full");
    for (const n of [1, 2]) plain(CHAT_WORDS.approvalsWaiting(n, "Run a command"));
  });

  // [0.5.0 A5] The hidden status line says how this chat's reply ended, once: the words are said
  // aloud by a screen reader, so they are pinned and plain.
  it("say how a reply ended, for a screen reader (0.5.0 A5)", async () => {
    const { CHAT_WORDS } = await import("./words");
    expect(CHAT_WORDS.statusFinished).toBe("Reply finished.");
    expect(CHAT_WORDS.statusStopped).toBe("Reply stopped.");
    expect(CHAT_WORDS.statusCutOff).toBe("Reply cut off.");
    // The error's own words follow, as the chat's error line writes them.
    expect(CHAT_WORDS.statusError("The key was refused.")).toBe("Error: The key was refused.");
    for (const words of [
      CHAT_WORDS.statusFinished,
      CHAT_WORDS.statusStopped,
      CHAT_WORDS.statusCutOff,
      CHAT_WORDS.statusError("The key was refused."),
    ])
      plain(words);
  });

  it("name the button that shows the folded chat list, with its shortcut (Task WW5, Q-1)", async () => {
    const { CHAT_WORDS, STUDIO_NAV, VOICE_NAV } = await import("./words");
    // [0.5.0 B20.3] Each is a function of the computer: Ctrl+B, or ⌘B on a Mac.
    expect(CHAT_WORDS.showChatsFor(false)).toBe("Show chats (Ctrl+B)");
    expect(CHAT_WORDS.showChatsFor(true)).toBe("Show chats (⌘B)");
    // The shortcut is written as the app's other buttons write theirs.
    expect(STUDIO_NAV.titleFor(false)).toBe("Studio (Ctrl+G)");
    expect(VOICE_NAV.titleFor(false)).toBe("Voice (Ctrl+J)");
    expect(STUDIO_NAV.titleFor(true)).toBe("Studio (⌘G)");
    expect(VOICE_NAV.titleFor(true)).toBe("Voice (⌘J)");
    plain(CHAT_WORDS.showChatsFor(false));
    plain(CHAT_WORDS.showChatsFor(true));
  });
});

// 0.3.0 Task W4: Read aloud in the chat (design 6.6) and Settings → Voice (design 6.7). The
// button's three names, the line Voice shows when it is opened for a model, and the page's
// controls are pinned word for word.
describe("Read aloud's and Settings → Voice's words (0.3.0 W4)", () => {
  it("names the button in each state and says why a reply cannot be read", async () => {
    const { READ_ALOUD } = await import("./words");
    expect(READ_ALOUD.read).toBe("Read aloud");
    expect(READ_ALOUD.starting).toBe("Getting the voice ready…");
    expect(READ_ALOUD.stop).toBe("Stop reading");
    expect(READ_ALOUD.behindClip).toBe("Waiting for the clip being made in Voice to finish.");
    expect(READ_ALOUD.noModel).toBe("Get a voice model to read replies aloud.");
    expect(READ_ALOUD.openVoice).toBe("Open Voice");
    expect(READ_ALOUD.nothing).toBe("This reply has no words to read aloud.");
    expect(READ_ALOUD.tryAgain).toBe("Try again");
    expect(READ_ALOUD.codeBlock).toBe("Code block.");
    expect(READ_ALOUD.table).toBe("Table.");
    for (const text of Object.values(READ_ALOUD)) plain(text);
  });

  it("names Settings → Voice's controls in design 6.7's words", async () => {
    const { VOICE_SETTINGS: v } = await import("./words");
    expect(v.model).toBe("Default voice model");
    expect(v.voice).toBe("Default voice");
    expect(v.readAloud).toBe("Read replies aloud");
    expect(v.speed).toBe("Read-aloud speed");
    expect([0.75, 1, 1.25, 1.5].map(v.times)).toEqual(["0.75×", "1×", "1.25×", "1.5×"]);
    expect(v.keepLoaded).toBe("Keep voice ready");
    expect([1, 5, 30, 60, 0].map(v.minutes)).toEqual(["1 minute", "5 minutes", "30 minutes", "1 hour", "Until the app quits"]);
    expect(v.runOn).toBe("Where voice runs");
    expect(v.runOnChoice).toEqual({ auto: "Automatic", processor: "Processor only" });
    expect(v.defaultFolder).toBe("harnessUI/voice in your home folder");
    // Task FW2: what was made before stays in the old folder, found again only from there; and
    // Task RW1: deleting one leaves its file there.
    expect(v.folderChanged).toBe(
      "New clips and voices go to the new folder. Those made before keep their files in the old one: they work again only when you change the folder back, and deleting one leaves its file there until the app starts with that Voice folder again.",
    );
    expect(v.changeFolder).toBe("Change…");
    expect(v.manage).toBe("Manage voices");
    expect(v.make).toBe("Make a voice from your audio");
    expect([0, 1, 2].map(v.count)).toEqual(["No voices yet.", "1 voice", "2 voices"]);
    const all = Object.values(v).flatMap((w) =>
      typeof w === "string" ? [w] : typeof w === "function" ? [w(2)] : Object.values(w),
    );
    for (const text of all) plain(text);
  });

  it("names the Talk pause's control, its choices and what they do (0.5.0 A8.2)", async () => {
    const { VOICE_SETTINGS: v } = await import("./words");
    expect(v.talk).toBe("Talk");
    expect(v.talkPause).toBe("How long a pause ends my turn");
    expect(v.talkPauseHint).toBe("Short sends sooner; Long waits for you to think.");
    expect([v.talkPauseShort, v.talkPauseNormal, v.talkPauseLong]).toEqual(["Short", "Normal", "Long"]);
    for (const text of [v.talk, v.talkPause, v.talkPauseHint, v.talkPauseShort, v.talkPauseNormal, v.talkPauseLong]) {
      plain(text);
      expect(text).not.toMatch(/Ctrl\+/);
    }
  });
});

describe("Notifications words (0.4.0 A5)", () => {
  it("NOTIFY_WORDS says what is never shown", () => {
    expect(NOTIFY_WORDS.label).toBe("Tell me when something finishes");
    for (const part of ["chats", "prompts", "file names", "Nothing is sent"]) {
      expect(NOTIFY_WORDS.help).toContain(part);
    }
  });
});

describe("[0.4.0 A3] no dead ends in chat", () => {
  it("the model gate names the model and never says context, LLM or shouts", async () => {
    const { CHAT_WORDS } = await import("./words");
    const g = CHAT_WORDS.modelGate;
    const all = [
      g.uses("b.gguf"),
      g.useInstead("a.gguf"),
      g.loadHint("b.gguf"),
      g.loadHintFree("b.gguf"),
      g.continueHint("a.gguf"),
    ];
    for (const text of all) {
      expect(text).toMatch(/[ab]\.gguf/);
      expect(text).not.toMatch(/context|LLM|!/i);
    }
    expect(g.uses("b.gguf")).toBe("This chat uses b.gguf.");
    expect(g.useInstead("a.gguf")).toBe("Use a.gguf instead");
  });

  it("B3: the card's button and the box's placeholder never point above or to the top", async () => {
    const { CHAT_WORDS } = await import("./words");
    expect(CHAT_WORDS.modelGate.loadIt).toBe("Load it");
    expect(CHAT_WORDS.loadToContinue).toBe("Load a model to continue.");
    expect(CHAT_WORDS.modelGate.loadIt).not.toMatch(/above|at the top/i);
    expect(CHAT_WORDS.loadToContinue).not.toMatch(/above|at the top/i);
  });

  it("the too-long actions are the words the roadmap names", async () => {
    const { CHAT_WORDS } = await import("./words");
    expect(CHAT_WORDS.tooLong.summarise).toBe("Summarise and continue in a new chat");
    expect(CHAT_WORDS.tooLong.newChat).toBe("Start a new chat");
    expect(CHAT_WORDS.regenerate).toBe("Regenerate");
    for (const text of Object.values(CHAT_WORDS.tooLong)) expect(text).not.toMatch(/context|LLM|!/i);
  });

  it("the carried-on note names the old chat and is plain", async () => {
    const { CHAT_WORDS } = await import("./words");
    const note = CHAT_WORDS.carriedNote("Report");
    expect(note).toBe("This chat carries on from “Report”. The earlier messages were summarised.");
    expect(note).not.toMatch(/context|LLM|!/i);
  });

  it("the queued-send strings are plain", async () => {
    const { COMPOSER_WORDS } = await import("./words");
    for (const text of [
      COMPOSER_WORDS.queued,
      COMPOSER_WORDS.queuedCancel,
      COMPOSER_WORDS.queueDropped,
      COMPOSER_WORDS.queuedSendTitle,
    ])
      expect(text).not.toMatch(/context|LLM|!/i);
    expect(COMPOSER_WORDS.queuedCancel).toBe("Don't send");
  });
});

describe("the terminal card's button words", () => {
  it("are pinned and plain", async () => {
    const { COMMAND_WORDS } = await import("./words");
    expect(COMMAND_WORDS).toEqual({
      kill: "Stop this command",
      stopping: "Stopping…",
      killTip: "Ends only this command. The reply goes on and is told you stopped it.",
      stoppedByYou: "Stopped by you",
    });
    for (const text of Object.values(COMMAND_WORDS)) plain(text);
  });
});

describe("the search fallback words", () => {
  it("SEARCH_FALLBACK is pinned and plain", async () => {
    const { SEARCH_FALLBACK, SEARCH_SERVICE_NAME } = await import("./words");
    expect(SEARCH_FALLBACK.lead).toBe("Try another search service:");
    expect(SEARCH_FALLBACK.button("Tavily")).toBe("Use Tavily");
    expect(SEARCH_FALLBACK.done("Brave Search")).toBe("Searches now go to Brave Search. Ask again to search with it.");
    for (const name of Object.values(SEARCH_SERVICE_NAME)) {
      plain(SEARCH_FALLBACK.button(name));
      plain(SEARCH_FALLBACK.done(name));
    }
    for (const text of [SEARCH_FALLBACK.lead, SEARCH_FALLBACK.none, SEARCH_FALLBACK.openSettings, SEARCH_FALLBACK.failed])
      plain(text);
  });

  it("SEARCH_SERVICE_NAME matches the labels the app sends", async () => {
    const { SEARCH_SERVICE_NAME } = await import("./words");
    expect(SEARCH_SERVICE_NAME).toEqual({
      duckduckgo: "DuckDuckGo",
      brave: "Brave Search",
      tavily: "Tavily",
      searxng: "SearXNG",
    });
  });
});

describe("[0.4.0 B1] undoing a reply's file changes", () => {
  it("counts the files", () => {
    expect(UNDO.summary(1)).toBe("This reply changed 1 file");
    expect(UNDO.summary(2)).toBe("This reply changed 2 files");
    expect(AGAIN.filesIntro(1)).toBe("1 file it changed:");
    expect(AGAIN.filesIntro(3)).toBe("3 files it changed:");
    expect(AGAIN.commands(1)).toBe("It also ran 1 command, which can't be undone here.");
    expect(AGAIN.commands(2)).toBe("It also ran 2 commands, which can't be undone here.");
  });

  it("tells what an undo did, in one line", () => {
    expect(
      UNDO.report({
        restored: ["a", "b"],
        removed: ["c"],
        skipped: [{ path: "d", why: "changedSince", detail: null }],
      }),
    ).toBe("Put back 2 files. Moved 1 to the Trash. Left 1 alone: it changed after this reply.");
    expect(UNDO.report({ restored: [], removed: [], skipped: [] })).toBe("");
    expect(UNDO.report({ restored: ["a"], removed: [], skipped: [] })).toBe("Put back 1 file.");
  });

  it("uses plain words, never the machinery's", () => {
    const texts = [
      ...Object.values(UNDO).flatMap((w) =>
        typeof w === "string" ? [w] : typeof w === "function" ? [] : Object.values(w),
      ),
      ...Object.values(AGAIN).flatMap((w) => (typeof w === "string" ? [w] : [w(2)])),
      UNDO.summary(2),
    ];
    for (const t of texts) expect(t).not.toMatch(/checkpoint|manifest|blob|snapshot|\bsha\b|hash/i);
  });
});

// [0.5.0 B20.3] The words that hold a key are functions of the computer, written with
// shortcut() (src/lib/shortcut.ts): none holds a literal "Ctrl".
describe("[0.5.0 B20.3] the shortcut words", () => {
  it("writes the sidebar's hints with the computer's own keys", async () => {
    const { SIDEBAR_WORDS } = await import("./words");
    expect(SIDEBAR_WORDS.newChat(false)).toBe("New chat (Ctrl+N)");
    expect(SIDEBAR_WORDS.models(false)).toBe("Models (Ctrl+M)");
    expect(SIDEBAR_WORDS.settings(false)).toBe("Settings (Ctrl+,)");
    expect(SIDEBAR_WORDS.search(null, false)).toBe("Search chats (Ctrl+K)");
    expect(SIDEBAR_WORDS.newChat(true)).toBe("New chat (⌘N)");
    expect(SIDEBAR_WORDS.models(true)).toBe("Models (⌘M)");
    expect(SIDEBAR_WORDS.settings(true)).toBe("Settings (⌘,)");
    expect(SIDEBAR_WORDS.search(null, true)).toBe("Search chats (⌘K)");
  });

  // [0.5.0 A6] The search box says how many chats there are, once it knows.
  it("counts the chats in the search box's hint, and says nothing of a number it does not know", async () => {
    const { SIDEBAR_WORDS } = await import("./words");
    expect(SIDEBAR_WORDS.search(734, false)).toBe("Search 734 chats (Ctrl+K)");
    expect(SIDEBAR_WORDS.search(734, true)).toBe("Search 734 chats (⌘K)");
    expect(SIDEBAR_WORDS.search(1, false)).toBe("Search 1 chat (Ctrl+K)");
    // A long list reads with its thousands marked, as the app's other counts do.
    expect(SIDEBAR_WORDS.search(1234, false)).toBe("Search 1,234 chats (Ctrl+K)");
    expect(SIDEBAR_WORDS.search(null, true)).toBe("Search chats (⌘K)");
    // Never a literal key, never a made-up number.
    for (const text of [SIDEBAR_WORDS.search(2, true), SIDEBAR_WORDS.search(null, true)]) expect(text).not.toContain("Ctrl");
    expect(SIDEBAR_WORDS.search(null, false)).not.toMatch(/\d/);
  });

  it("names the row that ends a full chat list", async () => {
    const { SIDEBAR_WORDS } = await import("./words");
    expect(SIDEBAR_WORDS.showOlder).toBe("Show older chats");
    plain(SIDEBAR_WORDS.showOlder);
  });

  it("names the sheet's groups and its three new rows, with no key in them", async () => {
    const { SHORTCUT_WORDS } = await import("./words");
    expect(SHORTCUT_WORDS.groups).toEqual({ anywhere: "Anywhere", chat: "Chat", studio: "Studio", voice: "Voice and Talk" });
    expect(SHORTCUT_WORDS.studioCreate).toBe("Create a picture or video");
    expect(SHORTCUT_WORDS.voiceClip).toBe("Make the clip");
    expect(SHORTCUT_WORDS.talkEnd).toBe("End Talk");
    const all = [...Object.values(SHORTCUT_WORDS.groups), SHORTCUT_WORDS.studioCreate, SHORTCUT_WORDS.voiceClip, SHORTCUT_WORDS.talkEnd];
    for (const text of all) {
      plain(text);
      expect(text).not.toMatch(/ctrl|⌘|cmd/i);
    }
  });

  // [1.1.0 V7] The chat's two Esc rows: what Esc does with the focus in the chat, and in the panel.
  it("names the chat's two Esc rows, with no key in them", async () => {
    const { SHORTCUT_ESC } = await import("./words");
    expect(SHORTCUT_ESC.stopReply).toBe("Stop the reply and any running tool, with the focus in the chat");
    expect(SHORTCUT_ESC.closePanel).toBe("Close the panel, with the focus in it");
    for (const text of Object.values(SHORTCUT_ESC)) {
      plain(text);
      expect(text).not.toMatch(/ctrl|⌘|cmd/i);
    }
  });

  // [0.5.0 E1.1] The sheet's three zoom rows: what each does, with no key in the words.
  it("names the three zoom rows with no key in them", async () => {
    const { TEXT_SIZE } = await import("./words");
    expect(TEXT_SIZE.keys).toEqual({
      bigger: "Make text bigger",
      smaller: "Make text smaller",
      normal: "Normal text size",
    });
    for (const text of Object.values(TEXT_SIZE.keys)) {
      plain(text);
      expect(text).not.toMatch(/ctrl|⌘|cmd/i);
    }
  });

  it("asks the computer: isAppleComputer follows the platform it is asked on", async () => {
    const { isAppleComputer } = await import("./words");
    Object.defineProperty(navigator, "platform", { value: "MacIntel", configurable: true });
    try {
      expect(isAppleComputer()).toBe(true);
      Object.defineProperty(navigator, "platform", { value: "Win32", configurable: true });
      expect(isAppleComputer()).toBe(false);
    } finally {
      // The own property shadows jsdom's getter; removing it brings that back.
      delete (navigator as { platform?: string }).platform;
    }
  });
});

describe("Backend downloads' words (0.5.0 D5.1)", () => {
  it("says which engine is usually faster, in plain words", async () => {
    const { PACKS } = await import("./words");
    expect(PACKS.rocmVsVulkan).toBe(
      "Vulkan is usually faster for replies on this card; ROCm mostly helps long prompts and Inkling 2.",
    );
    plain(PACKS.rocmVsVulkan);
  });
});

describe("Models → Installed's words (0.5.0 B18)", () => {
  it("says how much a model remembers in words, and names the fold Details", async () => {
    const { INSTALLED_WORDS } = await import("./words");
    expect(INSTALLED_WORDS.details).toBe("Details");
    expect(INSTALLED_WORDS.addFile).toBe("Add a model file…");
    expect(INSTALLED_WORDS.remembers(8192)).toBe("remembers about 6,000 words");
    expect(INSTALLED_WORDS.remembers(40_960)).toBe("remembers about 30,000 words");
    expect(INSTALLED_WORDS.remembers(1_048_576)).toBe("remembers about 786,000 words");
    expect(INSTALLED_WORDS.remembers(512)).toBe("remembers about 300 words");
    for (const text of [INSTALLED_WORDS.addFile, INSTALLED_WORDS.details, INSTALLED_WORDS.remembers(8192)]) {
      plain(text);
      expect(text).not.toMatch(/Ctrl\+|GGUF|token|context/i);
    }
  });
});

describe("the message box's words (0.5.0 B4)", () => {
  it("B4.1: the box's words are plain, and each name contains its word", async () => {
    const { COMPOSER_WORDS, DICTATE, TALK } = await import("./words");
    expect(DICTATE.button.word).toBe("Dictate");
    expect(DICTATE.button.name.startsWith(`${DICTATE.button.word}: `)).toBe(true);
    expect(DICTATE.button.nameStop.startsWith(`${DICTATE.button.word}: `)).toBe(true);
    expect(DICTATE.button.nameWorking.startsWith(`${DICTATE.button.word}: `)).toBe(true);
    expect("Attach files").toContain(COMPOSER_WORDS.attachWord);
    expect(TALK.button).toContain(TALK.word);
    for (const text of [
      COMPOSER_WORDS.attachWord,
      DICTATE.button.word,
      DICTATE.button.name,
      DICTATE.button.nameStop,
      DICTATE.button.nameWorking,
      TALK.word,
    ]) {
      plain(text);
    }
  });

  it("B4.2: the tip's words are plain, and name both buttons", async () => {
    const { COMPOSER_TIP } = await import("./words");
    expect(COMPOSER_TIP.dictate).toContain("Dictate");
    expect(COMPOSER_TIP.talk).toContain("Talk");
    expect(COMPOSER_TIP.ok).toBe("Got it");
    for (const text of Object.values(COMPOSER_TIP)) plain(text);
  });

  it("B4.3: sendHint keeps the Enter wording and is plain", async () => {
    const { COMPOSER_WORDS } = await import("./words");
    expect(COMPOSER_WORDS.sendHint).toBe("Enter to send · Shift+Enter for a new line");
    plain(COMPOSER_WORDS.sendHint);
  });

  it("E1.2, B13.1, B21.1: Text size, chat month groups, and Show chats Panel tip are plain", async () => {
    const { CHAT_GROUP_WORDS, CHAT_WORDS, TEXT_SIZE } = await import("./words");
    expect(TEXT_SIZE.label).toBe("Text size");
    expect(TEXT_SIZE.choice(125)).toBe("125%");
    expect(CHAT_GROUP_WORDS.earlierThisMonth).toBe("Earlier this month");
    expect(CHAT_GROUP_WORDS.month("October")).toBe("October");
    expect(CHAT_GROUP_WORDS.month("December", 2025)).toBe("December 2025");
    expect(CHAT_WORDS.closesPanel).toBe("The Panel closes to make room.");
    expect(CHAT_WORDS.showChatsClosesPanel(false)).toBe("Show chats (Ctrl+B). The Panel closes to make room.");
    expect(CHAT_WORDS.showChatsClosesPanel(true)).toBe("Show chats (⌘B). The Panel closes to make room.");
    for (const text of [
      TEXT_SIZE.label,
      TEXT_SIZE.choice(100),
      CHAT_GROUP_WORDS.earlierThisMonth,
      CHAT_GROUP_WORDS.month("October"),
      CHAT_GROUP_WORDS.month("December", 2025),
      CHAT_WORDS.closesPanel,
      CHAT_WORDS.showChatsClosesPanel(true),
    ]) {
      plain(text);
    }
  });
});

describe("[0.5.0 C2] the export words", () => {
  it("contains no Ctrl+ and every file label is non-empty and within 200 characters", async () => {
    const { EXPORT_WORDS } = await import("./words");
    for (const v of Object.values(EXPORT_WORDS)) {
      if (typeof v === "string") {
        expect(v).not.toContain("Ctrl+");
      }
    }
    for (const [k, label] of Object.entries(EXPORT_WORDS.file)) {
      expect(label.length, `file.${k}`).toBeGreaterThan(0);
      expect(label.length, `file.${k}`).toBeLessThanOrEqual(200);
      expect(label, `file.${k}`).not.toContain("Ctrl+");
    }
  });

  it("reads plainly for 1, 2, and many chats, failed titles, and saved paths", async () => {
    const { EXPORT_WORDS } = await import("./words");
    expect(EXPORT_WORDS.exportingAll(1, 1)).toBe("Saving chats: 1 of 1");
    expect(EXPORT_WORDS.exportingAll(12, 40)).toBe("Saving chats: 12 of 40");
    expect(EXPORT_WORDS.exportedAll(1, "/tmp/chats")).toBe("Saved 1 chat to /tmp/chats.");
    expect(EXPORT_WORDS.exportedAll(2, "/tmp/chats")).toBe("Saved 2 chats to /tmp/chats.");
    expect(EXPORT_WORDS.exportedAll(40, "/tmp/chats")).toBe("Saved 40 chats to /tmp/chats.");
    expect(EXPORT_WORDS.exportAllFailed("Trip plans")).toBe("These could not be saved: Trip plans.");
    expect(EXPORT_WORDS.exportAllFailed("Trip plans, Old notes")).toBe(
      "These could not be saved: Trip plans, Old notes.",
    );
    expect(EXPORT_WORDS.saved("/tmp/chat.md")).toBe("Saved to /tmp/chat.md");
  });
});

describe("[0.6.0 C18.4 / C17] THINKING_HEADER and ANSWER_STYLE words", () => {
  it("THINKING_HEADER covers every menu level and thinking duration shape", async () => {
    const { THINKING_HEADER } = await import("./words");
    expect(THINKING_HEADER.button(THINKING_HEADER.off)).toBe("Thinking: Off");
    expect(THINKING_HEADER.button(THINKING_HEADER.low)).toBe("Thinking: Low");
    expect(THINKING_HEADER.button(THINKING_HEADER.short)).toBe("Thinking: Short");
    expect(THINKING_HEADER.button(THINKING_HEADER.medium)).toBe("Thinking: Medium");
    expect(THINKING_HEADER.button(THINKING_HEADER.long)).toBe("Thinking: Long");
    expect(THINKING_HEADER.button(THINKING_HEADER.modelSetting)).toBe("Thinking: Model's setting");
    expect(THINKING_HEADER.thinking).toBe("Thinking");
    expect(THINKING_HEADER.thoughtFor(null)).toBe("Thinking");
    expect(THINKING_HEADER.thoughtFor(400)).toBe("Thought for a moment");
    expect(THINKING_HEADER.thoughtFor(1_000)).toBe("Thought for 1 second");
    expect(THINKING_HEADER.thoughtFor(12_000)).toBe("Thought for 12 seconds");
    expect(THINKING_HEADER.thoughtFor(120_000)).toBe("Thought for 2 min");
    expect(THINKING_HEADER.thoughtFor(125_000)).toBe("Thought for 2 min 5 s");
  });

  it("ANSWER_STYLE formats maker, model, profile, and not-set lines", async () => {
    const { ANSWER_STYLE } = await import("./words");
    expect(ANSWER_STYLE.heading).toBe("How it answers");
    expect(ANSWER_STYLE.precise).toBe("Precise");
    expect(ANSWER_STYLE.creative).toBe("Creative");
    expect(ANSWER_STYLE.fromMaker(0.6)).toBe("Recommended by the model's maker: 0.6");
    expect(ANSWER_STYLE.fromModel(0.8)).toBe("Model's own default: 0.8");
    expect(ANSWER_STYLE.fromProfile(0.7)).toBe("Set by Model check: 0.7");
    expect(ANSWER_STYLE.notSet).toBe("Not set: the model's own default is used.");
  });
});

