// The preview page's entry: the app's own main.tsx, with Tauri's IPC mocked first.
// `?view=studio` opens Studio at start (as Ctrl+G does); the theme follows the browser's
// prefers-color-scheme (Playwright's `colorScheme`), as the app's "System" theme does.
// `?crash=root` draws a part that throws at once, to show the whole window's error notice.
// `__preview.showTalk(phase, mode?)` puts the chat box's talk panel in a phase (0.4.1 T5; see README),
// the open chat in an approval mode first when `mode` is given (0.5.0 A10).
import "../../src/lib/freeze";
import { installMocks } from "./mock/ipc";

installMocks();

const [{ StrictMode, createElement }, { createRoot }, { default: App }, { UiProviders }, { AppRoot }, trusted, theme, app, studioStore, appStore, crash, talkStore, words, approvalStore] =
  await Promise.all([
    import("react"),
    import("react-dom/client"),
    import("../../src/App"),
    import("../../src/components/ui/UiProviders"),
    import("../../src/components/CrashNotice"),
    import("../../src/lib/trustedTypes"),
    import("../../src/lib/theme"),
    import("../../src/lib/app"),
    import("../../src/store/studio"),
    import("../../src/store/app"),
    import("../../src/lib/crash"),
    import("../../src/store/talk"),
    import("../../src/lib/words"),
    import("../../src/lib/approvalMode"),
  ]);
await import("../../src/styles.css");

trusted.installTrustedTypes();
theme.applyTheme("system");
document.title = app.APP_NAME;

const preview = (window as unknown as { __preview: Record<string, unknown> }).__preview;
preview.useStudio = studioStore.useStudio;
preview.useApp = appStore.useApp;
preview.useTalk = talkStore.useTalk;

// [0.4.1 T5] Talk's phases after "needs" need a real microphone, which the page has none of: this
// sets the store as Talk would (its line, a level for the circle), with nothing listening. The
// circle's tap and End act on the real store (End ends, as `end()` does from any phase).
const { TALK } = words;
const TALK_SHOWN: Record<
  string,
  { line: string; level?: number; notice?: string; liveWords?: string; pauseFix?: "load" | "choose" | "retry" | null }
> = {
  checking: { line: TALK.checking },
  listening: { line: TALK.listening, level: 0.35 },
  hearing: { line: TALK.hearing, level: 0.86 },
  hearingLive: { line: TALK.hearing, level: 0.86, liveWords: "Can you make the summary shorter and add" },
  turning: { line: TALK.turning },
  thinking: { line: TALK.thinking },
  speaking: { line: TALK.speaking },
  waiting: { line: TALK.waiting },
  paused: { line: TALK.pausedIdle, pauseFix: null },
  failed: { line: TALK.sendFailed("The model stopped while it was loading."), pauseFix: "retry" },
  // [0.5.0 B5.1] Paused on model-not-loaded with the Load model fix button.
  failedLoad: { line: TALK.sendFailed("No model is loaded."), pauseFix: "load" },
  // [0.5.0 A8.1] Listening, with the notice for words dropped as made up.
  notCaught: { line: TALK.listening, level: 0.35, notice: TALK.notCaught },
};
// [0.5.0 A10] `mode` (`ask`, `allowAll` or `fullAccess`) puts the open chat in that approval mode
// first, as the header's menu does (the mock keeps it), so the panel, the header and the line under
// the box agree: the panel warns in the last two. Without it the chat keeps the mode it has.
preview.showTalk = async (phase: string, mode?: string) => {
  const shown = TALK_SHOWN[phase];
  if (!shown) throw new Error(`no such Talk phase: ${phase}`);
  const chatId = appStore.useApp.getState().activeChatId;
  if (mode !== undefined) {
    if (chatId === null) throw new Error("no chat is open to put in an approval mode");
    await approvalStore.useApprovalMode.getState().setMode(chatId, mode as never);
  }
  const talkPhase =
    phase === "failed" || phase === "failedLoad"
      ? "paused"
      : phase === "notCaught"
        ? "listening"
        : phase === "hearingLive"
          ? "hearing"
          : phase;
  talkStore.useTalk.setState({
    phase: talkPhase as never,
    line: shown.line,
    liveWords: shown.liveWords ?? "",
    level: shown.level ?? 0,
    needs: [],
    notice: shown.notice ?? null,
    // Why Talk paused, which decides the colour and the hint: 60 s of quiet, or a failure.
    pausedBy: phase === "paused" ? "idle" : phase === "failed" || phase === "failedLoad" ? "failure" : null,
    pauseFix: shown.pauseFix ?? null,
    chatId,
  });
};

const params = new URLSearchParams(location.search);
if (params.get("view") === "studio") studioStore.useStudio.getState().showStudio("image");
if (params.get("talklive") === "1") {
  void (preview.showTalk as (p: string) => Promise<void>)("hearingLive");
}

const hfParam = params.get("handsfree");
let handsFreeNode: ReturnType<typeof createElement> | null = null;
if (hfParam) {
  const [{ HandsFreePill }, { OverlayStage }] = await Promise.all([
    import("../../src/handsfree/HandsFreePill"),
    import("../../src/overlay/OverlayStage"),
  ]);
  const baseStatus = {
    phase: "idle" as const,
    mode: "act" as const,
    speed: "turbo" as const,
    goal: "Open Downloads and find my invoice",
    stepIndex: 3,
    maxSteps: 24,
    caption: "Clicking Downloads folder",
    lastLatencyMs: 340,
    modelName: "Qwen3-VL 8B",
    supportsVision: true,
    computerAvailable: true,
    screenRecordingGranted: true,
    accessibilityGranted: true,
    pendingConfirmation: null,
    pausedReason: null,
    error: null,
    errorCode: null,
    guideMessage: null,
    speakStatus: true,
    speechReady: true,
    speechModelName: "Qwen3-ASR 0.6B",
    speechLoaded: true,
    speechLoading: false,
    speechDownloading: false,
    speechOfferName: "Qwen3-ASR 0.6B",
    speechOfferBytes: 640_000_000,
    voiceReady: true,
    voiceModelName: "Kokoro Fast",
    voiceLoaded: true,
    voiceLoading: false,
    voiceDownloading: false,
    voiceOfferName: "Kokoro Fast",
    voiceOfferBytes: 340_000_000,
  };
  const status =
    hfParam === "idle" || hfParam === "listening"
      ? {
          ...baseStatus,
          phase: "idle" as const,
          stepIndex: 0,
          caption: "",
          lastLatencyMs: null,
        }
      : hfParam === "done"
        ? {
            ...baseStatus,
            phase: "done" as const,
            stepIndex: 4,
            caption: "Found invoice-2026.pdf in Downloads.",
            lastLatencyMs: 290,
          }
        : hfParam === "error"
          ? {
              ...baseStatus,
              phase: "error" as const,
              stepIndex: 3,
              caption: "The model returned an unreadable response.",
              error: "Try another vision model or switch speed to Balanced.",
              errorCode: "model_parse_failed",
            }
          : hfParam === "guide"
            ? {
                ...baseStatus,
                phase: "guiding" as const,
                mode: "guide" as const,
                caption: "Click Models to pick a local vision model",
                guideMessage: "Click Models to pick a local vision model",
              }
            : hfParam === "confirm"
              ? {
                  ...baseStatus,
                  phase: "confirming" as const,
                  caption: "Type \"rm -rf tmp\" in Terminal",
                  pendingConfirmation: {
                    id: "confirm-preview-1",
                    summary: "Type into Terminal",
                    reason: "Terminals can run powerful commands and always ask first.",
                    targetApp: "Terminal",
                    actionKind: "type",
                  },
                }
              : hfParam === "paused"
                ? {
                    ...baseStatus,
                    phase: "paused" as const,
                    caption: "Paused",
                    pausedReason: "You moved the mouse — paused so you stay in control.",
                  }
                : hfParam === "novision"
                  ? {
                      ...baseStatus,
                      phase: "idle" as const,
                      stepIndex: 0,
                      caption: "",
                      lastLatencyMs: null,
                      modelName: "Llama-3.2-3B-Text",
                      supportsVision: false,
                    }
                  : hfParam === "novoice"
                    ? {
                        ...baseStatus,
                        phase: "idle" as const,
                        stepIndex: 0,
                        caption: "",
                        lastLatencyMs: null,
                        voiceReady: false,
                        voiceModelName: null,
                        voiceLoaded: false,
                        speechReady: false,
                        speechModelName: null,
                        speechLoaded: false,
                      }
                    : { ...baseStatus, phase: "acting" as const };

  const overlayState =
    hfParam === "guide"
      ? {
          mode: "handsfree-guide",
          annotations: [
            {
              id: "guide-box-1",
              kind: "box",
              x: 0.42,
              y: 0.28,
              width: 0.22,
              height: 0.14,
              label: "Click here to switch your vision model",
              step: 2,
            },
          ],
        }
      : hfParam === "act" || hfParam === "1"
        ? {
            mode: "handsfree-act",
            annotations: [
              {
                id: "act-ripple-1",
                kind: "ripple",
                x: 0.62,
                y: 0.56,
                label: "Clicking Downloads folder",
                step: 3,
              },
            ],
          }
        : { mode: "idle", annotations: [] };

  const previewModels =
    hfParam === "novision"
      ? [
          {
            path: "/models/Qwen3-VL-8B-Q4_K_M.gguf",
            name: "Qwen3-VL 8B",
            sizeBytes: 5_200_000_000,
            loaded: false,
          },
          {
            path: "/models/Gemma-3-12B-Q4_K_M.gguf",
            name: "Gemma 3 12B",
            sizeBytes: 7_400_000_000,
            loaded: false,
          },
        ]
      : [];

  handsFreeNode = createElement(
    "div",
    { className: "pointer-events-none fixed inset-0 z-50" },
    createElement(OverlayStage, { state: overlayState }),
    createElement(
      "div",
      { className: "pointer-events-auto fixed bottom-8 left-1/2 w-full max-w-[612px] -translate-x-1/2 px-4" },
      createElement(HandsFreePill, {
        initialStatus: status,
        previewModels,
        previewListening: hfParam === "listening",
        previewTrayOpen: hfParam === "novoice",
        embedded: true,
      }),
    ),
  );
}

function Crash(): never {
  throw new TypeError("A deliberate error from the preview's ?crash=root");
}
const drawn =
  params.get("crash") === "root"
    ? createElement(Crash)
    : createElement("div", { className: "contents" }, createElement(App), handsFreeNode);
const root = document.getElementById("root");
if (root) createRoot(root, crash.rootErrorHandlers(root)).render(createElement(StrictMode, null, createElement(AppRoot, null, createElement(UiProviders, null, drawn))));
