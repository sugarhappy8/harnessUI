// Plain words for the app's technical values (0.0.6 D4, D8). Nothing on screen should show
// a raw identifier such as "vulkan", "Vulkan0" or "text_model". Every phrase of the model
// loading screens lives here, so the wording stays the same wherever it appears; the test
// walks every value of the contract's enums.
//
// Domain modules live under `./words/` and are re-exported here to preserve a stable public
// import path across the frontend.
export {
  BACKEND_WORDS,
  backendShortWords,
  backendWords,
  GPU_USE_WORDS,
  THINKING_WORDS,
  FIT_WORDS,
  CONTEXT_SOURCE_WORDS,
  LOAD_FAILURE_WORDS,
  stepDownAction,
  aboutWords,
  tokensWithWords,
  loadStageWords,
  adjustmentWords,
  SLOW_WORDS,
  IMAGE_FILE_WORDS,
  imageFileProgress,
  PACK_OLDER,
  PACKS,
  article,
  CANT_OPEN,
  cantOpenReason,
  refusedFileWords,
  retryCanWork,
  updateLine,
  cantOpenCardTip,
  wordsPerSecond,
  slowSpeedWords,
  readyLineParts,
  readyLine,
  automaticResult,
  TOO_LARGE_LINE,
  upgradeNoteWords,
  HELP,
  FASTER_REPLIES_LABEL,
  SPEEDUP_WORDS,
  MODEL_SPEED,
  measuredSpeedLine,
  ENGINE_SPEED,
  gpuLabel,
  gpuHelp,
  isAppleComputer,
  LOCAL_MARK,
  cloudGoesTo,
  cloudChipWords,
  placeMarkSpoken,
} from "./words/runtime";
export * from "./words/hardware";
export * from "./words/studio";
export * from "./words/models";
export * from "./words/voice";
export * from "./words/chat";
export * from "./words/connect";
export * from "./words/settings";
export * from "./words/handsfree";
