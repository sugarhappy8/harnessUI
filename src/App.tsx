import { useEffect, useState } from "react";
import { Sidebar } from "./components/Sidebar";
import { ChatView } from "./components/ChatView";
import { Workbench } from "./components/Workbench";
import { SettingsDialog } from "./components/SettingsDialog";
import { ModelsDialog } from "./components/ModelsDialog";
import { FirstRun } from "./components/FirstRun";
import { ShortcutsDialog } from "./components/ShortcutsDialog";
import { AppNotices } from "./components/AppNotices";
import { ErrorBanner } from "./components/ErrorBanner";
import type { UpdatePlacement } from "./components/UpdateBox";
import { StudioView } from "./components/studio/StudioView";
import { StudioNotice } from "./components/studio/StudioNotice";
import { QuitWhileMaking } from "./components/studio/QuitWhileMaking";
import { PanelBoundary } from "./components/CrashNotice";
import { StudioBoundary } from "./components/studio/StudioBoundary";
import { VoiceView } from "./components/voice/VoiceView";
import { VoiceBoundary } from "./components/voice/VoiceBoundary";
import { followApprovals, followRunningTurn, turnChatId, useApp, toErrorInfo } from "./store/app";
import { followStudio, useStudio } from "./store/studio";
import { followVoice, useVoice } from "./store/voice";
import * as ipc from "./lib/ipc";
import { listFitsBesidePanel, RESIZE_SETTLE_MS } from "./lib/layout";
import { listenInEffect } from "./lib/listen";

/** Puts the cursor in Studio's prompt once Studio is shown (the next frame): the chat's message
 *  box it may have been in is hidden now, and the focus would fall to the page. */
function focusStudioPrompt() {
  requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-studio-prompt")));
}
/** The same for Voice's text box (0.3.0), once Voice is shown. */
function focusVoiceText() {
  requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-voice-text")));
}
/** Whether the Panel is open beside a chat now, read from the store: the key and event handlers
 *  of App keep the functions of its first drawing. */
function panelOpenNow(): boolean {
  const s = useApp.getState();
  return s.workbench.open && s.activeChatId !== null;
}

export default function App() {
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<string | undefined>(undefined);
  const [modelsOpen, setModelsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  // Each Ctrl/⌘ K: the list's search takes the focus once the list is there (it may be hidden).
  const [searchAsked, setSearchAsked] = useState(0);
  // null while loading; true once first run was completed or skipped.
  const [firstRunDone, setFirstRunDone] = useState<boolean | null>(ipc.isTauri() ? null : true);
  const { refreshChats, refreshModelOptions, setRuntime, newChat, stop, showError, error } = useApp();
  // 0.1.0 Studio: shown in place of the chat, which stays mounted (hidden) so its reply keeps
  // running and its draft stays. Studio is mounted when first opened, then kept.
  const studioShown = useStudio((s) => s.view === "studio");
  // Whether the chat is the section shown. Any other section has its place (Studio, Voice), and
  // the chat is hidden then.
  const chatShown = useStudio((s) => s.view === "chat");
  // Another chat opened draws the chat again after an error drawing it.
  const activeChatId = useApp((s) => s.activeChatId);
  const [studioMounted, setStudioMounted] = useState(studioShown);
  if (studioShown && !studioMounted) setStudioMounted(true);
  // 0.3.0 Voice: the third section, shown in place of the chat as Studio is, mounted when first
  // opened, then kept.
  const voiceShown = useStudio((s) => s.view === "voice");
  const [voiceMounted, setVoiceMounted] = useState(voiceShown);
  if (voiceShown && !voiceMounted) setVoiceMounted(true);

  // Task WW4: the Panel beside the chat (Workbench.tsx), drawn while a chat is open and shown.
  // Where the window is too narrow to keep the chat's column 360 px wide beside both it and the
  // chat list, the list folds away as Ctrl/⌘ B folds it while the Panel shows, in the same
  // drawing, and comes back as the Panel goes, unless the person showed or folded the list
  // themselves meanwhile. Ctrl/⌘ K still shows it. Task WW5: the room is measured again as the
  // window is resized (below), and a list the person moved while the Panel was open (Show chats,
  // Ctrl/⌘ B or K) is never folded for it again until the Panel closes.
  const panelOpen = useApp((s) => s.workbench.open && s.activeChatId !== null);
  const panelShown = panelOpen && chatShown;
  const [panelWas, setPanelWas] = useState(panelShown);
  const [foldedForPanel, setFoldedForPanel] = useState(false);
  const [movedBesidePanel, setMovedBesidePanel] = useState(false);
  const [panelOpenWas, setPanelOpenWas] = useState(panelOpen);
  if (panelOpen !== panelOpenWas) {
    setPanelOpenWas(panelOpen);
    // The Panel closed: the next one to open is measured afresh.
    if (!panelOpen) setMovedBesidePanel(false);
  }
  if (panelShown !== panelWas) {
    setPanelWas(panelShown);
    if (panelShown && sidebarOpen && !movedBesidePanel && !listFitsBesidePanel(window.innerWidth)) {
      setSidebarOpen(false);
      setFoldedForPanel(true);
    } else if (!panelShown && foldedForPanel) {
      setSidebarOpen(true);
      setFoldedForPanel(false);
    }
  }
  // [WW5 Q-2] While the Panel shows beside the list, a window made too narrow for both and a
  // 360 px column folds the list too, once its size has settled. A resize never shows the list:
  // a list the app folded comes back when the Panel closes, or with Show chats.
  useEffect(() => {
    if (!panelShown || !sidebarOpen || movedBesidePanel) return;
    let timer: number | undefined;
    const onResize = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (listFitsBesidePanel(window.innerWidth)) return;
        setSidebarOpen(false);
        setFoldedForPanel(true);
      }, RESIZE_SETTLE_MS);
    };
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      window.clearTimeout(timer);
    };
  }, [panelShown, sidebarOpen, movedBesidePanel]);
  // When the person moves the list, it is theirs: not the Panel's to bring back, and (moved
  // while the Panel is open) not the Panel's to fold again.
  /** The person shows or folds the chat list (Ctrl/⌘ B, Studio's and Voice's top bars). */
  const toggleList = () => {
    setSidebarOpen((o) => !o);
    setFoldedForPanel(false);
    if (panelOpenNow()) setMovedBesidePanel(true);
  };
  /** [WW5 Q-1] The chat's Show chats, at the start of its top bar while the list is folded, and
   *  Ctrl/⌘ K: shows the list as Ctrl/⌘ B does, also beside the Panel, and the list's search
   *  takes the keyboard's place (the button goes away with the fold). */
  const showList = () => {
    setSidebarOpen(true);
    setFoldedForPanel(false);
    if (panelOpenNow()) setMovedBesidePanel(true);
    setSearchAsked((n) => n + 1);
  };

  // Approval cards: Rust sends each request only to this window with a random id.
  // [0.0.7 P6] Each listener is stopped even when it starts after the cleanup ran, and the
  // cards waiting when this window (re)loaded are read once.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    return followApprovals();
  }, []);

  // [0.0.7 P6] Which chat's reply the app is writing, also one that went on while this
  // window reloaded.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    return followRunningTurn();
  }, []);

  // Studio's runs: their progress, also of runs that went on while this window reloaded.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    return followStudio();
  }, []);

  // Voice's events and the app's downloads, here outside Voice's boundary (Task WW3, R3-26): a
  // crash in Voice stops none of them, and a clip that ends meanwhile is shown as it ended.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    return followVoice();
  }, []);

  useEffect(() => {
    if (!ipc.isTauri()) return;
    const unlisten = listenInEffect(() => ipc.onRuntimeStatus(setRuntime));
    Promise.all([refreshChats(), refreshModelOptions(), ipc.runtimeStatus().then(setRuntime)]).catch(
      (err) => showError(toErrorInfo(err)),
    );
    ipc
      .firstRunInfo()
      .then((i) => setFirstRunDone(i.done))
      .catch(() => setFirstRunDone(true));
    return unlisten;
  }, [refreshChats, refreshModelOptions, setRuntime, showError]);

  // After the render that showed the list: its own effects ran first, so it hears this.
  useEffect(() => {
    if (searchAsked > 0) window.dispatchEvent(new Event("app:focus-search"));
  }, [searchAsked]);

  useEffect(() => {
    const onOpenModels = () => setModelsOpen(true);
    // A component deep in the tree asks for Settings on one page (detail: the tab name).
    const onOpenSettings = (event: Event) => {
      const tab: unknown = (event as CustomEvent<unknown>).detail;
      setSettingsTab(typeof tab === "string" ? tab : undefined);
      setSettingsOpen(true);
    };
    // Studio, on the tab the detail names ("image" or "video"), else on the one shown last;
    // "local" opens it on Get models (Settings → Studio, Models → Installed).
    const onOpenStudio = (event: Event) => {
      const tab: unknown = (event as CustomEvent<unknown>).detail;
      const studio = useStudio.getState();
      studio.showStudio(tab === "image" || tab === "video" ? tab : undefined);
      if (tab === "local") studio.showLocalModels(true);
      focusStudioPrompt();
    };
    // Voice, as it was left; "models" opens it on Get models (a voice model found in Models, a
    // reply read aloud with no voice model yet). A dialog it was asked from closes, so Voice is seen.
    const onOpenVoice = (event: Event) => {
      useStudio.getState().showVoice();
      if ((event as CustomEvent<unknown>).detail === "models") useVoice.getState().showGetModels(true);
      setSettingsOpen(false);
      setModelsOpen(false);
      focusVoiceText();
    };
    // Studio's top bar shows or hides the chat list, as Ctrl/⌘ B does.
    const onToggleSidebar = () => toggleList();
    window.addEventListener("app:open-models", onOpenModels);
    window.addEventListener("app:open-settings", onOpenSettings);
    window.addEventListener("app:open-studio", onOpenStudio);
    window.addEventListener("app:open-voice", onOpenVoice);
    window.addEventListener("app:toggle-sidebar", onToggleSidebar);
    return () => {
      window.removeEventListener("app:open-models", onOpenModels);
      window.removeEventListener("app:open-settings", onOpenSettings);
      window.removeEventListener("app:open-studio", onOpenStudio);
      window.removeEventListener("app:open-voice", onOpenVoice);
      window.removeEventListener("app:toggle-sidebar", onToggleSidebar);
    };
  }, []);

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      // A key something on screen already took: Esc that closed a dialog (Radix prevents its
      // default but lets it reach the window) or a popup, never also the reply being written.
      if (event.defaultPrevented) return;
      const mod = event.metaKey || event.ctrlKey;
      if (mod && event.key === ",") {
        event.preventDefault();
        setSettingsTab(undefined);
        setSettingsOpen(true);
      } else if (mod && event.key.toLowerCase() === "b") {
        event.preventDefault();
        toggleList();
      } else if (mod && event.key === "/") {
        event.preventDefault();
        setShortcutsOpen(true);
      } else if (mod && event.key.toLowerCase() === "m") {
        event.preventDefault();
        setModelsOpen(true);
      } else if (mod && event.key.toLowerCase() === "g") {
        event.preventDefault();
        useStudio.getState().showStudio();
        focusStudioPrompt();
      } else if (mod && event.key.toLowerCase() === "j") {
        event.preventDefault();
        useStudio.getState().showVoice();
        focusVoiceText();
      } else if (mod && event.key.toLowerCase() === "n") {
        event.preventDefault();
        useStudio.getState().showChat();
        void newChat();
      } else if (mod && event.key.toLowerCase() === "k") {
        event.preventDefault();
        showList();
      } else if (mod && event.key.toLowerCase() === "l") {
        event.preventDefault();
        useStudio.getState().showChat();
        window.dispatchEvent(new Event("app:focus-input"));
      } else if (event.key === "Escape") {
        // Esc never cancels a Studio job, nor the chat's reply while Studio is shown: there it
        // only closes the viewer or a popup. In Voice it never stops a clip either.
        if (useStudio.getState().view !== "chat") return;
        // [0.0.7 P6] The open chat's reply only: never one running in another chat.
        const s = useApp.getState();
        const turn = turnChatId(s);
        if (turn !== null && turn === s.activeChatId) void stop(turn);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [newChat, stop]);

  const onSettingsOpenChange = (open: boolean) => {
    setSettingsOpen(open);
    // Studio reads again what Settings may have changed (an endpoint added, a preference).
    if (!open) window.dispatchEvent(new Event("app:settings-closed"));
  };
  const dialogs = (
    <>
      <SettingsDialog open={settingsOpen} onOpenChange={onSettingsOpenChange} initialTab={settingsTab} />
      <ModelsDialog open={modelsOpen} onOpenChange={setModelsOpen} />
      <ShortcutsDialog open={shortcutsOpen} onOpenChange={setShortcutsOpen} />
      {/* Asked when the window is closed, or the app quit, while a local Studio job works. */}
      <QuitWhileMaking />
    </>
  );
  // The update box floats where it covers neither the message box nor the header's controls
  // (UpdateBox.tsx): over the foot of the sidebar, or under the header when the sidebar is
  // hidden, or in the corner of the first-run screen.
  const notices = (updatePlacement: UpdatePlacement) => (
    <AppNotices
      updatePlacement={updatePlacement}
      onOpenSettings={(tab) => {
        setSettingsTab(tab);
        setSettingsOpen(true);
      }}
    />
  );

  if (firstRunDone === null) return null;
  if (!firstRunDone) {
    return (
      <div className="flex h-full flex-col">
        {notices("corner")}
        <div className="min-h-0 flex-1">
          <FirstRun
            onDone={() => {
              setFirstRunDone(true);
              void refreshModelOptions();
            }}
            onOpenEndpoints={() => {
              setSettingsTab("endpoints");
              setSettingsOpen(true);
            }}
            onOpenModels={() => setModelsOpen(true)}
          />
        </div>
        {dialogs}
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col">
      {notices(sidebarOpen ? "sidebar" : "below-header")}
      <div className="flex min-h-0 flex-1">
        {sidebarOpen && (
          <Sidebar
            onOpenSettings={() => {
              setSettingsTab(undefined);
              setSettingsOpen(true);
            }}
            onOpenModels={() => setModelsOpen(true)}
          />
        )}
        <div className="flex min-w-0 flex-1 flex-col">
          {/* The app's error notice (a chat that could not be renamed, a model that did not
              load). The chat view draws it itself, so while the chat is hidden it is drawn
              here, above the section shown in its place: never out of sight, never twice. */}
          {error && !chatShown && (
            <div className="mx-auto w-full max-w-3xl shrink-0 px-4 pt-3">
              <ErrorBanner error={error} onDismiss={() => showError(null)} />
            </div>
          )}
          <div className="flex min-h-0 flex-1">
            <div className="relative flex min-w-0 flex-1" hidden={!chatShown}>
              {/* Each pane has its own error boundary: one that fails to draw shows a notice with
                  Try again in its place, and the sidebar and the other panes keep working. */}
              <PanelBoundary where="chat" fill resetKeys={[activeChatId]}>
                <ChatView chatListFolded={!sidebarOpen} onShowChatList={showList} />
              </PanelBoundary>
              {/* The workbench has its boundary inside, around the tab it shows. */}
              <Workbench />
              {/* A video that finished while the chat was shown. */}
              <StudioNotice />
            </div>
            {studioMounted && (
              <div className="flex min-w-0 flex-1" hidden={!studioShown}>
                <StudioBoundary>
                  <StudioView />
                </StudioBoundary>
              </div>
            )}
            {voiceMounted && (
              <div className="flex min-w-0 flex-1" hidden={!voiceShown}>
                <VoiceBoundary>
                  <VoiceView />
                </VoiceBoundary>
              </div>
            )}
          </div>
        </div>
      </div>
      {dialogs}
      {/* Only with the main window on screen, after first run: it asks about chats. */}
    </div>
  );
}
