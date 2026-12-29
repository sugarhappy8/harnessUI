import { useEffect, useRef, useState } from "react";
import { ShieldAlert, ShieldQuestion } from "lucide-react";
import type { ApprovalDecision, ApprovalRequest, KeepAsking } from "../lib/types";
import { useApprovalMode, useChatMode } from "../lib/approvalMode";
import { toErrorInfo, useApp } from "../store/app";
import { useInputDelay } from "../lib/useInputDelay";
import { APPROVAL_CHOICES, CHAT_WORDS, CONFINE, LIBRARY_SOURCE_WORDS, SCHEDULES } from "../lib/words";
import { BOX, GHOST_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";

/**
 * Clicks and keys on a card are ignored for this long after it appears (13.3), and again
 * after the window comes back on screen (0.0.7).
 */
export const CARD_INPUT_DELAY_MS = 700;

const REASON_TEXT: Record<ApprovalRequest["reason"], string | null> = {
  normal: null,
  alwaysAsk: "This kind of action always asks, even if you allowed similar ones before.",
  recoveredFromText:
    "The model wrote this call as text instead of a real tool call, so it was recovered from its answer. Check it carefully.",
  untrustedContentThenOutbound:
    "This chat has read content from files, pages or tools in this turn, and this action sends data out. Make sure it is what you asked for.",
  // Completed below with the kind of action it is.
  stillAsksInAllowAll: "Allow all is on in this chat, but this kind of action always asks.",
  needsInternet: CONFINE.cardNote,
  scheduled: SCHEDULES.approvalReason,
};

/** Why an action asks although the chat is in Allow all, by its kind. */
export const KEEP_ASKING_TEXT: Record<KeepAsking, string> = {
  delete: "it deletes files or folders, or leaves a file empty",
  destroy: "it can throw away work or change the disk or the system",
  sensitive: "it writes to a sensitive place (a .git folder, start-up files, git or ssh settings, autostart)",
  publish: "it pays, sends or publishes something in your name",
  protectedApp: "it sends input to a terminal, system settings, a password manager or outside the application in front",
  markedDestructive: "its server marks this tool as destructive, or you set it to always ask",
  hidden: "what it will do cannot be checked",
};

/** [0.6.0 B9 / OD-9] Allow once is styled as the main accented button while keeping the input
 *  delay, no default focus, and Enter never approving; secondary answers use Studio's secondary
 *  button, and Deny uses the danger colour so the way out stays easy to find. */
const PRIMARY_ANSWER = `${PRIMARY_BUTTON} h-9 aria-disabled:opacity-50`;
const ANSWER = `${SECONDARY_BUTTON} h-9 aria-disabled:opacity-50`;

/** What the action will do, as plain text. Where every line is one of a change (added, taken away,
 *  kept), its first character says which, and a ground says it at a glance; the text is the same. */
function Preview(props: { text: string }) {
  const lines = props.text.split("\n");
  const change = lines.some((l) => /^[+-]/.test(l)) && lines.every((l) => l === "" || /^[+\- @]/.test(l));
  if (!change) return props.text;
  return lines.map((line, i) => (
    <span
      key={i}
      className={`-mx-2.5 block border-l-2 px-2 ${
        line.startsWith("+") ? "border-success bg-success/10" : line.startsWith("-") ? "border-danger bg-danger/10" : "border-transparent"
      }`}
    >
      {i < lines.length - 1 ? `${line}\n` : line}
    </span>
  ));
}

/** Why a card shows although the chat is in Allow all and the action is not one that always asks. */
export const ALLOW_ALL_AFTER_UNTRUSTED =
  "Allow all is on in this chat, but the model has read content from files, pages or tools in this turn, and this action can send data out or cannot be fully checked. Make sure it is what you asked for.";

function reasonText(request: ApprovalRequest, allowAll: boolean): string | null {
  if (request.reason === "stillAsksInAllowAll" && request.keepAsking) {
    return `Allow all is on in this chat, but this still asks: ${KEEP_ASKING_TEXT[request.keepAsking]}.`;
  }
  if (request.reason === "untrustedContentThenOutbound" && allowAll) return ALLOW_ALL_AFTER_UNTRUSTED;
  return REASON_TEXT[request.reason];
}

/**
 * An approval card. Every string on it comes from the model or a server, so it is shown
 * as plain text (already escaped by the backend: control, bidi and zero-width characters
 * are visible). Allow never has default focus or an Enter binding, and input is ignored
 * for a short time after the card appears.
 *
 * [0.0.7] The window may have been minimised while computer use acted, and the app brings
 * it back for the card, in front of the window the user was clicking in. So the delay
 * starts again each time the app brings the window back, and whenever the page becomes
 * visible again (`useInputDelay`).
 */
export function ApprovalCard(props: {
  request: ApprovalRequest;
  onDecide: (decision: ApprovalDecision, note: string | null) => void;
  cloudHost?: string | null;
}) {
  const { request } = props;
  const { armed, armedRef } = useInputDelay(CARD_INPUT_DELAY_MS);
  const [note, setNote] = useState("");
  const [showNote, setShowNote] = useState(false);
  // A card should not appear in Full access at all; if one does, it reads as in Allow all.
  const allowAll = useChatMode(request.chatId) !== "ask";
  const denyRef = useRef<HTMLButtonElement>(null);
  // [WW2 R2-19] Add a note goes away as the note's box shows: the box takes the focus.
  const noteRef = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (showNote) noteRef.current?.focus();
  }, [showNote]);
  /** Gives the answer, then the message box takes the keyboard's place: the card goes away. */
  const answer = (d: ApprovalDecision, note: string | null) => {
    props.onDecide(d, note);
    window.dispatchEvent(new Event("app:focus-input"));
  };

  const reason = reasonText(request, allowAll);
  const needsInternet = request.reason === "needsInternet";
  const always = request.card === "onceOnly" || needsInternet;
  const decide = (d: ApprovalDecision) => {
    if (!armedRef.current) return;
    answer(d, d === "deny" && note.trim() ? note.trim() : null);
  };
  // "Allow all in this chat": the chat is switched first, and only then is this card
  // approved. If the switch is refused, nothing is approved.
  const allowAllInChat = () => {
    void useApprovalMode
      .getState()
      .setMode(request.chatId, "allowAll")
      .then(() => answer("allowOnce", null))
      .catch((e) => useApp.getState().showError(toErrorInfo(e)));
  };

  return (
    <>
    <div
      role="alertdialog"
      aria-labelledby={`approval-${request.id}-title`}
      aria-describedby={`approval-${request.id}-preview`}
      className="enter slab-lit rounded-2xl p-4 text-sm"
      onKeyDown={(e) => {
        // Enter must never approve.
        if (e.key === "Enter" && (e.target as HTMLElement).tagName !== "TEXTAREA") e.preventDefault();
      }}
    >
      <div className="flex items-start gap-3">
        {/* In the warning colour: the reply waits for this answer. */}
        <span className="ring-once relative grid size-9 shrink-0 place-items-center rounded-xl bg-warning/10 text-warning">
          {always ? <ShieldAlert size={18} aria-hidden /> : <ShieldQuestion size={18} aria-hidden />}
        </span>
        <div className="min-w-0 flex-1">
          <p id={`approval-${request.id}-title`} className="text-section break-words">
            {request.summary}
          </p>
          <p className="text-meta">
            {request.tool} · {request.server}
            {request.reason === "recoveredFromText" && " · recovered from text"}
          </p>
          {reason && <p className="mt-1.5">{reason}</p>}
          {request.server === "library" && props.cloudHost && (
            <p className="mt-1.5 text-warning">{LIBRARY_SOURCE_WORDS.cloudLine}</p>
          )}
        </div>
      </div>
      {/* [WW2 R2-21] It scrolls when long: the keyboard can reach it and scroll it. */}
      <pre
        id={`approval-${request.id}-preview`}
        role="region"
        aria-label={CHAT_WORDS.action}
        tabIndex={0}
        className={`mt-3 max-h-64 overflow-auto rounded-lg border border-border bg-bg-subtle p-2.5 font-mono text-xs whitespace-pre-wrap break-all ${FOCUS_RING}`}
      >
        <Preview text={request.preview} />
      </pre>
      {showNote && (
        <label className="mt-3 block text-meta">
          {CHAT_WORDS.approvalNote}
          <textarea
            ref={noteRef}
            value={note}
            onChange={(e) => setNote(e.target.value)}
            rows={2}
            className={`mt-1 block w-full resize-y text-fg ${BOX}`}
          />
        </label>
      )}
      <div className="mt-4 flex flex-wrap items-start gap-x-2.5 gap-y-2.5">
        <button
          type="button"
          onClick={() => decide("allowOnce")}
          aria-disabled={!armed}
          className={PRIMARY_ANSWER}
        >
          {needsInternet ? CONFINE.allowNoInternet : request.server === "media" ? "Make it" : "Allow once"}
        </button>
        {needsInternet && (
          <button
            type="button"
            onClick={() => decide("allowInternetOnce")}
            aria-disabled={!armed}
            className={ANSWER}
          >
            {CONFINE.allowWithInternet}
          </button>
        )}
        {/* [0.4.0 A2] Each answer that lasts for the chat says what it covers under its button (not
            inside it: the button's name stays its label). */}
        {!always && (
          <div className="flex min-w-0 grow basis-52 flex-col items-start gap-1.5">
            <button
              type="button"
              onClick={() => decide("allowForChat")}
              aria-disabled={!armed}
              aria-describedby={`approval-${request.id}-tool-help`}
              className={ANSWER}
            >
              {APPROVAL_CHOICES.tool.label}
            </button>
            <p id={`approval-${request.id}-tool-help`} className="text-meta">
              {APPROVAL_CHOICES.tool.help}
            </p>
          </div>
        )}
        {!always && !allowAll && (
          <div className="flex min-w-0 grow basis-52 flex-col items-start gap-1.5">
            <button
              type="button"
              onClick={() => armedRef.current && allowAllInChat()}
              aria-disabled={!armed}
              aria-describedby={`approval-${request.id}-everything-help`}
              className={ANSWER}
            >
              {APPROVAL_CHOICES.everything.label}
            </button>
            <p id={`approval-${request.id}-everything-help`} className="text-meta">
              {APPROVAL_CHOICES.everything.help}
            </p>
          </div>
        )}
        <button
          ref={denyRef}
          type="button"
          onClick={() => decide("deny")}
          aria-disabled={!armed}
          className={`${ANSWER} font-medium text-danger hover:border-danger/60`}
        >
          {request.server === "media" ? "Don't" : "Deny"}
        </button>
        {!showNote && (
          <button type="button" className={`${GHOST_BUTTON} ml-auto h-9`} onClick={() => setShowNote(true)}>
            Add a note
          </button>
        )}
      </div>
    </div>
    </>
  );
}
