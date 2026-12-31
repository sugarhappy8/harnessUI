import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { AudioLines, Boxes, Download, Mic, Play, type LucideIcon } from "lucide-react";
import { useApprovalMode, type ApprovalModeName } from "../../lib/approvalMode";
import type { MessageDto } from "../../lib/types";
import { DICTATE, TALK } from "../../lib/words";
import { toErrorInfo, useApp } from "../../store/app";
import { useDictate } from "../../store/dictate";
import { useDownloads } from "../../store/downloads";
import { useTalk, type TalkNeed, type TalkNeedKind, type TalkPause, type TalkPauseFix, type TalkPhase } from "../../store/talk";
import { useVoice } from "../../store/voice";
import { MODE_LOOK } from "../AllowAllButton";
import { ListMotion } from "../light/ListMotion";
import { Progress } from "../light/Progress";
import { DictateLine } from "../MicButton";
import { progressWords } from "../studio/DownloadState";
import { COMPOSER_CHIP } from "../studio/styles";
import { shownDownload } from "../voice/SuggestedModels";
import { markTalkTipSeen, readTalkTipSeen, TALK_TIP_KEY } from "../../lib/talkTip";
import { lastExchange } from "./caption";
import { TalkCircle } from "./TalkCircle";

export { TALK_TIP_KEY };

// The talk panel (0.4.1 T5, design section 2): what the chat box shows while Talk is on, inside
// the box's own frame. The circle, the one line saying what is happening, and End; Esc ends too.
// Before it starts, while something is missing, the list of what Talk needs, each with the
// button that gets it.
//
// A screen reader is told politely what it needs to know (listening, waiting for a card, paused
// and why, what Talk needs), in one live region kept for the panel's whole life. The short-lived
// phases ("Hearing you", "Turning your speech into text") are shown but not said: they come and
// go with each word, and a voice saying them would be heard by the open microphone.
//
// [0.5.0 A10] Talk sends what it hears without a check, so in a chat set to Allow all or Full access
// what is heard can run commands with no question. While the chat is in either, the panel says so
// in a line of its own, in the mode's colour, with a button that puts the chat back in Ask first;
// the first Listening says the line aloud once. The line under the box, where the mode shows, is
// Talk's hint while Talk is on, so the panel has to carry it. Talk started on the first screen has
// no chat until its first send makes one, in the mode every chat starts in: the line shows that
// mode, without the button (there is no chat to put back in Ask first yet).

/** The panel's buttons: the chat box's own chip (as its *Don't send*). */
const BUTTON = `${COMPOSER_CHIP} px-3 font-medium`;
/** End's width. */
const END_ROOM = "w-[4.5rem]";
/** [0.5.0 A8.3] How long the first-time headphones tip stays if no sound is heard first. */
export const TALK_TIP_MS = 8_000;
const EMPTY_MESSAGES: readonly MessageDto[] = [];

function loadChatModel(): void {
  const modelRef = useApp.getState().detail?.chat.modelRef;
  if (modelRef) void useApp.getState().pickModel(modelRef);
}

function chooseChatModel(): void {
  window.dispatchEvent(new Event("app:choose-model"));
}

/** What the chat model's need offers, as the chat box's reason it cannot send says: choose one
 *  (none chosen, or one this version cannot open), load the chosen one (unloaded, another model
 *  loaded), choose or load (its load failed); `null`: nothing to press, it comes by itself (the
 *  model loading, a reply in another chat). */
export type ChatFix = "choose" | "load" | "chooseOrLoad" | null;

/** Esc belongs to a dialog, menu or list that has the keyboard. */
function keyIsElsewhere(): boolean {
  const active = document.activeElement;
  return active instanceof Element && active.closest('[role="dialog"],[role="alertdialog"],[role="menu"],[role="listbox"]') !== null;
}

/** The phases a screen reader is told about (the others keep what it was told last). */
function announced(phase: TalkPhase): boolean {
  return phase === "listening" || phase === "waiting" || phase === "paused" || phase === "needs";
}

/** The hint under the box while Talk is on: Esc, and what a tap on the circle does now; not
 *  when the line says it already (after 60 s of quiet, a reply still being written, the speech
 *  engine too slow: those lines end in "tap the circle"). */
export function talkHint(phase: TalkPhase, pausedBy: TalkPause | null): string {
  if (phase === "speaking" || phase === "thinking") return TALK.hintInterrupt;
  if (phase === "paused" && pausedBy === "failure") return TALK.hintAgain;
  return TALK.hint;
}

/** [0.5.0 A10] The line for a chat that asks less than Ask first; `null` in Ask first. */
function modeWarning(mode: ApprovalModeName): string | null {
  if (mode === "fullAccess") return TALK.fullAccessWarning;
  if (mode === "allowAll") return TALK.allowAllWarning;
  return null;
}

/** What a screen reader has been told by the panel's one live region. */
interface Told {
  /** The line it was told last. */
  line: string;
  /** The warning that went with that line, if one did. */
  warning: string | null;
  /** The warning it was last told, until none applies: a warning is told once, with the first
   *  Listening it is on screen for, and again only if it comes back or turns into the other one. */
  warned: string | null;
}

/** What the live region says now: the line (prefixed with "Paused." when paused, B5.1), only in
 *  the phases a screen reader is told about (the others keep what it was told last), and the
 *  mode's warning with the first Listening that has one (A10), then not again. When the chat is
 *  back in Ask first, nothing of the warning is left to be read. Returns `was` itself when nothing
 *  changes. */
function toldNow(was: Told, phase: TalkPhase, line: string, warning: string | null): Told {
  // No warning applies: none is left in what was said, and one that comes back is said again.
  const base = warning === null && (was.warning !== null || was.warned !== null) ? { ...was, warning: null, warned: null } : was;
  if (!announced(phase)) return base;
  const spoken = phase === "paused" ? `${TALK.pausedTitle}. ${line}` : line;
  const withWarning = phase === "listening" && warning !== null && warning !== base.warned;
  if (spoken === base.line && !withWarning) return base;
  return { line: spoken, warning: withWarning ? warning : null, warned: withWarning ? warning : base.warned };
}

/** Panels shown now (StrictMode mounts one twice): the last one gone ends Talk. */
let shown = 0;

export function TalkPanel(props: { chatFix?: ChatFix }) {
  const phase = useTalk((s) => s.phase);
  const line = useTalk((s) => s.line);
  const liveWords = useTalk((s) => s.liveWords);
  const notice = useTalk((s) => s.notice);
  const needs = useTalk((s) => s.needs);
  const pauseFix = useTalk((s) => s.pauseFix);
  const chatId = useTalk((s) => s.chatId);
  const messages = useApp((s) => s.detail?.messages ?? EMPTY_MESSAGES);
  const generation = useApp((s) => s.generation);
  // [0.5.0 A10] The chat's mode as the window knows it, read exactly as the hint under the box
  // (`ApprovalHint`) reads it, so the two never disagree: the mode every chat starts in stands for a
  // chat whose own was not read yet, and for the chat Talk's first send is about to make (`chatId`
  // is null until then), which starts in it.
  const mode = useApprovalMode((s) => (chatId === null ? s.defaultMode : (s.modes[chatId] ?? s.defaultMode)));
  const warning = modeWarning(mode);
  const panel = useRef<HTMLDivElement>(null);
  const needList = useRef<HTMLUListElement>(null);
  // What the screen reader was told last: changed only in the phases it is told about, and with the
  // mode's warning once (A10).
  const [told, setTold] = useState(() => toldNow({ line: "", warning: null, warned: null }, phase, line, warning));
  const toldAfter = toldNow(told, phase, line, warning);
  if (toldAfter !== told) setTold(toldAfter);
  const said = toldAfter.warning === null ? toldAfter.line : `${toldAfter.line} ${toldAfter.warning}`;

  // [0.5.0 A8.3] First-time headphones tip: shown on the first Listening on this computer, cleared
  // on the first sound (leaving Listening) or after 8 seconds.
  const [tip, setTip] = useState<"pending" | "shown" | "done">(() => (readTalkTipSeen() ? "done" : "pending"));
  if (tip === "pending" && phase === "listening") setTip("shown");
  if (tip === "shown" && phase !== "listening") setTip("done");
  useEffect(() => {
    if (tip !== "shown") return;
    markTalkTipSeen();
    const timer = setTimeout(() => setTip("done"), TALK_TIP_MS);
    return () => clearTimeout(timer);
  }, [tip]);

  // Esc ends Talk when nothing else took it: on the document, after the focused control's own
  // handler (one that takes Esc marks it taken), before the window's Esc (which would stop the
  // reply: a reply on its way finishes on screen when Talk ends), which this marks taken too.
  // [1.1.0 V7] Not the repeats of an Esc still held, which closed something else.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.repeat || e.defaultPrevented || e.isComposing || keyIsElsewhere()) return;
      e.preventDefault();
      useTalk.getState().end();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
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
    const at = panel.current;
    const target = inNeeds
      ? (at?.querySelector<HTMLElement>("[data-need] button") ?? at?.querySelector<HTMLElement>("[data-need-line]"))
      : at?.querySelector<HTMLElement>("[data-talk-circle]");
    target?.focus();
  }, [inNeeds]);

  const end = (
    <button type="button" onClick={() => useTalk.getState().end()} className={`${BUTTON} ${END_ROOM} justify-center`}>
      {TALK.end}
    </button>
  );
  const paused = phase === "paused";
  const caption = !inNeeds && !paused ? lastExchange(messages, generation, chatId) : { said: null, reply: null };

  // [0.5.0 B5.2] End sits centred below the line in every non-needs phase, and beside the line in
  // the needs list.
  return (
    <div ref={panel} data-talk-panel role="group" aria-label={TALK.panel} className="relative flex min-h-[9rem] flex-col">
      <p data-talk-said aria-live="polite" className="sr-only">
        {said}
      </p>
      {inNeeds ? (
        <div className="flex flex-col gap-2.5 px-1 pt-0.5">
          <div className="flex items-center gap-3">
            <p data-talk-line className="min-w-0 flex-1 px-0.5 text-[0.9375rem] font-medium text-fg">
              {line}
            </p>
            {end}
          </div>
          <ul ref={needList} className="relative flex flex-col gap-1.5">
            <ListMotion list={needList} items={needs.map((n) => n.need)} />
            {needs.map((n) => (
              <NeedRow key={n.need} need={n} chatFix={props.chatFix === undefined ? "choose" : props.chatFix} />
            ))}
          </ul>
        </div>
      ) : (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 pt-2.5">
          <TalkCircle />
          <div className="flex max-w-full flex-col items-center gap-1 px-2">
            {paused && (
              <h3 data-talk-paused-title className="text-base font-semibold text-fg">
                {TALK.pausedTitle}
              </h3>
            )}
            {/* The notice (A8.1) takes the line's place on screen only; the live region above is not changed. */}
            <p data-talk-line className="max-w-full text-center text-[0.9375rem] leading-snug text-balance break-words text-fg">
              {notice ?? line}
            </p>
            {liveWords.length > 0 && (phase === "hearing" || phase === "turning") && (
              <p
                data-talk-live-words
                aria-label={TALK.liveWordsLabel}
                className="max-w-full text-center text-sm leading-snug text-balance break-words text-fg-muted"
              >
                {liveWords}
              </p>
            )}
            {tip === "shown" && (
              <p data-talk-tip className="max-w-full text-center text-xs text-fg-muted">
                {TALK.headphonesTip}
              </p>
            )}
            {(caption.said !== null || caption.reply !== null) && (
              <div
                data-talk-caption
                className="hidden max-w-full flex-col items-center gap-0.5 text-center text-xs text-fg-muted [@media(max-height:599px)]:flex"
              >
                {caption.said !== null && (
                  <p data-talk-caption-said className="max-w-full truncate">
                    {caption.said}
                  </p>
                )}
                {caption.reply !== null && (
                  <p data-talk-caption-reply className="max-w-full truncate">
                    {caption.reply}
                  </p>
                )}
              </div>
            )}
          </div>
          {paused && pauseFix !== null && <PauseFixButton fix={pauseFix} />}
          <div data-talk-end-row className="flex justify-center">
            {end}
          </div>
        </div>
      )}
      {warning !== null && <ModeWarning chatId={chatId} mode={mode} warning={warning} />}
    </div>
  );
}

/** [0.5.0 B5.1] The one step offered when Talk pauses after a failure: load the chat's model,
 *  choose a model, or restart Talk. */
function PauseFixButton(props: { fix: Exclude<TalkPauseFix, null> }) {
  if (props.fix === "load") {
    return (
      <button type="button" onClick={loadChatModel} className={BUTTON}>
        {TALK.loadModel}
      </button>
    );
  }
  if (props.fix === "choose") {
    return (
      <button type="button" onClick={chooseChatModel} className={BUTTON}>
        {TALK.chooseModel}
      </button>
    );
  }
  return (
    <button type="button" onClick={() => void useTalk.getState().start()} className={BUTTON}>
      {TALK.tryAgain}
    </button>
  );
}

/** [0.5.0 A10] While the chat is in Allow all or Full access: what that means for what Talk hears,
 *  in the colour the header gives the mode, and the button that puts the chat back in Ask first
 *  (the line goes away with it). With no chat yet (`chatId` null: Talk's first send makes it) the
 *  line shows the mode every chat starts in, and there is no button. */
function ModeWarning(props: { chatId: number | null; mode: ApprovalModeName; warning: string }) {
  return (
    <div className="mt-3 flex flex-wrap items-center justify-center gap-x-3 gap-y-2 px-1">
      <p data-talk-mode-warning className={`min-w-0 text-center text-sm leading-snug text-balance ${MODE_LOOK[props.mode].text}`}>
        {props.warning}
      </p>
      {props.chatId !== null && <AskFirstButton chatId={props.chatId} />}
    </div>
  );
}

/** The button that puts the chat back in Ask first. The app refusing is shown as the header's menu
 *  shows it. Its own part, so the keyboard's way home (`useKeepFocusHome`) lives as long as it does,
 *  also when it comes after the line (the chat Talk's first send made). */
function AskFirstButton(props: { chatId: number }) {
  const keep = useKeepFocusHome();
  return (
    <button
      ref={keep}
      type="button"
      onClick={() => {
        void useApprovalMode
          .getState()
          .setMode(props.chatId, "ask")
          .catch((e: unknown) => useApp.getState().showError(toErrorInfo(e)));
      }}
      className={BUTTON}
    >
      {TALK.askFirstHere}
    </button>
  );
}

/** The warning's button holds the keyboard when it is pressed, and goes away with the warning: the
 *  keyboard goes to the circle (in the list of needs, to its first button or line), never to the
 *  page. Not when it is somewhere else by then. */
function useKeepFocusHome() {
  const ref = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    return () => {
      // Still in the page here, and still holding the keyboard if it had it.
      if (!el || document.activeElement !== el) return;
      const panel = el.closest<HTMLElement>("[data-talk-panel]");
      queueMicrotask(() => {
        const active = document.activeElement;
        if (!panel || (active && active !== document.body && active !== el)) return;
        const home =
          panel.querySelector<HTMLElement>("[data-talk-circle]") ??
          panel.querySelector<HTMLElement>("[data-need] button") ??
          panel.querySelector<HTMLElement>("[data-need-line]");
        home?.focus();
      });
    };
  }, []);
  return ref;
}

const NEED_ICON: Record<TalkNeedKind, LucideIcon> = { speech: Mic, voice: AudioLines, chat: Boxes };

/** One thing Talk needs: its line, and the button that gets it (or how its download goes). */
function NeedRow(props: { need: TalkNeed; chatFix: ChatFix }) {
  const { need } = props;
  const Icon = NEED_ICON[need.need];
  return (
    <li
      data-need={need.need}
      data-item={need.need}
      className="niche flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-xl px-3 py-2"
    >
      <Icon size={16} aria-hidden className="shrink-0 text-fg-muted" />
      {/* Where the keyboard goes when this need's button goes away (its download started). */}
      <span data-need-line tabIndex={-1} className="min-w-0 flex-1 rounded-md text-sm text-fg outline-none">
        {need.line}
      </span>
      {need.need === "speech" ? (
        <SpeechNeed need={need} />
      ) : need.need === "voice" ? (
        <VoiceNeed need={need} />
      ) : (
        <ChatNeed fix={props.chatFix} />
      )}
    </li>
  );
}

/** Moves the keyboard on when a need's button holding it goes away: to the next need's button,
 *  else to this need's line, so it never falls to the page. */
function useKeepFocus() {
  const ref = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    return () => {
      // Still in the page here, and still holding the keyboard if it had it.
      if (!el || document.activeElement !== el) return;
      const row = el.closest<HTMLElement>("[data-need]");
      const panel = el.closest<HTMLElement>("[data-talk-panel]");
      const need = row?.dataset.need;
      queueMicrotask(() => {
        const active = document.activeElement;
        if (!panel || (active && active !== document.body && active !== el)) return;
        const rows = [...panel.querySelectorAll<HTMLElement>("[data-need]")];
        const at = rows.findIndex((r) => r.dataset.need === need);
        const next = rows
          .slice(at + 1)
          .map((r) => r.querySelector<HTMLButtonElement>("button"))
          .find((b) => b !== null);
        const target = next ?? rows[at]?.querySelector<HTMLElement>("[data-need-line]") ?? panel.querySelector<HTMLElement>("button");
        target?.focus();
      });
    };
  }, []);
  return ref;
}

/** `again`: what it says for a download that stopped (*Resume*, *Try again*), which it goes on with. */
function GetButton(props: { need: TalkNeed; again?: string }) {
  const ref = useKeepFocus();
  const word = props.again ?? TALK.download;
  const Icon = props.again === undefined ? Download : Play;
  return (
    <button
      ref={ref}
      type="button"
      aria-label={`${word}: ${props.need.line}`}
      onClick={() => void useTalk.getState().getNeed(props.need.need)}
      className={BUTTON}
    >
      <Icon size={14} aria-hidden />
      {word}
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

/** A voice model: Download, then how far its download got, with *Resume* or *Try again* (and why)
 *  when it paused or failed. With none to suggest, Voice's Get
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
  const again = download.status === "paused" ? DICTATE.resume : download.status === "error" ? DICTATE.tryAgain : null;
  return (
    <div className="flex basis-full flex-wrap items-center gap-2.5 pl-7 text-xs text-fg-muted">
      <Progress
        value={pct / 100}
        label={props.need.line}
        state={download.status === "paused" ? "paused" : download.status === "error" ? "failed" : "going"}
        className="w-28! shrink-0"
      />
      <span className="min-w-0 tabular-nums">{progressWords(download)}</span>
      {again !== null && <GetButton key={again} need={props.need} again={again} />}
      {download.error && (
        <p className="basis-full text-danger">
          {download.error.message} {download.error.nextStep}
        </p>
      )}
    </div>
  );
}

/** The chat model: the chat's model picker (in the header above) opens, or the chat's own model
 *  loads, as the header's Load does; nothing while it comes by itself. */
function ChatNeed(props: { fix: ChatFix }) {
  if (props.fix === null) return null;
  if (props.fix === "load") {
    return (
      <button type="button" onClick={loadChatModel} className={BUTTON}>
        {TALK.load}
      </button>
    );
  }
  return (
    <button type="button" onClick={chooseChatModel} className={BUTTON}>
      {props.fix === "chooseOrLoad" ? TALK.chooseOrLoad : TALK.chooseModel}
    </button>
  );
}
