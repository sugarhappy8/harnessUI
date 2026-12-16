import {
  type Dispatch,
  type SetStateAction,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { ArrowUp, AtSign, FileText, Loader2, Paperclip, Square, X } from "lucide-react";
import type { DocumentInput, ImageInput, MentionHit, MentionInput } from "../lib/types";
import { COMPOSE_IMAGES_EVENT, type ComposeImagesDetail } from "../lib/composeImages";
import { resolveMentions, searchMentions } from "../lib/ipc";
import { CHAT_WORDS, COMPOSER_WORDS, DICTATE } from "../lib/words";
import { useLoadEta } from "../lib/useLoadEta";
import { useDictate } from "../store/dictate";
import { useTalk } from "../store/talk";
import { type Draft, editDraft, editDraftById, holdDraft, releaseDraft, useDraft } from "../store/drafts";
import { ApprovalHint } from "./AllowAllButton";
import { AUDIO_EXTENSIONS, AudioChip, isAudioFile, withAudios } from "./AudioChip";
import {
  ATTACHMENT_CHIP,
  BOX_CHIP,
  BOX_CHIP_WORD,
  BOX_HINT,
  BOX_HINT_END,
  BOX_HINT_START,
  CHAT_COLUMN,
  CHIP_REMOVE,
  PICTURE_REMOVE,
} from "./chatStyles";
import { ComposerTip } from "./ComposerTip";
import { messagePlaceholder, useWorkingFolderName } from "./FolderChip";
import { dropNoteText, useDroppedPrograms } from "./useDroppedPrograms";
import {
  MentionPicker,
  chipFor,
  chipsInText,
  insertMention,
  mentionQueryAt,
  optionId,
  removeToken,
} from "./MentionPicker";
import { DictateLine, MicButton, placeSpoken, useDictateKeys } from "./MicButton";
import { COMPOSER_CHIP } from "./studio/styles";
import { TalkButton } from "./talk/TalkButton";
import { TalkPanel, talkHint, type ChatFix } from "./talk/TalkPanel";
import { FOCUS_RING } from "./ui/styles";

/** [0.3.0 P1] The buttons in the notes after a drop (*Add a folder…*, *Open Tools panel*): words
 *  in the accent, with the keyboard's focus ring and the rounded shape of the card's other
 *  buttons, a little room around the words for the ring. */
const DROP_NOTE_ACTION = `-mx-1 rounded-md px-1 text-accent underline ${FOCUS_RING}`;
/** The notes' *Dismiss*. */
const DROP_NOTE_DISMISS = `grid size-5 shrink-0 place-items-center rounded-md hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`;

/** Mentions in one message at most (the app refuses more). */
const MAX_MENTIONS = 8;
/** Wait after a keystroke before searching. */
const SEARCH_DELAY_MS = 80;
/** Wait before asking again while the folders are still being indexed. */
const INDEXING_RETRY_MS = 400;

const IMAGE_TYPES = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const MAX_IMAGE_BYTES = 20 * 1024 * 1024;
const MAX_IMAGES = 8;
/** Files that are not pictures in one message at most (the app refuses more). */
const MAX_DOCUMENTS = 8;
const MAX_DOCUMENT_BYTES = 32 * 1024 * 1024;
/** Text-like files and PDFs the composer accepts besides images. */
const DOCUMENT_EXTENSIONS = [
  ".pdf", ".txt", ".md", ".markdown", ".csv", ".tsv", ".json", ".yaml", ".yml", ".toml", ".xml", ".html", ".log",
  ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".go", ".java", ".c", ".h", ".cpp", ".cs", ".rb", ".sh", ".ps1", ".sql",
];

function readDocument(file: File): Promise<DocumentInput> {
  return new Promise((resolve, reject) => {
    if (file.size > MAX_DOCUMENT_BYTES) {
      reject(new Error(`${file.name} is larger than 32 MB.`));
      return;
    }
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`${file.name} could not be read.`));
    reader.onload = () => {
      const url = String(reader.result);
      resolve({ fileName: file.name || "document", data: url.slice(url.indexOf(",") + 1) });
    };
    reader.readAsDataURL(file);
  });
}

/** Reads an image file into the shape the backend expects. */
export function readImage(file: File): Promise<ImageInput> {
  return new Promise((resolve, reject) => {
    if (!IMAGE_TYPES.includes(file.type)) {
      reject(new Error(`${file.name} is not a PNG, JPEG, GIF or WebP image.`));
      return;
    }
    if (file.size > MAX_IMAGE_BYTES) {
      reject(new Error(`${file.name} is larger than 20 MB.`));
      return;
    }
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`${file.name} could not be read.`));
    reader.onload = () => {
      const url = String(reader.result);
      const comma = url.indexOf(",");
      resolve({ mime: file.type, fileName: file.name || "image", data: url.slice(comma + 1) });
    };
    reader.readAsDataURL(file);
  });
}

// [0.3.0 F3] What is written in the box and attached to it, not sent yet, is the open chat's
// `Draft` (src/store/drafts.ts): each chat has its own, and it is there again when the chat is
// opened again.

/** `old` with `more` after its pictures, up to `MAX_IMAGES`. */
function withPictures(old: Draft, more: ImageInput[]): Draft {
  const all = [...old.images, ...more];
  return { ...old, images: all.slice(0, MAX_IMAGES), cut: all.length > MAX_IMAGES };
}

/** [0.3.0 F3] `old` with `more` after its files, up to `MAX_DOCUMENTS`. */
function withDocuments(old: Draft, more: DocumentInput[]): Draft {
  const all = [...old.documents, ...more];
  return { ...old, documents: all.slice(0, MAX_DOCUMENTS), filesCut: all.length > MAX_DOCUMENTS };
}

/** The files that were read, and why each of the others was not. */
function readOnes<T>(results: PromiseSettledResult<T>[]): { read: T[]; failed: string[] } {
  const read: T[] = [];
  const failed: string[] = [];
  for (const r of results) {
    if (r.status === "fulfilled") read.push(r.value);
    else failed.push(messageOf(r.reason));
  }
  return { read, failed };
}

/** What a message took from the box when it was sent. */
interface Sent {
  text: string;
  images: ImageInput[];
  documents: DocumentInput[];
}

/**
 * [0.3.0 F3] `draft` once the app has taken the message `sent`: what was sent leaves the box,
 * and what was typed or attached after Enter, while the app was still checking the message,
 * stays for the next one.
 */
function withoutSent(draft: Draft, sent: Sent): Draft {
  const text = draft.text.startsWith(sent.text) ? draft.text.slice(sent.text.length) : draft.text;
  return {
    ...draft,
    text,
    images: draft.images.filter((i) => !sent.images.includes(i)),
    cut: false,
    documents: draft.documents.filter((d) => !sent.documents.includes(d)),
    filesCut: false,
    chips: chipsInText(draft.chips, text),
    problem: null,
  };
}

/** Whether `value` is a picture as the box takes one: one of its types, with its bytes. */
function isPicture(value: unknown): value is ImageInput {
  if (typeof value !== "object" || value === null) return false;
  const { mime, fileName, data } = value as Record<string, unknown>;
  return (
    typeof mime === "string" &&
    IMAGE_TYPES.includes(mime) &&
    typeof fileName === "string" &&
    typeof data === "string" &&
    data.length > 0
  );
}

/** The message of an error from the app or the browser. */
function messageOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === "object" && err !== null && "message" in err) return String(err.message);
  return String(err);
}

export function Composer(props: {
  busy: boolean;
  disabledReason: string | null;
  /** [0.4.0 A3] Why a message cannot go yet but will: the model is loading. Send is on and the
   *  message waits in the box, sent once this is null (cancelled by Don't send, by opening
   *  another chat, or, when `disabledReason` takes its place, kept in the box with a note).
   *  `disabledReason` still blocks. */
  holdReason?: string | null;
  /** [0.3.0 F3] Why a message with a picture cannot be sent (the chat's model reads none);
   *  null when it can. Shown under the attached pictures, and only Send is off: the text can
   *  still be changed and the pictures removed. `disabledReason` comes first: one reason shows
   *  at a time. */
  picturesReason?: string | null;
  /** The open chat; its approved folders are what `@` can mention. [0.3.0 F3] What is written
   *  here is kept for it (none: for the new chat that the first Send makes). */
  chatId?: number | null;
  /** [0.3.0 F3] Sends the message and answers whether the app took it. The box keeps what
   *  was written until the answer is `true`; on `false` it all stays (the chat shows why). */
  onSend: (text: string, images: ImageInput[], documents: DocumentInput[], mentions: MentionInput[]) => Promise<boolean>;
  onStop: () => void;
  /** [0.4.1 T5] What the talk panel offers for the chat model while Talk needs one, as the
   *  reason this box cannot send says (see `ChatFix`). */
  talkChatFix?: ChatFix;
}) {
  const chatId = props.chatId ?? null;
  // [0.0.6 item 7] The placeholder names the working folder when there is one.
  const workingFolderName = useWorkingFolderName(chatId);
  // [0.3.0 F3] The open chat's own draft. A change made here and now is this chat's (`setDraft`);
  // one that comes later (a file read, the app's answer to a send) names the draft it was made
  // for (`editDraftById`), since another chat may be open by then, or the first screen's draft
  // may have gone to the chat made for it.
  const draft = useDraft(chatId);
  const { text, images, documents, chips, audios } = draft;
  const picturesOff = images.length > 0 && props.disabledReason === null ? (props.picturesReason ?? null) : null;
  const setDraft = useCallback((change: (draft: Draft) => Draft) => editDraft(chatId, change), [chatId]);
  const setText = useCallback<Dispatch<SetStateAction<string>>>(
    (value) => setDraft((d) => ({ ...d, text: typeof value === "function" ? value(d.text) : value })),
    [setDraft],
  );
  const ref = useRef<HTMLTextAreaElement>(null);
  // [0.4.0 A3] Send was pressed while the model loads: the message waits (it stays in the box,
  // which is read only meanwhile) and goes when the hold ends. `unsent`: the model did not
  // become ready, so it did not go.
  // `fired`: the hold has ended and the message is being sent (see the effect below).
  const [queued, setQueued] = useState<{ chatId: number | null; fired: boolean } | null>(null);
  const [unsent, setUnsent] = useState(false);
  const loadLeft = useLoadEta();
  // [0.4.0 B2] Words heard (the microphone, an attached audio file) go in at the caret. They are
  // for the person to check, so a message still waiting for the model to load does not go with
  // them unseen: the wait is called off (Send again sends it), and the "did not send" line goes.
  const setSpoken = useCallback(
    (value: string) => {
      setDraft((d) => ({ ...d, text: value, chips: chipsInText(d.chips, value) }));
      setQueued((q) => (q && !q.fired ? null : q));
      setUnsent(false);
    },
    [setDraft],
  );
  // No new recording while a message waits to be sent (its box is read only).
  useDictateKeys("chat", ref, setSpoken, queued !== null);
  // [0.0.6 item 5] A program file dropped on the window puts its path in the box (rea installed).
  // [0.4.1 T5] Talk on: the box is hidden, and nothing is put into it unseen.
  const talking = useTalk((s) => s.phase !== "off");
  const dropped = useDroppedPrograms(chatId, ref, setText, talking);
  const fileInput = useRef<HTMLInputElement>(null);
  const micRef = useRef<HTMLButtonElement>(null);
  const boxHasSomething = text !== "" || images.length + documents.length + audios.length > 0;
  // Mentions: the picker while an `@` is typed.
  const [picking, setPicking] = useState<{ start: number; query: string } | null>(null);
  const [hits, setHits] = useState<MentionHit[]>([]);
  const [indexing, setIndexing] = useState(false);
  const [active, setActive] = useState(0);
  // [0.3.0 F3] A message is on its way: its mentions are being checked, or the app has not
  // said yet whether it takes it. Nothing more is sent meanwhile.
  const [sending, setSending] = useState(false);
  // Another chat opened while the message waited: the queue is cancelled, and the message stays
  // in its own chat's box. The hold ended in a refusal (the model failed to load): nothing is
  // sent, and the box says so. Otherwise the message goes (`fired`).
  if (queued && queued.chatId !== chatId) setQueued(null);
  else if (queued && !queued.fired && !props.holdReason) {
    if (props.disabledReason) {
      setQueued(null);
      setUnsent(true);
    } else setQueued({ ...queued, fired: true });
  }
  // [0.3.0 F3] The picker belongs to the chat it was opened in: another chat starts without it.
  const [shownChat, setShownChat] = useState(chatId);
  if (shownChat !== chatId) {
    setShownChat(chatId);
    setPicking(null);
    setHits([]);
    setIndexing(false);
    setActive(0);
  }
  // The chat the box shows now, for what is decided after a wait (see `submit`).
  const shownNow = useRef(chatId);
  useLayoutEffect(() => {
    shownNow.current = chatId;
  }, [chatId]);
  const listId = useId();
  const reasonId = useId();
  // [0.4.1 T5] Talk: while it is on, the talk panel takes the box's place in its frame (the box
  // stays, hidden, with what was written in it). Talk needs the box's own reason it cannot send
  // now: no chat model, a model loading, a reply in another chat.
  const hint = useTalk((s) => talkHint(s.phase, s.pausedBy));
  const block = props.disabledReason ?? props.holdReason ?? null;
  useEffect(() => {
    useTalk.getState().setChatBlock(block);
  }, [block]);
  // Talk ended with the keyboard in the panel (now gone): it comes back to the box.
  const wasTalking = useRef(talking);
  useEffect(() => {
    if (wasTalking.current && !talking && (document.activeElement === null || document.activeElement === document.body)) {
      ref.current?.focus();
    }
    wasTalking.current = talking;
  }, [talking]);
  const pickerOpen = picking !== null;

  // Search as the query changes; ask again while the folders are still being indexed.
  useEffect(() => {
    if (!picking) return;
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ask = (delay: number) => {
      timer = setTimeout(() => {
        searchMentions(chatId, picking.query, 20)
          .then((found) => {
            if (!alive) return;
            setHits(found.hits);
            setIndexing(found.indexing);
            setActive((a) => Math.min(a, Math.max(0, found.hits.length - 1)));
            if (found.indexing) ask(INDEXING_RETRY_MS);
          })
          .catch(() => {
            if (alive) setHits([]);
          });
      }, delay);
    };
    ask(SEARCH_DELAY_MS);
    return () => {
      alive = false;
      if (timer) clearTimeout(timer);
    };
  }, [picking, chatId]);

  /** Opens, updates or closes the picker for the text and caret now in the box. */
  function track(value: string, caret: number) {
    const found = mentionQueryAt(value, caret);
    setPicking((old) => (found && old && old.start === found.start && old.query === found.query ? old : found));
    if (!found) {
      setHits([]);
      setActive(0);
    }
  }

  function choose(hit: MentionHit) {
    const box = ref.current;
    if (!picking || !box) return;
    const caret = box.selectionStart;
    const next = insertMention(text, picking.start, caret, hit.label);
    setDraft((d) => {
      const kept = chipsInText(d.chips, next.text).filter((c) => c.label !== hit.label);
      return { ...d, text: next.text, chips: [...kept, chipFor(hit)].slice(0, MAX_MENTIONS) };
    });
    setPicking(null);
    setHits([]);
    setActive(0);
    requestAnimationFrame(() => {
      box.focus();
      box.setSelectionRange(next.caret, next.caret);
    });
  }

  function removeChip(label: string) {
    setDraft((d) => ({ ...d, chips: d.chips.filter((c) => c.label !== label), text: removeToken(d.text, label) }));
  }

  /** Reads `files` (given now, or once they are known) and attaches them to the draft of the
   *  chat that is open now, whichever chat is open when they are read. */
  async function addFiles(files: Iterable<File> | Promise<Iterable<File>>) {
    // Held until the files are read: an empty box has no draft to keep them otherwise.
    const id = holdDraft(chatId);
    try {
      editDraftById(id, (d) => (d.problem === null ? d : { ...d, problem: null }));
      const all = [...(await files)];
      const imgs = all.filter((f) => f.type.startsWith("image/"));
      // [0.4.0 B2] Audio files are not documents: they wait for *Turn into text*.
      const sounds = all.filter((f) => !f.type.startsWith("image/") && isAudioFile(f));
      const docs = all.filter((f) => !f.type.startsWith("image/") && !isAudioFile(f));
      if (sounds.length > 0) editDraftById(id, (d) => withAudios(d, sounds));
      // [0.3.0 F3] Each file by itself: one that cannot be read says why, and the others are
      // attached all the same.
      const [pictures, others] = await Promise.all([
        Promise.allSettled(imgs.map(readImage)).then(readOnes),
        Promise.allSettled(docs.map(readDocument)).then(readOnes),
      ]);
      const failed = [...pictures.failed, ...others.failed];
      editDraftById(id, (d) => {
        let next = d;
        if (pictures.read.length > 0) next = withPictures(next, pictures.read);
        if (others.read.length > 0) next = withDocuments(next, others.read);
        return failed.length > 0 ? { ...next, problem: failed.join(" ") } : next;
      });
    } finally {
      releaseDraft(id);
    }
  }

  // In a layout effect: a chat made a moment ago (Studio's *Send to chat* with no chat open)
  // is the one the pictures go to, as soon as the box shows it.
  useLayoutEffect(() => {
    function onFocus() {
      ref.current?.focus();
    }
    // A suggestion was chosen on the welcome screen: write it into the box, send nothing.
    function onCompose(event: Event) {
      const detail: unknown = (event as CustomEvent<unknown>).detail;
      // [0.4.1 T5] Not into the box hidden while Talk is on.
      if (typeof detail !== "string" || useTalk.getState().phase !== "off") return;
      setText(detail);
      requestAnimationFrame(() => {
        const box = ref.current;
        if (!box) return;
        box.focus();
        box.setSelectionRange(detail.length, detail.length);
      });
    }
    // [0.1.0 B11] Studio's *Send to chat*: pictures to attach, taken as a drop is (up to the
    // limit, saying so when some are left out); sending checks them again.
    function onComposeImages(event: Event) {
      const detail: unknown = (event as CustomEvent<unknown>).detail;
      const pictures: ComposeImagesDetail = Array.isArray(detail) ? detail.filter(isPicture) : [];
      if (pictures.length === 0) return;
      setDraft((d) => withPictures({ ...d, problem: null }, pictures));
      requestAnimationFrame(() => ref.current?.focus());
    }
    window.addEventListener("app:focus-input", onFocus);
    window.addEventListener("app:compose", onCompose);
    window.addEventListener(COMPOSE_IMAGES_EVENT, onComposeImages);
    return () => {
      window.removeEventListener("app:focus-input", onFocus);
      window.removeEventListener("app:compose", onCompose);
      window.removeEventListener(COMPOSE_IMAGES_EVENT, onComposeImages);
    };
  }, [setDraft, setText]);

  async function submit() {
    // Whatever stopped this message from going, the box is not left waiting for it.
    setQueued(null);
    const t = text.trim();
    if ((!t && images.length === 0 && documents.length === 0) || props.busy || props.disabledReason || sending) return;
    if (picturesOff !== null) return;
    if (props.holdReason) {
      setUnsent(false);
      setQueued({ chatId, fired: false });
      return;
    }
    // Only chips whose `@name` is still in the text are sent.
    const mentions = chipsInText(chips, t).map((c) => c.input);
    const sent: Sent = { text, images, documents };
    // The draft the message is taken from: the app's answer may come after another chat was
    // opened, or after this chat (the first screen's) got its id.
    const id = draft.id;
    setSending(true);
    setPicking(null);
    try {
      if (mentions.length > 0 && chatId !== null) {
        // Checked first, so a mention that cannot be read says why here.
        try {
          const checks = await resolveMentions(chatId, mentions);
          const failed = checks.find((c) => c.error);
          if (failed?.error) {
            editDraftById(id, (d) => ({ ...d, problem: failed.error ?? null }));
            return;
          }
        } catch (err) {
          editDraftById(id, (d) => ({ ...d, problem: messageOf(err) }));
          return;
        }
        // Another chat was opened while the mentions were checked: a send goes to the open
        // chat, and this message is not that chat's. It stays in its own box, not sent.
        if (shownNow.current !== chatId) return;
      }
      // [0.3.0 F3] The box is emptied only once the app has taken the message: one it refuses
      // (the chat shows why) stays as it was written, with everything attached.
      if (!(await props.onSend(t, images, documents, mentions))) return;
      editDraftById(id, (d) => withoutSent(d, sent));
      // [0.4.0 B2] The line about words heard goes with the message they were sent in.
      if (useDictate.getState().notice?.where === "chat") useDictate.getState().dismissNotice();
    } finally {
      setSending(false);
    }
  }

  // [0.4.0 A3] Sends the message that waited, exactly once, when the hold has ended.
  const handled = useRef<object | null>(null);
  useEffect(() => {
    if (!queued?.fired || handled.current === queued) return;
    handled.current = queued;
    void submit();
    // `submit` is this render's: it reads the text now in the box.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queued]);

  // [0.3.0 C3] Send's state: off while there is nothing to send or a reason holds it back, and
  // waiting (its spinner, `aria-busy`) while a message is on its way.
  const sendOff =
    (!text.trim() && images.length === 0 && documents.length === 0) ||
    props.disabledReason !== null ||
    picturesOff !== null ||
    sending;

  return (
    <div
      // The update box under the header ends above this (UpdateBox.tsx).
      data-composer
      className="px-4 pt-1 pb-3"
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes("Files")) e.preventDefault();
      }}
      onDrop={(e) => {
        // Not while Talk is on: what is dropped would go to a box that is not shown.
        if (e.dataTransfer.files.length > 0 && !talking) {
          e.preventDefault();
          void addFiles(dropped.withoutPrograms([...e.dataTransfer.files]));
        }
      }}
    >
      <div className={`@container/box relative mx-auto w-full ${CHAT_COLUMN}`}>
        {pickerOpen && (
          <MentionPicker
            id={listId}
            hits={hits}
            active={active}
            indexing={indexing}
            onChoose={choose}
            onHover={setActive}
          />
        )}
        {/* [0.3.0 C3] One card in two rows, as Studio's composer: what is attached and the text,
            then the buttons. It reads (and tabs) in the order it is seen. */}
        <div className="composer flex flex-col gap-2 rounded-2xl p-2.5">
          {talking && <TalkPanel chatFix={props.talkChatFix} />}
          {/* `contents`: the box's parts are the card's own rows, as if this were not here. */}
          <div data-composer-box hidden={talking} className={talking ? "hidden" : "contents"}>
            {(images.length > 0 || documents.length > 0 || audios.length > 0) && (
              <div
                role="group"
                aria-label={COMPOSER_WORDS.attachments}
                className="flex flex-wrap items-center gap-2 px-1 pt-1.5"
              >
                {images.map((img, i) => (
                  <div key={`${img.fileName}-${i}`} className="relative">
                    <img
                      src={`data:${img.mime};base64,${img.data}`}
                      alt={img.fileName}
                      className="size-16 rounded-xl border border-border object-cover"
                    />
                    <button
                      type="button"
                      aria-label={`Remove ${img.fileName}`}
                      // The "8 pictures at most" notice goes too: what is attached now was all kept.
                      onClick={() => setDraft((d) => ({ ...d, images: d.images.filter((_, j) => j !== i), cut: false }))}
                      className={PICTURE_REMOVE}
                    >
                      <X size={12} aria-hidden />
                    </button>
                  </div>
                ))}
                {documents.map((d, i) => (
                  <span key={`${d.fileName}-${i}`} className={ATTACHMENT_CHIP}>
                    <FileText size={12} className="shrink-0 text-fg-muted" aria-hidden />
                    <span className="truncate">{d.fileName}</span>
                    <button
                      type="button"
                      aria-label={`Remove ${d.fileName}`}
                      // The "8 files at most" notice goes too, as for pictures.
                      onClick={() =>
                        setDraft((d) => ({ ...d, documents: d.documents.filter((_, j) => j !== i), filesCut: false }))
                      }
                      className={CHIP_REMOVE}
                    >
                      <X size={11} aria-hidden />
                    </button>
                  </span>
                ))}
                {audios.map((a) => (
                  <AudioChip
                    key={a.id}
                    audio={a}
                    onText={(words) => {
                      setDraft((d) => ({ ...d, audios: d.audios.filter((x) => x.id !== a.id) }));
                      placeSpoken(ref.current, words, setSpoken);
                      useDictate.getState().say("chat", DICTATE.checkIt);
                    }}
                    onProblem={(message) => setDraft((d) => ({ ...d, problem: message }))}
                    onRemove={() => setDraft((d) => ({ ...d, audios: d.audios.filter((x) => x.id !== a.id) }))}
                  />
                ))}
              </div>
            )}
            {/* [WW2 R2-22] What the box says about what was attached, or could not be: said
                politely, and always there (one that appears with its words is often not read).
                Empty, it takes no room: its gap above is taken back. */}
            <div data-composer-notices aria-live="polite" className="flex flex-col gap-1 px-1 text-xs empty:-mt-2">
              {draft.cut && <span className="text-warning">{COMPOSER_WORDS.tooManyPictures(MAX_IMAGES)}</span>}
              {draft.filesCut && <span className="text-warning">{COMPOSER_WORDS.tooManyFiles(MAX_DOCUMENTS)}</span>}
              {draft.problem && <span className="text-danger">{draft.problem}</span>}
              <DictateLine where="chat" />
              {picturesOff !== null && (
                <span id={reasonId} className="text-warning">
                  {picturesOff}
                </span>
              )}
              {queued !== null && (
                <span role="status" data-queued className="text-fg-muted">
                  {COMPOSER_WORDS.queued}
                </span>
              )}
              {unsent && queued === null && (
                <span data-queue-unsent className="text-warning">
                  {COMPOSER_WORDS.queueDropped}
                </span>
              )}
            </div>
            {/* [0.6.0 B6.1] Outside the polite live region so 5-second updates are not re-read. */}
            {queued !== null && loadLeft !== null && (
              <p data-load-left className="px-1 text-xs text-fg-muted">
                {CHAT_WORDS.wait.left(loadLeft)}
              </p>
            )}
            {chips.length > 0 && (
              <ul aria-label="Mentions" className="flex flex-wrap gap-1.5 px-1">
                {chips.map((c) => (
                  <li
                    key={c.label}
                    className={`${ATTACHMENT_CHIP} font-mono`}
                    title={c.kind === "file" ? c.input.path : `${c.kind} in ${c.input.path}`}
                  >
                    <AtSign size={11} className="shrink-0 text-accent" aria-hidden />
                    <span className="truncate">{c.label}</span>
                    <button
                      type="button"
                      aria-label={`Remove mention ${c.label}`}
                      onClick={() => removeChip(c.label)}
                      className={CHIP_REMOVE}
                    >
                      <X size={11} aria-hidden />
                    </button>
                  </li>
                ))}
              </ul>
            )}
            <label className="sr-only" htmlFor="composer">
              Message
            </label>
            <textarea
              id="composer"
              ref={ref}
              value={text}
              role="combobox"
              aria-autocomplete="list"
              aria-haspopup="listbox"
              aria-expanded={pickerOpen && hits.length > 0}
              aria-controls={pickerOpen && hits.length > 0 ? listId : undefined}
              aria-activedescendant={pickerOpen && hits.length > 0 ? optionId(listId, active) : undefined}
              readOnly={queued !== null}
              aria-readonly={queued !== null || undefined}
              onChange={(e) => {
                const value = e.target.value;
                setUnsent(false);
                // [0.4.0 B2] The line about words heard goes once the text is changed.
                if (useDictate.getState().notice?.where === "chat") useDictate.getState().dismissNotice();
                // A chip whose `@name` was deleted from the text is dropped.
                setDraft((d) => ({ ...d, text: value, chips: chipsInText(d.chips, value) }));
                track(value, e.target.selectionStart);
              }}
              onSelect={(e) => track(e.currentTarget.value, e.currentTarget.selectionStart)}
              onBlur={() => setPicking(null)}
              onPaste={(e) => {
                const files = [...e.clipboardData.files];
                if (files.length > 0) {
                  e.preventDefault();
                  void addFiles(files);
                }
              }}
              onKeyDown={(e) => {
                if (pickerOpen) {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setPicking(null);
                    return;
                  }
                  if (hits.length > 0) {
                    if (e.key === "ArrowDown") {
                      e.preventDefault();
                      setActive((a) => (a + 1) % hits.length);
                      return;
                    }
                    if (e.key === "ArrowUp") {
                      e.preventDefault();
                      setActive((a) => (a - 1 + hits.length) % hits.length);
                      return;
                    }
                    if ((e.key === "Enter" || e.key === "Tab") && !e.shiftKey && !e.nativeEvent.isComposing) {
                      e.preventDefault();
                      const hit = hits[active] ?? hits[0];
                      if (hit) choose(hit);
                      return;
                    }
                  }
                }
                if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  void submit();
                }
              }}
              // [0.3.0 C3] It grows with the text, also with a long line that wraps (as Studio's
              // prompt does), where the browser can size a field by its content; elsewhere it has
              // a row for each line written.
              rows={Math.min(8, Math.max(1, text.split("\n").length))}
              placeholder={props.disabledReason ?? props.holdReason ?? messagePlaceholder(workingFolderName)}
              className="field-sizing-content max-h-48 w-full resize-none bg-transparent px-1.5 py-1 text-[0.9375rem] leading-relaxed outline-none placeholder:text-fg-muted"
            />
            {dropped.notes.length > 0 && (
              <div className="flex items-start gap-2 px-1.5 text-xs text-fg-muted" aria-live="polite">
                <ul className="min-w-0 flex-1 space-y-1">
                  {dropped.notes.map((n, i) => (
                    <li key={`${n.path}-${i}`} className="flex flex-wrap items-center gap-x-2">
                      <span className="min-w-0 break-words">{dropNoteText(n)}</span>
                      {n.kind === "addFolder" && n === dropped.notes.find((x) => x.kind === "addFolder") && (
                        <button type="button" onClick={() => void dropped.addFolder()} className={DROP_NOTE_ACTION}>
                          Add a folder…
                        </button>
                      )}
                      {n.kind === "turnOn" && (
                        <button type="button" onClick={dropped.openTools} className={DROP_NOTE_ACTION}>
                          Open Tools panel
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
                <button type="button" aria-label="Dismiss" onClick={dropped.dismiss} className={DROP_NOTE_DISMISS}>
                  <X size={12} aria-hidden />
                </button>
              </div>
            )}
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                aria-label="Attach files"
                title={DICTATE.file.attachTitle}
                onClick={() => fileInput.current?.click()}
                className={`${BOX_CHIP} text-fg-muted hover:text-fg`}
              >
                <Paperclip size={16} aria-hidden />
                <span className={BOX_CHIP_WORD}>{COMPOSER_WORDS.attachWord}</span>
              </button>
              <input
                ref={fileInput}
                type="file"
                accept={[...IMAGE_TYPES, ...DOCUMENT_EXTENSIONS, ...AUDIO_EXTENSIONS].join(",")}
                multiple
                hidden
                onChange={(e) => {
                  if (e.target.files) void addFiles([...e.target.files]);
                  e.target.value = "";
                }}
              />
              <MicButton ref={micRef} where="chat" box={ref} setText={setSpoken} disabled={queued !== null} />
              <TalkButton disabled={queued !== null || sending} />
              {props.busy ? (
                <button
                  type="button"
                  // [WW2 R2-19] Stop and Send take each other's place: the message box keeps the
                  // keyboard's place, not the page.
                  onClick={() => {
                    ref.current?.focus();
                    props.onStop();
                  }}
                  className={`enter-fade ml-auto grid size-9 shrink-0 place-items-center rounded-full bg-danger text-danger-fg shadow-soft hover:bg-danger-hover ${FOCUS_RING}`}
                  aria-label="Stop"
                  title="Stop"
                >
                  <Square size={13} fill="currentColor" aria-hidden />
                </button>
              ) : queued !== null ? (
                <>
                  <Loader2 size={16} className="ml-auto animate-spin text-fg-muted" aria-hidden />
                  <button
                    type="button"
                    onClick={() => {
                      setQueued(null);
                      ref.current?.focus();
                    }}
                    className={`${COMPOSER_CHIP} px-3`}
                  >
                    {COMPOSER_WORDS.queuedCancel}
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  onClick={() => {
                    ref.current?.focus();
                    void submit();
                  }}
                  disabled={sendOff}
                  aria-busy={sending || undefined}
                  // No focus ring of its own: `.btn-primary`'s shadow would cover it, so it keeps
                  // the page's focus outline.
                  className="btn-primary ml-auto grid size-9 shrink-0 place-items-center rounded-full"
                  aria-label="Send"
                  aria-describedby={picturesOff !== null ? reasonId : undefined}
                  title={props.holdReason ? COMPOSER_WORDS.queuedSendTitle : "Send (Enter)"}
                >
                  {sending ? (
                    <Loader2 size={16} className="animate-spin" aria-hidden />
                  ) : (
                    <ArrowUp size={16} strokeWidth={2.5} aria-hidden />
                  )}
                </button>
              )}
            </div>
          </div>
        </div>
        {/* [0.5.0 B4.3] One line from 36rem of box width; under it, wrapped as in 0.3.0 P1. Where a
            reason blocks sending, a page under 28rem high leaves it out (0.5.0 E1.1). */}
        <p
          data-composer-hint
          className={`${BOX_HINT}${props.disabledReason ? " [@media(max-height:28rem)]:hidden" : ""}`}
        >
          {talking ? (
            <span title={hint} className={BOX_HINT_START}>
              {hint}
            </span>
          ) : (
            <>
              <span title={COMPOSER_WORDS.sendHint} className={BOX_HINT_START}>
                {COMPOSER_WORDS.sendHint}
              </span>{" "}
              <span data-approval-hint className={BOX_HINT_END}>
                · <ApprovalHint />
              </span>
            </>
          )}
        </p>
        <ComposerTip target={micRef} box={ref} quiet={boxHasSomething} />
      </div>
    </div>
  );
}
