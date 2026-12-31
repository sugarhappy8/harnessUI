import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { Sidebar } from "./components/Sidebar";
import { ChatView } from "./components/ChatView";
import { Workbench } from "./components/Workbench";
import { SettingsDialog } from "./components/SettingsDialog";
import { ModelsDialog } from "./components/ModelsDialog";
import { ShortcutsDialog } from "./components/ShortcutsDialog";
import { CommandPalette } from "./components/CommandPalette";
import { FirstRun } from "./components/FirstRun";
import { AppNotices } from "./components/AppNotices";
import { ErrorBanner } from "./components/ErrorBanner";
import type { UpdatePlacement } from "./components/UpdateBox";
import { StudioView } from "./components/studio/StudioView";
import { StudioNotice } from "./components/studio/StudioNotice";
import { QuitWhileMaking } from "./components/studio/QuitWhileMaking";
import { PanelBoundary } from "./components/CrashNotice";
import { RoomLight } from "./components/light/RoomLight";
import { useLight, useRoom, useShare } from "./components/light/useLight";
import { StudioBoundary } from "./components/studio/StudioBoundary";
import { VoiceView } from "./components/voice/VoiceView";
import { VoiceBoundary } from "./components/voice/VoiceBoundary";
import { QuitWithTranscript } from "./components/voice/QuitWithTranscript";
import { UsingBar } from "./components/connect/UsingBar";
import { HostPairRequestDialog } from "./components/connect/PairDialog";
import { ProjectDialog } from "./components/ProjectDialog";
import { followApprovals, followRunningTurn, followToolsRefused, turnChatId, useApp, toErrorInfo } from "./store/app";
import { followVoiceBooks } from "./store/books";
import { followConnect } from "./store/connect";
import { followProjects } from "./store/projects";
import { followStudio, useStudio } from "./store/studio";
import { followVoice, useVoice } from "./store/voice";
import { useHandsFree } from "./store/handsfree";
import * as ipc from "./lib/ipc";
import { listFitsBesidePanel, listFitsWindow, pageWidth, RESIZE_SETTLE_MS, tooNarrowForList } from "./lib/layout";
import { usePanelCovers } from "./lib/usePanelCovers";
import { listenInEffect } from "./lib/listen";
import { useSectionArrival } from "./components/light/useSectionArrival";
import { sideWidth, useSideMove } from "./components/light/useSideMove";
import { installMotion } from "./lib/motion";
import { isMacNow } from "./lib/shortcut";

/** Puts the cursor in Studio's prompt once Studio is shown (the next frame): the chat's message
 *  box it may have been in is hidden now, and the focus would fall to the page. */
function focusStudioPrompt() {
  requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-studio-prompt")));
}
/** The same for Voice's text box (0.3.0), once Voice is shown. */
function focusVoiceText() {
  requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-voice-text")));
}
/** Whether the Panel shows beside the chat now (open, a chat open, and the chat the section
 *  shown), read from the stores: the key and event handlers of App keep the functions of its
 *  first drawing. */
function panelShownNow(): boolean {
  const s = useApp.getState();
  return s.workbench.open && s.activeChatId !== null && useStudio.getState().view === "chat";
}
/** [WW6 R-1] The person shows the chat list. Where the Panel shows and the window cannot hold the
 *  list, the Panel and a 360 px column side by side, the Panel closes ("closed"; its tab is kept,
 *  so it opens again on what it showed); where all three fit, the list goes beside it ("beside");
 *  with no Panel on screen, "alone". */
function makeRoomForList(): "alone" | "beside" | "closed" {
  if (!panelShownNow()) return "alone";
  if (listFitsBesidePanel(pageWidth())) return "beside";
  useApp.getState().closeWorkbench();
  return "closed";
}
/** Sends the keyboard to the chat's message box on the next frame if nothing holds it then. */
function focusInputIfLost() {
  requestAnimationFrame(() => {
    if (document.activeElement === null || document.activeElement === document.body) {
      window.dispatchEvent(new Event("app:focus-input"));
    }
  });
}

export default function App() {
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<string | undefined>(undefined);
  const [modelsOpen, setModelsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  // [0.5.0 B1.2] A window under 800 px starts with the chat list folded and folds a list the app
  // placed when resized narrower (covering E1.1's 616 px threshold too).
  const [sidebarOpen, setSidebarOpen] = useState(() => listFitsWindow(pageWidth()));
  const [foldedForWidth, setFoldedForWidth] = useState(() => !listFitsWindow(pageWidth()));
  const [shownByPerson, setShownByPerson] = useState(false);
  const [shownWhenFolded, setShownWhenFolded] = useState(false);
  // Whether the list shows, for the key and event handlers (they keep the first drawing's
  // functions), set before any of them can run.
  const listShownRef = useRef(sidebarOpen);
  useLayoutEffect(() => {
    listShownRef.current = sidebarOpen;
  });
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
  // The light in the room (styles/light.css) says what the model is doing.
  const light = useLight();
  const share = useShare(light);
  const room = useRoom();
  // Another chat opened draws the chat again after an error drawing it.
  const activeChatId = useApp((s) => s.activeChatId);
  const [studioMounted, setStudioMounted] = useState(studioShown);
  if (studioShown && !studioMounted) setStudioMounted(true);
  // 0.3.0 Voice: the third section, shown in place of the chat as Studio is, mounted when first
  // opened, then kept.
  const voiceShown = useStudio((s) => s.view === "voice");
  // The section shown comes in from its side: Chat, Studio and Voice stand in a row.
  const stageRef = useRef<HTMLDivElement>(null);
  const rowRef = useRef<HTMLDivElement>(null);
  const sideAskedRef = useRef<number | null>(null);
  useSideMove(rowRef, stageRef, sidebarOpen, sideAskedRef);
  useSectionArrival(stageRef, studioShown ? 1 : voiceShown ? 2 : 0);
  useEffect(() => installMotion(), []);
  const [voiceMounted, setVoiceMounted] = useState(voiceShown);
  if (voiceShown && !voiceMounted) setVoiceMounted(true);

  // Task WW4: the Panel beside the chat (Workbench.tsx), drawn while a chat is open and shown.
  // Where the window is too narrow to keep the chat's column 360 px wide beside both it and the
  // chat list, the list folds away as Ctrl/⌘ B folds it while the Panel shows, in the same
  // drawing, and comes back as the Panel goes, unless the person showed or folded the list
  // themselves meanwhile. Ctrl/⌘ K still shows it (WW6: in the Panel's place, below). Task WW5:
  // the room is measured again as the window is resized (below), and a list the person moved while
  // the Panel showed (Show chats, Ctrl/⌘ B or K) is never folded for it again until it closes:
  // where the window can no longer hold all three, that Panel gives way instead (WW6, below).
  const panelOpen = useApp((s) => s.workbench.open && s.activeChatId !== null);
  const panelShown = panelOpen && chatShown;
  // [0.5.0 E1.1] The chat under a Panel that covers it (a page under 680 px) is inert (below).
  const panelCovers = usePanelCovers();
  const chatCovered = panelOpen && panelCovers;
  // [0.5.0 B21.1] Whether the window can hold both the chat list and the Panel beside a 360 px
  // column. Kept current by its own resize listener so Show chats can warn when the Panel will
  // close to make room (the existing resize effect below returns early while the list is folded).
  const [listBeside, setListBeside] = useState(() => listFitsBesidePanel(pageWidth()));
  useEffect(() => {
    const onResize = () => setListBeside(listFitsBesidePanel(pageWidth()));
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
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
    if (panelShown && sidebarOpen && !movedBesidePanel && !listFitsBesidePanel(pageWidth())) {
      setSidebarOpen(false);
      setFoldedForPanel(true);
      setShownWhenFolded(shownByPerson);
      setShownByPerson(false);
    } else if (!panelShown && foldedForPanel) {
      setFoldedForPanel(false);
      if (listFitsWindow(pageWidth()) || shownWhenFolded) {
        setSidebarOpen(true);
        setShownWhenFolded(false);
      } else {
        setFoldedForWidth(true);
      }
    }
  }
  // [WW6 R-1, fix round 1] The chat's column never falls under 360 px, also where the person put
  // the list beside the Panel in a wide window: that list is never folded for the Panel again,
  // so where the window can no longer hold all three, the Panel gives way (its tab is kept), as
  // when the person shows the list in a narrow window. Back in the chat from Studio or Voice, in
  // a window made narrow while the chat was hidden (no resize is measured then), at once, before
  // the squeezed chat is painted; a list the app placed was folded as the Panel showed (above).
  useLayoutEffect(() => {
    if (panelShown && sidebarOpen && movedBesidePanel && !listFitsBesidePanel(pageWidth())) {
      useApp.getState().closeWorkbench();
    }
  }, [panelShown, sidebarOpen, movedBesidePanel]);
  // [WW5 Q-2] While the Panel shows beside the list, a window made too narrow for both and a
  // 360 px column folds the list too, once its size has settled, or (the list the person put
  // there, above) closes the Panel, and the keyboard that was in it goes to the message box. A
  // resize never shows the list: a list the app folded comes back when the Panel closes, or with
  // Show chats.
  useEffect(() => {
    if (!panelShown || !sidebarOpen) return;
    let timer: number | undefined;
    const onResize = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (listFitsBesidePanel(pageWidth())) return;
        if (movedBesidePanel) {
          useApp.getState().closeWorkbench();
          focusInputIfLost();
          return;
        }
        setSidebarOpen(false);
        setFoldedForPanel(true);
        setShownWhenFolded(shownByPerson);
        setShownByPerson(false);
      }, RESIZE_SETTLE_MS);
    };
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      window.clearTimeout(timer);
    };
  }, [panelShown, sidebarOpen, movedBesidePanel, shownByPerson]);
  // [0.5.0 B1.2] Under 800 px the app folds a list it placed (in Chat, Studio and Voice) once
  // the window's size settles, and brings it back at 800 px or more. A list the person showed
  // stays until the person folds it. While the Panel shows, a resize never shows the list (WW5);
  // widening to 800 px or more turns foldedForWidth into foldedForPanel so closing the Panel
  // brings it back.
  useEffect(() => {
    let timer: number | undefined;
    const onResize = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        const fits = listFitsWindow(pageWidth());
        if (panelShown) {
          if (fits && foldedForWidth) {
            setFoldedForWidth(false);
            setFoldedForPanel(true);
            setShownWhenFolded(false);
          }
          return;
        }
        if (!fits) {
          if (sidebarOpen && !shownByPerson) {
            setSidebarOpen(false);
            setFoldedForWidth(true);
          }
        } else if (foldedForWidth) {
          setSidebarOpen(true);
          setFoldedForWidth(false);
        }
      }, RESIZE_SETTLE_MS);
    };
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      window.clearTimeout(timer);
    };
  }, [panelShown, sidebarOpen, shownByPerson, foldedForWidth]);
  // [0.5.0 E1.1] In a window too narrow for the list and a 360 px column (under 616 px, e.g.
  // 720 px at 150% zoom), picking a chat from the list folds it again as a drawer closes.
  const [chatWas, setChatWas] = useState(activeChatId);
  if (activeChatId !== chatWas) {
    setChatWas(activeChatId);
    if (activeChatId !== null && tooNarrowForList(pageWidth()) && sidebarOpen) {
      setSidebarOpen(false);
      setShownByPerson(false);
      setFoldedForWidth(true);
    }
  }
  // When the person moves the list, it is theirs: not the Panel's to bring back, and (moved
  // while the Panel shows) not the Panel's to fold again. [WW6 R-1] Where the window cannot hold
  // the list, the Panel and a 360 px column side by side, the two take turns: the list shown by
  // the person (Show chats, Ctrl/⌘ B or K) closes the Panel, which opens again on what it showed
  // (its tab is kept), and opening the Panel folds the list as above. Wide enough for all three,
  // both stay. A move made in Studio or Voice, where no Panel shows, is not one beside it: back in
  // the chat, the Panel takes its turn again.
  /** The person shows or folds the chat list (Ctrl/⌘ B, Studio's and Voice's top bars). */
  const toggleList = () => {
    const shown = listShownRef.current;
    sideAskedRef.current = sideWidth(rowRef.current);
    setSidebarOpen(!shown);
    setFoldedForPanel(false);
    setFoldedForWidth(false);
    setShownWhenFolded(false);
    if (shown) {
      setShownByPerson(false);
      if (panelShownNow()) setMovedBesidePanel(true);
      return;
    }
    setShownByPerson(true);
    const room = makeRoomForList();
    if (room === "beside") setMovedBesidePanel(true);
    // The keyboard was in the Panel that closed: to the message box, never the page (as the
    // Panel's own Close does when what opened it is gone).
    if (room === "closed") focusInputIfLost();
  };
  /** [WW5 Q-1] The chat's Show chats, at the start of its top bar while the list is folded, and
   *  Ctrl/⌘ K: shows the list as Ctrl/⌘ B does (taking the Panel's place in a narrow window), and
   *  the list's search takes the keyboard's place (the button goes away with the fold). */
  const showList = () => {
    if (!listShownRef.current) {
      sideAskedRef.current = sideWidth(rowRef.current);
      setSidebarOpen(true);
      setFoldedForPanel(false);
      setFoldedForWidth(false);
      setShownWhenFolded(false);
      setShownByPerson(true);
      if (makeRoomForList() === "beside") setMovedBesidePanel(true);
    }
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

  // [0.5.0 A7] Which models' servers turned the tools of connected servers down (the app keeps the
  // list in memory): a chat on one of them says so above its message box.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    return followToolsRefused();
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
    const stopVoice = followVoice();
    const stopBooks = followVoiceBooks();
    return () => {
      stopVoice();
      stopBooks();
    };
  }, []);

  // Connect Part 1 (0.6.0 CN1): status updates, host pairing prompts, and notices.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    return followConnect();
  }, []);

  // Projects (0.6.5 C3): projects list and live updates on projects-changed.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    return followProjects();
  }, []);

  // [0.7.0 C14/C15] Open chat requested by Quick ask and refresh list when schedules run.
  useEffect(() => {
    if (!ipc.isTauri()) return;
    const stopOpen = listenInEffect(() =>
      ipc.onOpenChat((chatId) => {
        useStudio.getState().showChat();
        // A dialog left open would cover the chat that was asked for.
        setSettingsOpen(false);
        setModelsOpen(false);
        setPaletteOpen(false);
        setShortcutsOpen(false);
        const { refreshChats: refresh, openChat, showError: say } = useApp.getState();
        refresh().catch((e: unknown) => say(toErrorInfo(e)));
        openChat(chatId).catch((e: unknown) => say(toErrorInfo(e)));
      }),
    );
    const stopSched = listenInEffect(() =>
      ipc.onSchedulesChanged(() => {
        void useApp.getState().refreshChats();
      }),
    );
    const stopHfState = listenInEffect(() =>
      ipc.onHandsFreeState((s) => useHandsFree.getState().setStatus(s)),
    );
    const stopHfOpen = listenInEffect(() =>
      ipc.onHandsFreeOpenMain((target) => {
        if (target === "settings") {
          window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "handsFree" }));
        } else if (target === "voice") {
          window.dispatchEvent(new CustomEvent("app:open-settings", { detail: "voice" }));
        } else {
          window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }));
        }
      }),
    );
    return () => {
      stopOpen();
      stopSched();
      stopHfState();
      stopHfOpen();
    };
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
    const onOpenShortcuts = () => setShortcutsOpen(true);
    const onOpenPalette = () => setPaletteOpen(true);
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
      setSettingsOpen(false);
      setModelsOpen(false);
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
    window.addEventListener("app:open-shortcuts", onOpenShortcuts);
    window.addEventListener("app:open-palette", onOpenPalette);
    window.addEventListener("app:open-settings", onOpenSettings);
    window.addEventListener("app:open-studio", onOpenStudio);
    window.addEventListener("app:open-voice", onOpenVoice);
    window.addEventListener("app:toggle-sidebar", onToggleSidebar);
    return () => {
      window.removeEventListener("app:open-models", onOpenModels);
      window.removeEventListener("app:open-shortcuts", onOpenShortcuts);
      window.removeEventListener("app:open-palette", onOpenPalette);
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
      // [1.1.0 V7] The key that ends an input method's word is the method's, not a shortcut and not
      // the Esc that stops the reply (Safari and Chromium report it as key 229).
      if (event.isComposing || event.keyCode === 229) return;
      // On a Mac only ⌘: Control+N, P, F, B and K move and cut in its text boxes.
      const mod = isMacNow() ? event.metaKey && !event.ctrlKey : event.metaKey || event.ctrlKey;
      if (mod && event.key === ",") {
        event.preventDefault();
        setSettingsTab(undefined);
        setSettingsOpen(true);
      } else if (mod && event.key.toLowerCase() === "p") {
        event.preventDefault();
        setPaletteOpen((open) => !open);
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
      } else if (mod && event.key.toLowerCase() === "f" && useStudio.getState().view === "chat") {
        event.preventDefault();
        window.dispatchEvent(new Event("app:find-in-chat"));
      } else if (mod && event.key.toLowerCase() === "l") {
        event.preventDefault();
        useStudio.getState().showChat();
        window.dispatchEvent(new Event("app:focus-input"));
      } else if (event.key === "Escape") {
        // Esc never cancels a Studio job, nor the chat's reply while Studio is shown: there it
        // only closes the viewer or a popup. In Voice it never stops a clip either.
        if (useStudio.getState().view !== "chat") return;
        // [1.1.0 V7] Only a press of its own stops the reply. The repeats of an Esc still held come
        // from what the press closed (the panel, an edit, a dialog), which left the focus here.
        if (event.repeat) return;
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
      <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} />
      <ProjectDialog />
      {/* Asked when the window is closed, or the app quit, while a local Studio job works. */}
      <QuitWhileMaking />
      {/* Asked when closing with an unsaved recording transcript (C12). */}
      <QuitWithTranscript />
      {/* Asked on the host when another computer tries to pair with it (CN1.11a). */}
      <HostPairRequestDialog />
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
      <div className="flex h-full flex-col" data-light={light}>
        {notices("corner")}
        <div className="stage min-h-0 flex-1">
          <RoomLight room="home" />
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
    <div
      className="flex h-full flex-col overflow-hidden"
      data-light={light}
      data-share={share === null ? undefined : ""}
      style={{ "--loaded": share ?? 0 } as CSSProperties}
    >
      <UsingBar />
      {notices(sidebarOpen ? "sidebar" : "below-header")}
      <div ref={rowRef} className="flex min-h-0 flex-1 overflow-hidden">
        {sidebarOpen && (
          <Sidebar
            onOpenSettings={() => {
              setSettingsTab(undefined);
              setSettingsOpen(true);
            }}
            onOpenModels={() => setModelsOpen(true)}
          />
        )}
        <div className="stage flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          <RoomLight room={room} />
          {/* The app's error notice (a chat that could not be renamed, a model that did not
              load). The chat view draws it itself, so while the chat is hidden it is drawn
              here, above the section shown in its place: never out of sight, never twice. */}
          {error && !chatShown && (
            <div className="mx-auto w-full max-w-3xl shrink-0 px-4 pt-3">
              <ErrorBanner error={error} onDismiss={() => showError(null)} />
            </div>
          )}
          <div ref={stageRef} className="flex min-h-0 flex-1 overflow-hidden">
            <div className="relative flex min-w-0 flex-1" hidden={!chatShown}>
              {/* Each pane has its own error boundary: one that fails to draw shows a notice with
                  Try again in its place, and the sidebar and the other panes keep working.
                  [0.5.0 E1.1] Under 42.5rem (680 px: PANEL_COVERS_BELOW in lib/layout.ts) the Panel
                  covers the chat (Workbench.tsx), and the chat is inert while it does: out of the
                  tab order and not read by a screen reader, where Shift+Tab from the Panel's first
                  control landed in a message box nobody could see. Not `invisible`: under Reduce
                  motion every element has a 0.01 ms transition (styles.css), so a `visibility`
                  coming back was still hidden when Close gave the focus back, and the focus fell
                  to the page; `inert` comes off at once. The wrapper has no box of its own
                  (`contents`), so the chat's column is as it was. The Panel and the "video is
                  ready" notice are its siblings, not in it. Workbench's Close takes the Panel off
                  the page before it gives the focus back. */}
              <div className="contents" inert={chatCovered}>
                <PanelBoundary where="chat" fill resetKeys={[activeChatId]}>
                  <ChatView
                    chatListFolded={!sidebarOpen}
                    onShowChatList={showList}
                    showingClosesPanel={panelShown && !listBeside}
                  />
                </PanelBoundary>
              </div>
              {/* The workbench has its boundary inside, around the tab it shows. */}
              <Workbench />
              {/* A video that finished while the chat was shown. */}
              <StudioNotice />
            </div>
            {studioMounted && (
              <div className="flex min-h-0 min-w-0 flex-1" hidden={!studioShown}>
                <StudioBoundary>
                  <StudioView />
                </StudioBoundary>
              </div>
            )}
            {voiceMounted && (
              <div className="flex min-h-0 min-w-0 flex-1" hidden={!voiceShown}>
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
