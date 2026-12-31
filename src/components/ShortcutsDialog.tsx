import { useEffect, useId, useState } from "react";
import { Dialog } from "radix-ui";
import { X } from "lucide-react";
import * as ipc from "../lib/ipc";
import { isMac, shortcutKeys } from "../lib/shortcut";
import { FOCUS_RING } from "./ui/styles";
import { DICTATE, SHORTCUT_ESC, SHORTCUT_WORDS, STUDIO_NAV, STUDIO_VIEWER_KEYS, TEXT_SIZE, VOICE_NAV } from "../lib/words";

/** [0.5.0 B20.3] One group of the sheet: a heading and the table under it. A row is its keys,
 *  written as `shortcutKeys` reads them ("Mod+B", "Enter"), and what they do. */
interface Group {
  title: string;
  rows: readonly (readonly [spec: string, what: string])[];
  /** The stop hotkey's row follows the rows: its keys are the ones set in Settings. */
  stopHotkey?: true;
}

const GROUPS: readonly Group[] = [
  {
    title: SHORTCUT_WORDS.groups.anywhere,
    rows: [
      ["Mod+P", "Quick actions and model switcher"],
      ["Mod+M", "Models"],
      ["Mod+G", STUDIO_NAV.name],
      ["Mod+J", VOICE_NAV.name],
      ["Mod+,", "Settings"],
      ["Mod+/", "This list"],
      // [0.5.0 E1.1] Tauri's zoom keys for the main window (`zoomHotkeysEnabled`), not the app's
      // own: "Mod++" is Mod and the plus key. The mouse wheel with Ctrl zooms too.
      ["Mod++", TEXT_SIZE.keys.bigger],
      ["Mod+-", TEXT_SIZE.keys.smaller],
      ["Mod+0", TEXT_SIZE.keys.normal],
    ],
    stopHotkey: true,
  },
  {
    title: SHORTCUT_WORDS.groups.chat,
    rows: [
      ["Mod+N", "New chat"],
      ["Mod+K", "Search chats"],
      ["Mod+F", "Find in this chat"],
      ["Mod+L", "Focus the message box"],
      ["Mod+B", "Show or hide the chat list"],
      ["Enter", "Send (Shift+Enter: new line)"],
      // [0.4.0 B2] Held while the message box (or Voice's box) has the keyboard.
      ["Mod+Shift+Space", DICTATE.shortcutRow],
      // [1.1.0 V7] Esc stops the reply with the focus in the chat, and closes the panel with it in the panel.
      ["Esc", SHORTCUT_ESC.stopReply],
      ["Esc", SHORTCUT_ESC.closePanel],
    ],
  },
  { title: SHORTCUT_WORDS.groups.studio, rows: [["Enter", SHORTCUT_WORDS.studioCreate]] },
  {
    title: SHORTCUT_WORDS.groups.voice,
    rows: [
      ["Mod+Enter", SHORTCUT_WORDS.voiceClip],
      ["Esc", SHORTCUT_WORDS.talkEnd],
    ],
  },
  { title: STUDIO_VIEWER_KEYS.title, rows: STUDIO_VIEWER_KEYS.rows },
];

/** A shortcut's keys as key caps, joined by "+". Each "+" belongs to the cap after it, so a chord
 *  too long for its column (the stop hotkey is whatever the person set) breaks before a "+". */
function Keys(props: { keys: readonly string[] }) {
  return (
    <span className="inline-flex flex-wrap items-center gap-y-1">
      {props.keys.map((key, i) => (
        <span key={i} className="inline-flex items-center">
          {i > 0 && <span className="px-1 text-fg-muted">+</span>}
          <kbd className="raised rounded-md px-1.5 py-0.5 font-mono text-xs">{key}</kbd>
        </span>
      ))}
    </span>
  );
}

function Row(props: { keys: readonly string[] | null; what: string }) {
  return (
    <tr className="border-b border-border last:border-0">
      <td className="py-1.5 pr-4 align-top">
        {props.keys ? <Keys keys={props.keys} /> : <span className="text-xs text-fg-muted">not set</span>}
      </td>
      <td className="py-1.5 align-top">{props.what}</td>
    </tr>
  );
}

/** The keyboard shortcut sheet: the keys in groups, each under its heading. */
export function ShortcutsDialog(props: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const [hotkey, setHotkey] = useState<string | null>(null);
  const headings = useId();
  useEffect(() => {
    if (props.open && ipc.isTauri())
      void ipc
        .stopHotkeyStatus()
        .then((s) => setHotkey(s.registered ? s.accelerator : null))
        .catch(() => setHotkey(null));
  }, [props.open]);
  return (
    <Dialog.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        {/* The list is taller than a small window (Voice's row in 0.3.0, the groups in 0.5.0): it
            scrolls inside the dialog, so its title, Close and last rows can always be reached. */}
        <Dialog.Content className="fixed top-1/2 left-1/2 max-h-[92vh] w-[34rem] max-w-[92vw] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-2xl border border-border bg-surface p-5 shadow-pop">
          <div className="dialog-bar -mx-5 -mt-5 mb-4 flex items-center justify-between rounded-t-2xl px-5 py-3">
            <Dialog.Title className="text-title">Keyboard shortcuts</Dialog.Title>
            <Dialog.Close aria-label="Close" className={`-mr-1.5 rounded-lg p-1.5 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}>
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">Keyboard shortcuts in this app</Dialog.Description>
          <div className="space-y-4">
            {GROUPS.map((group, g) => (
              <section key={group.title}>
                <h3 id={`${headings}-${g}`} className="mb-1 text-sm font-semibold">
                  {group.title}
                </h3>
                {/* One width for the keys in every group, so what they do lines up down the sheet; it
                    holds the stop hotkey's default, Control+Alt+Backspace, on one line. */}
                <table aria-labelledby={`${headings}-${g}`} className="w-full table-fixed text-sm">
                  <colgroup>
                    <col className="w-56" />
                    <col />
                  </colgroup>
                  <tbody>
                    {group.rows.map(([spec, what], i) => (
                      <Row key={i} keys={shortcutKeys(spec, isMac)} what={what} />
                    ))}
                    {group.stopHotkey && (
                      <Row
                        keys={hotkey ? hotkey.split("+") : null}
                        what="Stop from anywhere, even when another app is in front (change it in Settings)"
                      />
                    )}
                  </tbody>
                </table>
              </section>
            ))}
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
