import { useLayoutEffect, useRef, type ComponentType, type KeyboardEvent } from "react";
import { flushSync } from "react-dom";
import { BookOpen, Layers, ListChecks, PanelsTopLeft, X } from "lucide-react";
import { useApp, type WorkbenchTab } from "../store/app";
import { ArtifactsTab } from "./workbench/ArtifactsTab";
import { TaskTab } from "./workbench/TaskTab";
import { SourcesTab } from "./workbench/SourcesTab";
import { ContextTab } from "./workbench/ContextTab";
import { isFocusAsked, usePanelFocus } from "./workbench/usePanelFocus";
import { PanelBoundary } from "./CrashNotice";
import { MovingLight } from "./light/MovingLight";
import { ICON_BUTTON } from "./studio/styles";
import { focusQuietly } from "./ui/quietFocus";
import { FOCUS_RING } from "./ui/styles";
import { usePanelCovers } from "../lib/usePanelCovers";
import { Tip } from "./ui/Tip";

/** The tabs, in order. Each tab is one file in `workbench/`, owned by its feature. */
const TABS: {
  id: WorkbenchTab;
  label: string;
  icon: ComponentType<{ size?: number; className?: string }>;
  view: ComponentType<{ chatId: number }>;
}[] = [
  { id: "artifacts", label: "Artifacts", icon: PanelsTopLeft, view: ArtifactsTab },
  { id: "task", label: "Task", icon: ListChecks, view: TaskTab },
  { id: "sources", label: "Sources", icon: BookOpen, view: SourcesTab },
  { id: "context", label: "Context", icon: Layers, view: ContextTab },
];

/** [0.3.0 C4] A tab of the panel's segmented control, as Studio's [Pictures | Video]
 *  (studio/KindTabs.tsx): the one shown (`aria-selected`) is raised on the surface. In a panel
 *  under 28rem (the window at its smallest) the tabs lose their icons and some padding, so the
 *  four names and Close still fit on the row. */
const TAB =
  "flex shrink-0 items-center gap-1.5 rounded-md px-3 py-1 text-sm whitespace-nowrap hover:text-fg " +
  "aria-selected:font-medium aria-selected:text-fg " +
  "@max-md:px-2 " +
  FOCUS_RING;

/** Arrow keys, Home and End move between the tabs, and a tab that gets the focus is shown, as the
 *  chat list's section tabs do (Sidebar.tsx). Only the selected tab is in the Tab order. */
function moveAmongTabs(e: KeyboardEvent<HTMLElement>) {
  if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
  const tabs = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('[role="tab"]'));
  const at = tabs.indexOf(document.activeElement as HTMLButtonElement);
  if (at < 0) return;
  const to =
    e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : (at + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
  e.preventDefault();
  tabs[to]?.focus();
  tabs[to]?.click();
}

/** The panel beside the chat: what the model made, what it is working on, what it read
 *  and what it will be sent. Shown only while a chat is open. */
export function Workbench() {
  const workbench = useApp((s) => s.workbench);
  const chatId = useApp((s) => s.activeChatId);
  const openWorkbench = useApp((s) => s.openWorkbench);
  const closeWorkbench = useApp((s) => s.closeWorkbench);
  // [WW2 R2-19] What had the focus as the panel opened (its Panel button, an artifact's or a
  // pin's button): Close gives the focus back to it, else to the message box, never the page.
  const opener = useRef<HTMLElement | null>(null);
  // [0.5.0 E1.1] Opened over the chat (a page under 680 px, where the chat goes inert under it:
  // App.tsx), what had the focus is covered and the focus would fall to the page: it goes to the
  // selected tab. Beside the chat it stays where it was. [1.1.0 V7] Not after the header's More menu
  // opened it (`openWithFocus`): the panel takes room from the header, whose narrow form has another
  // More button. A panel that opens by itself (the model wrote an artifact) leaves the focus alone.
  const covers = usePanelCovers();
  const tabs = useRef<HTMLDivElement>(null);
  const selectedTab = useRef<HTMLButtonElement | null>(null);
  useLayoutEffect(() => {
    if (!workbench.open) return;
    const now = document.activeElement;
    opener.current = now instanceof HTMLElement && now !== document.body ? now : null;
    if (covers || isFocusAsked()) selectedTab.current?.focus();
    // Only as the panel opens: a window that narrows later does not move the keyboard.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workbench.open]);
  const shown = workbench.open && chatId !== null;
  const aside = useRef<HTMLElement>(null);
  const keepsFocus = usePanelFocus(aside, shown);
  if (!shown) return null;
  const close = () => {
    const back = opener.current;
    opener.current = null;
    // [0.5.0 E1.1] Under 680 px the chat is inert while the panel covers it (App.tsx), and an inert
    // element takes no focus: the panel comes off the page, and the chat is no longer inert, before
    // the focus goes back to the button in it that opened the panel (or to the message box).
    flushSync(closeWorkbench);
    if (back?.isConnected) focusQuietly(back);
    else window.dispatchEvent(new Event("app:focus-input"));
  };
  // [1.1.0 V7] Esc with the focus in the panel closes it, as Close does, and takes the key: the
  // window's Esc would stop the reply, and App.tsx leaves a key that was taken alone. Not an Esc that
  // a control in the panel already took, nor one from a dialog or menu the panel opened (a portal:
  // React passes its key up through the panel, but it is not in the panel on the page), nor one that
  // ends an input method's word, nor the repeats of one still held (it left an edit or a dialog).
  const onEscape = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "Escape" || e.repeat || e.defaultPrevented) return;
    if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
    if (!(e.target instanceof Node) || !e.currentTarget.contains(e.target)) return;
    e.preventDefault();
    // Not over words that would go with it (a new pin being typed), wherever in the panel the focus is.
    if (!e.currentTarget.querySelector("[data-unsaved]")) close();
  };
  const current = TABS.find((t) => t.id === workbench.tab) ?? TABS[0]!;
  const View = current.view;
  return (
    // [0.3.0 C4] On the surface, like Studio's side panel, so it reads as a panel beside the
    // page whether the page is the chat's or Studio's grey. Above the chat's header (`z-10`, and
    // later in the page): in the smallest window the header's model chip is wider than the
    // chat's column, and must go under the panel, not over its tabs.
    // [0.5.0 E1.1] Under 42.5rem (680 px: its own 20rem and a 360 px column, PANEL_COVERS_BELOW in
    // lib/layout.ts) there is no room beside the chat: it covers the chat, and Close shows the chat
    // again. That is a small window at a big zoom or Text size (720 px at 150% is 480), never one at
    // 100%. `covers` and not a media query here, whose rem does not follow the Text size.
    // [1.1.0 V7] The panel itself takes the focus (tabIndex -1, no ring) where a click lands on its
    // text, as a click on a control does. Without it the focus would fall to the page after such a
    // click, and Esc there would stop the reply instead of closing the panel.
    <aside
      ref={aside}
      data-covers={covers || undefined}
      tabIndex={-1}
      className="@container workbench-enter relative z-10 flex w-[min(46vw,44rem)] min-w-80 shrink-0 flex-col border-l border-border bg-surface outline-none data-covers:absolute data-covers:inset-0 data-covers:w-auto data-covers:min-w-0"
      aria-label="Workbench"
      onKeyDown={onEscape}
      {...keepsFocus}
    >
      <div className="flex items-center justify-between gap-2 border-b border-border px-3 py-2 @max-md:px-2">
        {/* [0.3.0 P1] Where the four do not fit (a wider font, larger text), they scroll inside
            this row and the page never scrolls sideways; a focused tab's ring fits in the 2 px
            padding, so the row does not cut it. */}
        <div
          ref={tabs}
          className="niche relative isolate flex min-w-0 gap-0.5 overflow-x-auto rounded-lg p-0.5 text-fg-muted"
          role="tablist"
          aria-label="Workbench tabs"
          onKeyDown={moveAmongTabs}
        >
          <MovingLight within={tabs} watch={current.id} />
          {TABS.map((t) => (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={t.id === current.id}
              tabIndex={t.id === current.id ? 0 : -1}
              ref={t.id === current.id ? selectedTab : undefined}
              onClick={() => openWorkbench(t.id)}
              className={TAB}
            >
              <t.icon size={14} aria-hidden className="shrink-0 @max-md:hidden" />
              {t.label}
            </button>
          ))}
        </div>
        <Tip content="Close the panel">
          <button
            type="button"
            onClick={close}
            aria-label="Close the panel"
            className={ICON_BUTTON}
          >
            <X size={15} aria-hidden />
          </button>
        </Tip>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto" role="tabpanel" aria-label={current.label}>
        {/* A tab that fails to draw shows a notice here; the tab list and Close stay, and
            another tab, another chat or opening the panel on a tab draws it again. */}
        <div key={current.id} className="tab-enter h-full">
          <PanelBoundary where="workbench" fill resetKeys={[current.id, chatId]}>
            <View key={chatId} chatId={chatId} />
          </PanelBoundary>
        </div>
      </div>
    </aside>
  );
}
