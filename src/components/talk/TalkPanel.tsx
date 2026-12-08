import { useEffect, useRef } from "react";
import { AudioLines, Boxes, Download, Mic, type LucideIcon } from "lucide-react";
import { TALK } from "../../lib/words";
import { useDictate } from "../../store/dictate";
import { useDownloads } from "../../store/downloads";
import { useTalk, type TalkNeed, type TalkNeedKind, type TalkPhase } from "../../store/talk";
import { useVoice } from "../../store/voice";
import { DictateLine } from "../MicButton";
import { progressWords } from "../studio/DownloadState";
import { COMPOSER_CHIP } from "../studio/styles";
import { shownDownload } from "../voice/SuggestedModels";
import { TalkCircle } from "./TalkCircle";

// The talk panel (0.4.1 T5, design section 2): what the chat box shows while Talk is on, inside
// the box's own frame. The circle, the one line saying what is happening (said politely to a
// screen reader), and End; Esc ends too. Before it starts, while something is missing, the list of
// what Talk needs, each with the button that gets it.

/** The panel's buttons: the chat box's own chip (as its *Don't send*). */
const BUTTON = `${COMPOSER_CHIP} px-3 font-medium`;
/** End's width. */
const END_ROOM = "w-[4.5rem]";

/** Esc belongs to whatever else has the keyboard: a dialog, a menu, a list it opened. */
function keyIsElsewhere(): boolean {
  const active = document.activeElement;
  return active instanceof Element && active.closest('[role="dialog"],[role="alertdialog"],[role="menu"],[role="listbox"]') !== null;
}

/** The hint under the box while Talk is on: Esc, and what a tap on the circle does now (not
 *  when the line says it already: the idle pause's). */
export function talkHint(phase: TalkPhase, line: string): string {
  if (phase === "speaking" || phase === "thinking") return TALK.hintInterrupt;
  if (phase === "paused" && line !== TALK.paused && line !== TALK.pausedIdle) return TALK.hintAgain;
  return TALK.hint;
}

/** Panels shown now (StrictMode mounts one twice): the last one gone ends Talk. */
let shown = 0;

export function TalkPanel() {
  const phase = useTalk((s) => s.phase);
  const line = useTalk((s) => s.line);
  const needs = useTalk((s) => s.needs);
  const panel = useRef<HTMLDivElement>(null);

  // Esc ends Talk, before the window's own Esc (which would stop the reply: a reply on its way
  // finishes on screen when Talk ends), so the key is taken here.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing || keyIsElsewhere()) return;
      e.preventDefault();
      useTalk.getState().end();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  // The panel gone while Talk is on (the chat box went away): Talk ends with it.
  useEffect(() => {
    shown += 1;
    return () => {
      shown -= 1;
      queueMicrotask(() => {
        if (shown === 0 && useTalk.getState().phase !== "off") useTalk.getState().end();
      });
    };
  }, []);

  // The pressed Talk button is gone (and the circle, when the list of needs takes its place, and
  // back): the keyboard goes to the circle, or to the first need's button. Not when it is
  // somewhere else on the page.
  const inNeeds = phase === "needs";
  useEffect(() => {
    const active = document.activeElement;
    const ours = !active || active === document.body || panel.current?.contains(active) || active.closest("[hidden]") !== null;
    if (!ours) return;
    panel.current?.querySelector<HTMLButtonElement>(inNeeds ? "[data-need] button" : "[data-talk-circle]")?.focus();
  }, [inNeeds]);

  const end = (
    <button type="button" onClick={() => useTalk.getState().end()} className={`${BUTTON} ${END_ROOM} justify-center`}>
      {TALK.end}
    </button>
  );
  const failed = phase === "paused" && line !== TALK.paused && line !== TALK.pausedIdle;

  // End sits at the panel's top right in every phase, so the circle stays in the middle and the
  // line has the whole width under it.
  return (
    <div ref={panel} data-talk-panel role="group" aria-label={TALK.panel} className="relative flex min-h-[9rem] flex-col">
      {inNeeds ? (
        <div className="flex flex-col gap-2.5 px-1 pt-0.5">
          <div className="flex items-center gap-3">
            <p data-talk-line aria-live="polite" className="min-w-0 flex-1 px-0.5 text-[15px] font-medium text-fg">
              {line}
            </p>
            {end}
          </div>
          <ul className="flex flex-col gap-1.5">
            {needs.map((n) => (
              <NeedRow key={n.need} need={n} />
            ))}
          </ul>
        </div>
      ) : (
        <>
          <div className="flex flex-1 flex-col items-center justify-center gap-4 pt-2.5">
            <TalkCircle />
            <p
              data-talk-line
              aria-live="polite"
              className={`max-w-full px-2 text-center text-[15px] leading-snug text-balance break-words ${failed ? "text-danger" : "text-fg"}`}
            >
              {line}
            </p>
          </div>
          <div className="absolute top-0 right-0">{end}</div>
        </>
      )}
    </div>
  );
}

const NEED_ICON: Record<TalkNeedKind, LucideIcon> = { speech: Mic, voice: AudioLines, chat: Boxes };

/** One thing Talk needs: its line, and the button that gets it (or how its download goes). */
function NeedRow(props: { need: TalkNeed }) {
  const { need } = props;
  const Icon = NEED_ICON[need.need];
  return (
    <li
      data-need={need.need}
      className="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-xl border border-border bg-bg-subtle px-3 py-2"
    >
      <Icon size={16} aria-hidden className="shrink-0 text-fg-muted" />
      <span className="min-w-0 flex-1 text-sm text-fg">{need.line}</span>
      {need.need === "speech" ? <SpeechNeed need={need} /> : need.need === "voice" ? <VoiceNeed need={need} /> : <ChatNeed />}
    </li>
  );
}

function GetButton(props: { need: TalkNeed }) {
  return (
    <button
      type="button"
      aria-label={`${TALK.download}: ${props.need.line}`}
      onClick={() => void useTalk.getState().getNeed(props.need.need)}
      className={BUTTON}
    >
      <Download size={14} aria-hidden />
      {TALK.download}
    </button>
  );
}

/** The speech model: Download, then its download in the chat box's own line (with *Resume* or
 *  *Try again* there when it pauses or fails). */
function SpeechNeed(props: { need: TalkNeed }) {
  // The line already follows the download, or offers its own button.
  const inLine = useDictate((s) => s.notice?.where === "chat" && s.notice.kind !== "info" && s.notice.kind !== "error");
  return (
    <>
      {props.need.catalogId !== null && !inLine && <GetButton need={props.need} />}
      <div className="basis-full pl-7 text-xs empty:hidden">
        <DictateLine where="chat" />
      </div>
    </>
  );
}

/** A voice model: Download, then how far its download got. With none to suggest, Voice's Get
 *  models (opening Voice ends Talk, as leaving the chat does). */
function VoiceNeed(props: { need: TalkNeed }) {
  const { catalogId } = props.need;
  const done = useVoice((s) => s.doneDownloads);
  const model = useVoice((s) => s.models?.suggested.find((m) => m.catalogId === catalogId) ?? null);
  const download = useDownloads((s) => (model ? shownDownload(s.groups, done, model) : null));
  if (catalogId === null) {
    return (
      <button
        type="button"
        onClick={() => window.dispatchEvent(new CustomEvent("app:open-voice", { detail: "models" }))}
        className={BUTTON}
      >
        {TALK.openVoice}
      </button>
    );
  }
  if (download === null) return <GetButton need={props.need} />;
  const pct = download.bytesTotal > 0 ? Math.min(100, (download.bytesDone / download.bytesTotal) * 100) : 0;
  return (
    <div className="flex basis-full items-center gap-2.5 pl-7 text-xs text-fg-muted">
      <div
        role="progressbar"
        aria-label={props.need.line}
        aria-valuenow={Math.round(pct)}
        aria-valuemin={0}
        aria-valuemax={100}
        className="h-1.5 w-28 shrink-0 overflow-hidden rounded-full bg-bg-muted"
      >
        <div className="h-full rounded-full bg-accent transition-[width] duration-300 ease-out" style={{ width: `${pct}%` }} />
      </div>
      <span className="min-w-0 tabular-nums">{progressWords(download)}</span>
    </div>
  );
}

/** The chat model: the chat's model picker opens (in the header above). */
function ChatNeed() {
  return (
    <button type="button" onClick={() => window.dispatchEvent(new Event("app:choose-model"))} className={BUTTON}>
      {TALK.chooseModel}
    </button>
  );
}
