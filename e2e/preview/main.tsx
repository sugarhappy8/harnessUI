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

function Crash(): never {
  throw new TypeError("A deliberate error from the preview's ?crash=root");
}
const drawn = params.get("crash") === "root" ? createElement(Crash) : createElement(App);
const root = document.getElementById("root");
if (root) createRoot(root, crash.rootErrorHandlers(root)).render(createElement(StrictMode, null, createElement(AppRoot, null, createElement(UiProviders, null, drawn))));
