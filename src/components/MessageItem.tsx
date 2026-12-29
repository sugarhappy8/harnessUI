import { memo, useEffect, useRef, useState, type ReactNode } from "react";
import { AtSign, ChevronLeft, ChevronRight, FileText, Gauge, GitBranch, Palette, Pencil, RotateCcw, Scale, X } from "lucide-react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { ImageInput, MessageDto } from "../lib/types";
import { CHAT_WORDS, COMPARE_ANSWERS, STUDIO_CHAT_LINK, THINKING_HEADER, TOOL_CARD, VOICE_POLISH } from "../lib/words";
import { applyReadAloudHighlight, findSentenceRange } from "../lib/speechHighlight";
import { toErrorInfo } from "../store/app";
import { openVoice, readState, useReadAloud } from "../store/readAloud";
import { useStudio } from "../store/studio";
import { Markdown } from "./Markdown";
import { useCitations } from "./sources/useCitations";
import { ErrorBanner } from "./ErrorBanner";
import { MEMORY_ERRORS } from "./MemoryErrorActions";
import { getAttachment, isTauri } from "../lib/ipc";
import { INPUT_DELAY_MS } from "../lib/useInputDelay";
import { PinMessageButton } from "./context/PinMessageButton";
import { ReadAloudButton, ReadAloudNote, SaveAsClipButton } from "./ReadAloudButton";
import { BOX, ICON_BUTTON, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./studio/styles";
import { FOCUS_RING } from "./ui/styles";
import { ATTACHMENT_CHIP, CHIP_REMOVE, PICTURE_REMOVE } from "./chatStyles";
import { Tip } from "./ui/Tip";
import { CopyMark, useCopied } from "./light/Copied";
import { SoundBars } from "./light/Marks";
import { Skeleton } from "./light/Skeleton";

// How a message is drawn (0.3.0 Task C2), on the section's grey page with Studio's look. The
// person's message is a bubble at the right, at most 80% of the column, with its pictures, files
// and mentions above it and its small buttons beside it, where they take no room of their own
// between the message and the reply; its edit box is a card with Studio's field and buttons. A
// reply is plain text at the chat's size, unframed, with its small buttons under it; the line
// that says who wrote it is drawn by the chat (ChatView.tsx), once for a reply of several steps.

/** A message's small buttons, in sight. */
const ACTIONS_SHOWN = "flex items-center gap-0.5";

/** A message's small buttons, out of the way until wanted. See-through, never `display: none`,
 *  which takes a button out of the tab order: they show while the pointer is over the message or
 *  focus is anywhere in it (the message is the `group`), so the keyboard reaches them. Where
 *  nothing can hover (a touch screen) they are always shown. What is not an action (the versions
 *  and their count, Stopped, the speed) is outside this box and always in sight. */
const ACTIONS = `${ACTIONS_SHOWN} opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 [@media(hover:none)]:opacity-100`;

/** One of a message's small buttons. Off (the first or last version, a reply being written), it
 *  does not answer the pointer and [0.3.0 P1] is drawn at 30 %, clearly fainter than one that
 *  works (ICON_BUTTON's own `disabled:opacity-60` is too close to it beside a working arrow). */
const ACTION = `${ICON_BUTTON.replace("disabled:opacity-60", "disabled:opacity-30")} disabled:pointer-events-none`;

/** [0.4.0 A3] The same button with its word beside the icon (Regenerate): as tall, as wide as
 *  its content. */
const ACTION_LABELLED = `${ACTION.replace("size-7", "h-7")} gap-1 px-2 text-xs`;

/** A `data:` URI's picture as the backend takes one, named `fileName`; `null` for a URI that
 *  is not base64. */
function pictureOf(uri: string, fileName: string): ImageInput | null {
  const [, mime, data] = /^data:([^;,]+);base64,(.+)$/.exec(uri) ?? [];
  return mime && data ? { mime, fileName, data } : null;
}

/** [0.1.0 B11] *Open in Studio* on an attached picture: its button's words, and what it does
 *  with the picture's `data:` URI. */
interface OpenInStudio {
  label: string;
  busy: boolean;
  open(src: string): void;
}

/** An attached image, loaded from the backend as a data: URI. `small`: a thumbnail. With
 *  `studio`, it has *Open in Studio* once loaded. */
function AttachedImage(props: { id: number; small?: boolean; studio?: OpenInStudio }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    getAttachment(props.id)
      .then((s) => alive && setSrc(s))
      .catch(() => alive && setSrc(null));
    return () => {
      alive = false;
    };
  }, [props.id]);
  if (!src) {
    return (
      <div aria-label="Image">
        <Skeleton rests className={props.small ? "size-16 rounded-xl" : "size-24 rounded-xl"} />
      </div>
    );
  }
  if (props.small) {
    return <img src={src} alt="Attached image" className="enter-fade size-16 rounded-xl border border-border object-cover" />;
  }
  // Never wider than the message's own width, however narrow the chat is.
  const picture = (
    <img
      src={src}
      alt="Attached image"
      className="enter-fade max-h-48 max-w-[min(20rem,100%)] rounded-xl border border-border object-contain shadow-soft"
    />
  );
  const studio = props.studio;
  if (!studio) return picture;
  return (
    <div className="relative flex max-w-full justify-end">
      {picture}
      {/* Over the picture, as a result's actions are in Studio. */}
      <Tip content={studio.label}>
        <button
          type="button"
          aria-label={studio.label}
          disabled={studio.busy}
          onClick={() => studio.open(src)}
          className={`absolute right-1.5 bottom-1.5 grid size-7 place-items-center rounded-lg bg-black/55 text-white backdrop-blur-sm hover:bg-black/75 disabled:opacity-40 ${FOCUS_RING}`}
        >
          <Palette size={14} aria-hidden />
        </button>
      </Tip>
    </div>
  );
}

interface Props {
  message: MessageDto;
  /** It came while its chat was open: it comes in. */
  fresh?: boolean;
  isLastAssistant: boolean;
  busy: boolean;
  onRegenerate: (id: number) => void;
  /** [0.0.7 P6] With the attachments (by attachment id) the new message keeps. [0.3.0 F3]
   *  Answers whether the app took the new message: the edit box stays open until it has. */
  onEditResend: (message: MessageDto, newText: string, attachmentIds: number[]) => Promise<boolean>;
  onSwitchBranch: (messageId: number) => void;
  /** [0.5.0 A3.2] Continue under the newest reply that was cut off part-way: asks the model for
   *  the rest (ChatView passes `continueTurn`). */
  onContinue?: () => void;
  /** [0.7.0 C10] Open the side-by-side Compare answers sheet for a user message. */
  onCompare?: (message: MessageDto) => void;
  /** Branch this chat into a new independent chat up to this assistant reply. */
  onFork?: (messageId: number) => void;
  /** [0.7.0 C10] Hide edit/branch/regenerate actions when rendering a read-only copy. */
  readOnly?: boolean;
  /** [0.5.0 B3] The buttons that go with a memory error (MemoryErrorActions), drawn inside its
   *  notice, under its two lines. ChatView, which knows the chat, its model and its newest reply,
   *  makes them; a message with no memory error is given none, so `memo` still skips it. */
  errorActions?: ReactNode;
}

function BranchSwitcher(props: { message: MessageDto; onSwitch: (id: number) => void; busy: boolean }) {
  const ids = props.message.siblingIds;
  if (ids.length < 2) return null;
  const index = ids.indexOf(props.message.id);
  const prev = index > 0 ? ids[index - 1] : undefined;
  const next = index < ids.length - 1 ? ids[index + 1] : undefined;
  return (
    <span className="inline-flex items-center gap-0.5 text-meta tabular-nums">
      <button
        type="button"
        aria-label="Previous version"
        disabled={prev === undefined || props.busy}
        onClick={() => prev !== undefined && props.onSwitch(prev)}
        className={ACTION}
      >
        <ChevronLeft size={14} aria-hidden />
      </button>
      {index + 1} / {ids.length}
      <button
        type="button"
        aria-label="Next version"
        disabled={next === undefined || props.busy}
        onClick={() => next !== undefined && props.onSwitch(next)}
        className={ACTION}
      >
        <ChevronRight size={14} aria-hidden />
      </button>
    </span>
  );
}

/** Memoised: while a reply streams in, the messages above it do not render again. */
export const MessageItem = memo(function MessageItem(props: Props) {
  const m = props.message;
  // [0.0.4 search] An answer's `[n]` are checked against the chat's stored sources.
  const citations = useCitations(m.role === "assistant");
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(m.text);
  // [WW2 R2-19] The edit box takes the focus when it opens. Closed, it gives the focus back to
  // Edit (Cancel): never to the page. [WW4 P-4] Once the app took the edited message, the
  // resend path (ChatView's `editResend`) has sent it to the message box already (Edit is off
  // while the new reply is written, and this row may have left the list).
  const editBox = useRef<HTMLTextAreaElement>(null);
  const editButton = useRef<HTMLButtonElement>(null);
  const afterEdit = useRef<"edit" | null>(null);
  useEffect(() => {
    if (editing) {
      const box = editBox.current;
      box?.focus();
      box?.setSelectionRange(box.value.length, box.value.length);
      return;
    }
    const to = afterEdit.current;
    afterEdit.current = null;
    if (to === "edit") editButton.current?.focus();
  }, [editing]);
  /** Closes the edit box, the focus going `to` Edit, or staying where it is (`null`). */
  function closeEdit(to: "edit" | null) {
    afterEdit.current = to;
    setEditing(false);
  }
  // [0.0.7 P6] The attachments the edited message keeps (by attachment id): all of them at
  // first; each can be removed in the edit box.
  const images = m.imageIds ?? [];
  const documents = m.documents ?? [];
  const mentions = m.mentions ?? [];
  const [kept, setKept] = useState<number[]>([]);
  const [copiedNow, flashCopied] = useCopied();
  const copied = copiedNow !== null;
  // [0.1.0 B11] *Open in Studio* on its way, and why the last one did not add the picture.
  const [opening, setOpening] = useState(false);
  const [notInStudio, setNotInStudio] = useState<{ why: string; nextStep: string } | null>(null);
  // [0.3.0 W4] Whether this reply is being read aloud, or could not be.
  const readAloud = useReadAloud((s) => (m.role === "assistant" ? readState(s, m.id) : "idle"));
  // [0.7.0 C11] Active spoken sentence highlight + inline Save as clip feedback.
  const readAloudText = useReadAloud((s) =>
    m.role === "assistant" && s.current?.key === m.id ? s.current.text : null,
  );
  const bodyRef = useRef<HTMLDivElement>(null);
  const [clipNote, setClipNote] = useState<{ ok: boolean; message: string } | null>(null);
  useEffect(() => {
    if (m.role !== "assistant" || readAloudText === null) return;
    const root = bodyRef.current;
    if (!root) return;
    const range = findSentenceRange(root, readAloudText);
    applyReadAloudHighlight(range);
    return () => applyReadAloudHighlight(null);
  }, [m.role, readAloudText]);

  /** Puts the attached picture `src` (a `data:` URI) in Studio's Pictures tab, and shows Studio;
   *  says here why when it cannot. */
  async function openInStudio(src: string) {
    const picture = pictureOf(src, STUDIO_CHAT_LINK.pictureName);
    if (!picture) return;
    setOpening(true);
    setNotInStudio(null);
    try {
      const why = await useStudio.getState().openInStudio(picture);
      if (why) setNotInStudio({ why: STUDIO_CHAT_LINK.notAdded(why), nextStep: "" });
      // Studio is shown now, and this button hidden: the cursor goes to Studio's prompt.
      else requestAnimationFrame(() => window.dispatchEvent(new Event("app:focus-studio-prompt")));
    } catch (e) {
      const error = toErrorInfo(e);
      setNotInStudio({ why: STUDIO_CHAT_LINK.notAdded(error.message), nextStep: error.nextStep });
    } finally {
      setOpening(false);
    }
  }

  /** [0.3.0 F3] Sends the edit. The box closes once the app has taken the new message; one it
   *  refuses (the chat shows why) stays in the open box, with what is left attached. */
  async function resend(text: string) {
    if (await props.onEditResend(m, text, kept)) closeEdit(null);
  }

  async function copy() {
    try {
      if (isTauri()) await writeText(m.text);
      else await navigator.clipboard.writeText(m.text);
      flashCopied("message");
    } catch {
      flashCopied(null);
    }
  }

  if (m.role === "user") {
    return (
      // The message at the right; beside it, at its last line, its versions and then its small
      // buttons, each further from it than the one before. In the page they come after the
      // message in that order, which is the order the keyboard reaches them in. Where the column
      // is too narrow for both, they go under the message instead of squeezing it.
      <div className={`group flex flex-row-reverse flex-wrap items-end gap-1${props.fresh ? " enter" : ""}`}>
        {editing ? (
          <form
            // A card, as Studio's: the message's attachments, its text in a field, then the buttons.
            className="flex w-full max-w-[80%] min-w-0 flex-col gap-3 slab enter rounded-2xl p-4"
            onSubmit={(e) => {
              e.preventDefault();
              // [0.0.7 P6a review] A box opened before a reply started stays open: it sends once
              // the reply is done (the app writes one at a time), keeping what was written.
              if (props.busy) return;
              const text = draft.trim();
              // With attachments left, the text may be empty (a message with only an image).
              if (text || kept.length > 0) void resend(text);
              else closeEdit("edit");
            }}
          >
            {kept.length > 0 && (
              <div aria-label="Attachments" className="flex flex-wrap items-center justify-end gap-2">
                {images.map(
                  (id, i) =>
                    kept.includes(id) && (
                      <div key={id} className="relative">
                        <AttachedImage id={id} small />
                        <button
                          type="button"
                          aria-label={`Remove image ${i + 1}`}
                          onClick={() => setKept((old) => old.filter((k) => k !== id))}
                          className={PICTURE_REMOVE}
                        >
                          <X size={12} aria-hidden />
                        </button>
                      </div>
                    ),
                )}
                {documents.map(
                  (d) =>
                    kept.includes(d.id) && (
                      <span key={d.id} className={ATTACHMENT_CHIP}>
                        <FileText size={12} className="shrink-0 text-fg-muted" aria-hidden />
                        <span className="truncate">{d.name}</span>
                        <button
                          type="button"
                          aria-label={`Remove ${d.name}`}
                          onClick={() => setKept((old) => old.filter((k) => k !== d.id))}
                          className={CHIP_REMOVE}
                        >
                          <X size={11} aria-hidden />
                        </button>
                      </span>
                    ),
                )}
                {mentions.map(
                  (mention) =>
                    kept.includes(mention.attachmentId) && (
                      <span key={mention.attachmentId} className={`${ATTACHMENT_CHIP} font-mono`}>
                        <AtSign size={11} className="shrink-0 text-accent" aria-hidden />
                        <span className="truncate">{mention.label}</span>
                        <button
                          type="button"
                          aria-label={`Remove mention ${mention.label}`}
                          onClick={() => setKept((old) => old.filter((k) => k !== mention.attachmentId))}
                          className={CHIP_REMOVE}
                        >
                          <X size={11} aria-hidden />
                        </button>
                      </span>
                    ),
                )}
              </div>
            )}
            <textarea
              ref={editBox}
              aria-label="Edit message"
              // Right-to-left text reads from the right, as in the bubble.
              dir="auto"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              rows={Math.min(10, draft.split("\n").length + 1)}
              // Studio's field, with the chat's own text size (`chat-text`).
              className={`${BOX} chat-text w-full`}
            />
            <div className="flex justify-end gap-2">
              <button type="button" onClick={() => closeEdit("edit")} className={SECONDARY_BUTTON}>
                Cancel
              </button>
              <button
                type="submit"
                disabled={props.busy || (!draft.trim() && kept.length === 0)}
                className={PRIMARY_BUTTON}
              >
                Send
              </button>
            </div>
          </form>
        ) : (
          <div className="flex max-w-[80%] min-w-0 flex-col items-end gap-2">
            {/* [WW2 R2-23] Who wrote it, read first: outside the text, whose own first letters
                set its direction. [0.5.0 A5] A level-2 heading (ChatView's reply author is the
                other), so the heading keys of a screen reader jump from message to message. */}
            <h2 className="sr-only">{CHAT_WORDS.you}</h2>
            {(m.imageIds ?? []).length > 0 && (
              <div className="flex flex-wrap justify-end gap-2">
                {m.imageIds.map((id, i) => (
                  <AttachedImage
                    key={id}
                    id={id}
                    studio={{
                      label: STUDIO_CHAT_LINK.openInStudio(i + 1, m.imageIds.length),
                      busy: opening,
                      open: (src) => void openInStudio(src),
                    }}
                  />
                ))}
              </div>
            )}
            {notInStudio && (
              <div role="status" className="text-right text-xs">
                <p className="text-warning">{notInStudio.why}</p>
                {notInStudio.nextStep && <p className="text-fg-muted">{notInStudio.nextStep}</p>}
              </div>
            )}
            {(m.documents ?? []).length > 0 && (
              <div className="flex max-w-full flex-wrap justify-end gap-1.5">
                {m.documents.map((d) => (
                  <span key={d.id} className={ATTACHMENT_CHIP}>
                    <FileText size={12} className="shrink-0 text-fg-muted" aria-hidden />
                    <span className="truncate">{d.name}</span>
                  </span>
                ))}
              </div>
            )}
            {(m.mentions ?? []).length > 0 && (
              <ul aria-label="Mentions" className="flex max-w-full flex-wrap justify-end gap-1.5">
                {(m.mentions ?? []).map((mention) => {
                  const mentionTitle =
                    mention.kind === "file"
                      ? `${mention.path}${mention.truncated ? " (first part sent)" : ""}`
                      : `${mention.kind}, lines ${mention.startLine}-${mention.endLine} of ${mention.path}`;
                  return (
                    <li
                      key={mention.attachmentId}
                      className={`${ATTACHMENT_CHIP} font-mono`}
                      title={mentionTitle} // title: shows the whole cut-off name
                    >
                      <AtSign size={11} className="shrink-0 text-accent" aria-hidden />
                      <span className="truncate">{mention.label}</span>
                    </li>
                  );
                })}
              </ul>
            )}
            {m.text && (
              // Its direction from its own first letters: Arabic or Hebrew reads from the right.
              <div
                dir="auto"
                className="said chat-text max-w-full rounded-2xl rounded-br-[0.3rem] px-4 py-2.5 whitespace-pre-wrap"
              >
                {m.text}
              </div>
            )}
          </div>
        )}
        {/* [0.3.0 P1] In the order they are drawn, so Tab goes Edit, Pin, Compare, then the versions. */}
        {!props.readOnly && (
          <div className="mb-2.5 flex shrink-0 items-center gap-1">
            {!editing && (
              <div className={ACTIONS}>
                <Tip content="Edit and resend">
                  <button
                    ref={editButton}
                    type="button"
                    aria-label="Edit and resend"
                    disabled={props.busy}
                    onClick={() => {
                      setDraft(m.text);
                      setKept([...images, ...documents.map((d) => d.id), ...mentions.map((x) => x.attachmentId)]);
                      setEditing(true);
                    }}
                    className={ACTION}
                  >
                    <Pencil size={14} aria-hidden />
                  </button>
                </Tip>
                {/* [0.0.4 pinned] Pins this message's stored text for the chat. */}
                {m.text && <PinMessageButton messageId={m.id} />}
                {/* [0.7.0 C10] Compare 2–3 models side by side on this user message. */}
                {props.onCompare && (
                  <Tip content={COMPARE_ANSWERS.buttonTip}>
                    <button
                      type="button"
                      aria-label={COMPARE_ANSWERS.button}
                      disabled={props.busy}
                      onClick={() => props.onCompare?.(m)}
                      className={ACTION}
                    >
                      <Scale size={14} aria-hidden />
                    </button>
                  </Tip>
                )}
              </div>
            )}
            <BranchSwitcher message={m} onSwitch={props.onSwitchBranch} busy={props.busy} />
          </div>
        )}
      </div>
    );
  }

  if (m.role !== "assistant") return null;
  const canRegenerate = props.isLastAssistant && !props.busy;
  // [0.5.0 A3.2] The newest reply, cut off part-way, with no reply running and a way to continue
  // it: its box offers Continue and Regenerate, so the reply's own row does not repeat Regenerate.
  const offersContinue = canRegenerate && m.error?.code === "cut_off" && props.onContinue !== undefined;
  // [0.3.0 W4] A finished reply with words can be read aloud.
  const canRead = m.text !== "" && m.status !== "streaming";

  return (
    // No entrance: the words were here a moment ago, as they were written, or long before.
    <div className="group">
      {m.reasoning && (
        // The model's thinking, kept with its reply: a quiet card that opens. The same look as
        // the thinking of a reply being written (ChatView.tsx).
        <details className="niche group/thinking mb-2 rounded-lg text-sm">
          <summary
            className={`flex cursor-pointer list-none items-center gap-1.5 rounded-xl px-3 py-1.5 text-fg-muted select-none hover:text-fg [&::-webkit-details-marker]:hidden ${FOCUS_RING}`}
          >
            <ChevronRight size={14} className="shrink-0 transition-transform group-open/thinking:rotate-90" aria-hidden />
            {THINKING_HEADER.thoughtFor(m.thinkingMs)}
          </summary>
          <div className="border-t border-border px-3 py-2 wrap-anywhere whitespace-pre-wrap text-fg-muted">{m.reasoning}</div>
        </details>
      )}
      <div ref={bodyRef} className="chat-text">
        {m.text ? (
          <Markdown text={m.text} citations={citations} />
        ) : m.status === "streaming" ? (
          // [0.5.0 A5] Not a live region: how a reply ended is said once, by ChatView's status line.
          <span className="text-fg-muted">…</span>
        ) : null}
      </div>
      {m.error && (
        <div className="mt-2">
          {offersContinue ? (
            // [0.5.0 A3.2] Its words say why it stopped, in a notice; Continue picks it up where it
            // stopped, and Regenerate starts it again beside it.
            <ErrorBanner
              error={m.error}
              tone="notice"
              action={{ label: CHAT_WORDS.continue, onClick: () => props.onContinue?.(), delayMs: INPUT_DELAY_MS }}
              also={{ label: CHAT_WORDS.regenerate, onClick: () => props.onRegenerate(m.id) }}
            />
          ) : (
            // [0.5.0 B3] A chat that no longer fits the model's memory is not a failure: the app
            // stopped on purpose. It is a notice, with the choices that go with it inside it.
            <ErrorBanner error={m.error} tone={MEMORY_ERRORS.has(m.error.code) ? "notice" : "error"}>
              {props.errorActions}
            </ErrorBanner>
          )}
        </div>
      )}
      {/* What comes under a reply as it ends fades in: the words above it stay as they are. */}
      <div className={`mt-1 flex items-center gap-2 text-meta${props.fresh ? " enter-fade" : ""}`}>
        <BranchSwitcher message={m} onSwitch={props.onSwitchBranch} busy={props.busy} />
        {m.status === "stopped" && <span>Stopped</span>}
        {m.tokensPerSecond !== null && m.status !== "streaming" && (
          // [0.4.0 A2] The speed is a tooltip on a small gauge, not a number under every reply.
          <Tip content={TOOL_CARD.speedTip(m.tokensPerSecond)}>
            <span
              role="img"
              tabIndex={0}
              aria-label={TOOL_CARD.speedTip(m.tokensPerSecond)}
              className={`grid place-items-center rounded text-fg-muted ${FOCUS_RING}`}
            >
              <Gauge size={14} aria-hidden />
            </span>
          </Tip>
        )}
        {(m.text || canRegenerate || (!props.readOnly && !props.busy && m.status !== "streaming" && props.onFork)) && (
          // The newest reply's buttons stay in sight: it is the one a person copies or asks for
          // again, and after a reply that failed, Regenerate is the way to try again. [0.3.0 W4]
          // So do the buttons of a reply being read aloud (its Stop reading), or that could not be.
          <div className={props.isLastAssistant || readAloud !== "idle" ? ACTIONS_SHOWN : ACTIONS}>
            {m.text && (
              <button
                type="button"
                aria-label="Copy message"
                onClick={() => void copy()}
                className={`${ACTION}${copied ? " text-success" : ""}`}
              >
                <CopyMark copied={copied} />
              </button>
            )}
            {canRead && <ReadAloudButton messageId={m.id} text={m.text} className={ACTION} />}
            {!props.readOnly && !props.busy && m.status !== "streaming" && props.onFork && (
              <Tip content={CHAT_WORDS.forkTip}>
                <button
                  type="button"
                  aria-label={CHAT_WORDS.fork}
                  onClick={() => props.onFork?.(m.id)}
                  className={ACTION}
                >
                  <GitBranch size={14} aria-hidden />
                </button>
              </Tip>
            )}
            {canRegenerate && !offersContinue && (
              <button
                type="button"
                aria-label="Regenerate"
                onClick={() => props.onRegenerate(m.id)}
                className={ACTION_LABELLED}
              >
                <RotateCcw size={14} aria-hidden />
                <span>{CHAT_WORDS.regenerate}</span>
              </button>
            )}
            {canRead && <SaveAsClipButton text={m.text} className={ACTION} onResult={setClipNote} />}
            {/* Last in its row, so nothing beside it moves. */}
            {readAloud === "playing" && <SoundBars className="ml-1.5" />}
          </div>
        )}
      </div>
      {clipNote && (
        <p role="status" className="mt-1 flex items-center gap-2 text-xs text-fg-muted">
          <span className={clipNote.ok ? undefined : "text-warning"}>{clipNote.message}</span>
          {clipNote.ok && (
            <button type="button" onClick={openVoice} className="font-medium text-accent hover:underline">
              {VOICE_POLISH.openVoice}
            </button>
          )}
        </p>
      )}
      {canRead && <ReadAloudNote readKey={m.id} onRetry={() => useReadAloud.getState().play(m.id, m.text)} />}
    </div>
  );
});
