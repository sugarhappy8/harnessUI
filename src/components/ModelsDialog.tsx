import { useEffect, useRef, useState } from "react";
import { Dialog, Tabs } from "radix-ui";
import { Download, HardDrive, Scale, Search, X } from "lucide-react";
import { Browse } from "./models/Browse";
import { Compare, CompareTabLabel } from "./models/Compare";
import { Downloads } from "./models/Downloads";
import { Installed } from "./models/Installed";
import { useDownloads } from "../store/downloads";
import { useTalk } from "../store/talk";
import { Changing } from "./light/Changing";
import { MovingLight } from "./light/MovingLight";
import { ignoreHeldKeys } from "./ui/heldKeys";
import { FOCUS_RING } from "./ui/styles";

// The Models dialog: the shell and its tabs. Each tab is its own file in ./models/ (0.0.5:
// Installed is WP2's, Browse and RepoDetail are WP4b's; a new tab adds one trigger and one
// content line here).

const tabClass =
  "inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-sm text-fg-muted " +
  "hover:text-fg data-[state=active]:font-medium data-[state=active]:text-fg " +
  FOCUS_RING;

/** The tabs a component elsewhere may ask for when it opens the dialog (`app:open-models`). */
const TABS = ["installed", "browse", "compare", "downloads"];

function parseOpenDetail(detail: unknown): { tab: string; query?: string } | null {
  if (typeof detail === "string" && TABS.includes(detail)) return { tab: detail };
  if (typeof detail === "object" && detail !== null && "tab" in detail) {
    const { tab, query } = detail as { tab?: unknown; query?: unknown };
    if (typeof tab === "string" && TABS.includes(tab)) {
      return { tab, query: typeof query === "string" ? query : undefined };
    }
  }
  return null;
}

export function ModelsDialog(props: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const [tab, setTab] = useState("installed");
  const [browseSeed, setBrowseSeed] = useState<{ id: number; query: string } | null>(null);
  // The tab asked for by the event that opens the dialog, until it opens.
  const [asked, setAsked] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(props.open);
  const activeDownloads = useDownloads(
    (s) => s.groups.filter((g) => g.status === "downloading" || g.status === "verifying").length,
  );
  // [0.4.1 final review M-2] Each opening starts on the tab asked for, else on Installed, never
  // on the tab it was left on: set as it opens, before anything acts on the tab (Compare ends
  // Talk, below). Not as it closes, so the closing dialog does not change under the eye.
  if (props.open !== wasOpen) {
    setWasOpen(props.open);
    if (props.open) {
      setTab(asked ?? "installed");
      setAsked(null);
    }
  } else if (props.open && asked !== null) {
    // Asked while it was open already: the tab changed at once.
    setAsked(null);
  }

  // A search handed over by the model menu fills Browse once: when Browse is left (another tab, or
  // the dialog closed) it is spent, so coming back does not search for it again.
  const sections = useRef<HTMLDivElement>(null);
  const browsing = props.open && tab === "browse";
  const [wasBrowsing, setWasBrowsing] = useState(browsing);
  if (browsing !== wasBrowsing) {
    setWasBrowsing(browsing);
    if (!browsing) setBrowseSeed(null);
  }

  // [0.0.7 P2] "Learn more" after a load without the image file opens the dialog on Installed:
  // the event's detail names the tab (or `{ tab, query }` to pre-fill Browse search).
  useEffect(() => {
    const onOpen = (event: Event) => {
      const parsed = parseOpenDetail((event as CustomEvent<unknown>).detail);
      if (parsed) {
        setTab(parsed.tab);
        setAsked(parsed.tab);
        if (parsed.query !== undefined) {
          setBrowseSeed((prev) => ({ id: (prev?.id ?? 0) + 1, query: parsed.query! }));
        }
      }
    };
    window.addEventListener("app:open-models", onOpen);
    return () => window.removeEventListener("app:open-models", onOpen);
  }, []);

  // [0.4.1 T5] Compare shown (its tab chosen, or the dialog asked to open on it) ends Talk. The
  // dialog opened on another tab, or with no tab asked (on Installed), does not: Talk's "chat
  // model" need opens the model picker, whose *Find and manage models…* may lead here.
  useEffect(() => {
    if (props.open && tab === "compare") useTalk.getState().end();
  }, [props.open, tab]);

  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content
          onOpenAutoFocus={ignoreHeldKeys}
          className="fixed top-1/2 left-1/2 flex h-[44rem] max-h-[86vh] [@media(max-height:28rem)]:max-h-[calc(100vh-3rem)] w-[54rem] max-w-[94vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface shadow-pop"
        >
          <div className="dialog-bar flex items-center justify-between rounded-t-2xl px-5 py-3">
            <Dialog.Title className="text-title">Models</Dialog.Title>
            <Dialog.Close
              className={`rounded-lg p-1.5 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
              aria-label="Close models"
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">Installed models, model search and downloads</Dialog.Description>
          <Tabs.Root value={tab} onValueChange={setTab} className="flex min-h-0 flex-1 flex-col">
            <div className="border-b border-border px-5 py-2.5">
              <Tabs.List
                ref={sections}
                className="niche relative isolate inline-flex flex-wrap gap-1 rounded-xl p-1"
                aria-label="Model sections"
              >
                <MovingLight within={sections} watch={tab} />
                <Tabs.Trigger value="installed" className={tabClass}>
                  <HardDrive size={14} className="shrink-0" aria-hidden />
                  Installed
                </Tabs.Trigger>
                <Tabs.Trigger value="browse" className={tabClass}>
                  <Search size={14} className="shrink-0" aria-hidden />
                  Browse
                </Tabs.Trigger>
                <Tabs.Trigger value="compare" className={tabClass}>
                  <Scale size={14} className="shrink-0" aria-hidden />
                  <CompareTabLabel />
                </Tabs.Trigger>
                <Tabs.Trigger value="downloads" className={tabClass}>
                  <Download size={14} className="shrink-0" aria-hidden />
                  Downloads
                  {activeDownloads > 0 && (
                    <span
                      aria-hidden
                      className="pop-on ml-0.5 inline-flex min-w-4 items-center justify-center rounded-full bg-accent/15 px-1.5 text-xs font-medium text-accent tabular-nums"
                    >
                      <Changing value={activeDownloads} />
                    </span>
                  )}
                </Tabs.Trigger>
              </Tabs.List>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto fade-foot p-5 pb-7">
              <Tabs.Content value="installed" className="tab-enter">
                <Installed onClose={() => props.onOpenChange(false)} onBrowse={() => setTab("browse")} />
              </Tabs.Content>
              <Tabs.Content value="browse" className="tab-enter">
                <Browse
                  initialQuery={browseSeed?.query}
                  initialQueryKey={browseSeed?.id}
                  onStarted={() => setTab("downloads")}
                />
              </Tabs.Content>
              <Tabs.Content value="compare" className="tab-enter">
                <Compare onOpen={setTab} />
              </Tabs.Content>
              <Tabs.Content value="downloads" className="tab-enter">
                <Downloads onBrowse={() => setTab("browse")} />
              </Tabs.Content>
            </div>
          </Tabs.Root>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
