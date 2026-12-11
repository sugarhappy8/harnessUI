import { useEffect, useState } from "react";
import { Dialog, Tabs } from "radix-ui";
import { X } from "lucide-react";
import { Browse } from "./models/Browse";
import { Compare, CompareTabLabel } from "./models/Compare";
import { Downloads } from "./models/Downloads";
import { Installed } from "./models/Installed";
import { useTalk } from "../store/talk";

// The Models dialog: the shell and its tabs. Each tab is its own file in ./models/ (0.0.5:
// Installed is WP2's, Browse and RepoDetail are WP4b's; a new tab adds one trigger and one
// content line here).

const tabClass =
  "rounded-md px-3 py-1.5 text-sm data-[state=active]:bg-bg-muted data-[state=active]:font-medium hover:bg-bg-muted";

/** The tabs a component elsewhere may ask for when it opens the dialog (`app:open-models`). */
const TABS = ["installed", "browse", "compare", "downloads"];

export function ModelsDialog(props: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const [tab, setTab] = useState("installed");
  // The tab asked for by the event that opens the dialog, until it opens.
  const [asked, setAsked] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(props.open);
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

  // [0.0.7 P2] "Learn more" after a load without the image file opens the dialog on Installed:
  // the event's detail names the tab (App opens the dialog itself).
  useEffect(() => {
    const onOpen = (event: Event) => {
      const wanted: unknown = (event as CustomEvent<unknown>).detail;
      if (typeof wanted === "string" && TABS.includes(wanted)) {
        setTab(wanted);
        setAsked(wanted);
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
        <Dialog.Content className="fixed top-1/2 left-1/2 flex h-[38rem] max-h-[calc(100vh-9rem)] [@media(max-height:28rem)]:max-h-[calc(100vh-3rem)] w-[52rem] max-w-[94vw] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface shadow-pop">
          <div className="flex items-center justify-between border-b border-border px-5 py-3">
            <Dialog.Title className="text-base font-semibold">Models</Dialog.Title>
            <Dialog.Close className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg" aria-label="Close models">
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">Installed models, model search and downloads</Dialog.Description>
          <Tabs.Root value={tab} onValueChange={setTab} className="flex min-h-0 flex-1 flex-col">
            <Tabs.List className="flex gap-1 border-b border-border px-4 py-2" aria-label="Model sections">
              <Tabs.Trigger value="installed" className={tabClass}>Installed</Tabs.Trigger>
              <Tabs.Trigger value="browse" className={tabClass}>Browse</Tabs.Trigger>
              <Tabs.Trigger value="compare" className={tabClass}><CompareTabLabel /></Tabs.Trigger>
              <Tabs.Trigger value="downloads" className={tabClass}>Downloads</Tabs.Trigger>
            </Tabs.List>
            <div className="min-h-0 flex-1 overflow-y-auto p-5">
              <Tabs.Content value="installed"><Installed onClose={() => props.onOpenChange(false)} /></Tabs.Content>
              <Tabs.Content value="browse"><Browse onStarted={() => setTab("downloads")} /></Tabs.Content>
              <Tabs.Content value="compare"><Compare onOpen={setTab} /></Tabs.Content>
              <Tabs.Content value="downloads"><Downloads /></Tabs.Content>
            </div>
          </Tabs.Root>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
