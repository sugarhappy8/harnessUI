import {
  type Dispatch,
  type ReactNode,
  type SetStateAction,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  ArrowUp,
  AtSign,
  Binary,
  FileText,
  FolderPlus,
  GraduationCap,
  Loader2,
  Paperclip,
  Plug,
  Plus,
  Square,
  Terminal,
  UserRound,
  Wrench,
  X,
} from "lucide-react";
import type {
  DocumentInput,
  ImageInput,
  McpPromptInfo,
  McpResourceInfo,
  McpSendItem,
  MentionHit,
  MentionInput,
  SavedPrompt,
  SkillDto,
} from "../lib/types";
import { COMPOSE_IMAGES_EVENT, type ComposeImagesDetail } from "../lib/composeImages";
import * as ipc from "../lib/ipc";
import { CHAT_WORDS, COMPOSER_ACTION_WORDS, COMPOSER_WORDS, DICTATE, PERSONA_WORDS, SAVED_PROMPT_WORDS } from "../lib/words";
import { useLoadEta } from "../lib/useLoadEta";
import { toErrorInfo, useApp } from "../store/app";
import { useDictate } from "../store/dictate";
import { openToolsPanel } from "../store/header";
import { type FocusInputDetail, startPersona } from "../store/startPersona";
import { useTalk } from "../store/talk";
import {
  type Draft,
  draftOf,
  editDraft,
  editDraftById,
  holdDraft,
  releaseDraft,
  useDraft,
} from "../store/drafts";
import { ApprovalHint } from "./AllowAllButton";
import { Tip } from "./ui/Tip";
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
import { keyOf } from "./chat/keyOf";
import {
  type ComposerActionRow,
  composerActions,
  filterActions,
  isPersonaPrompt,
  removeSlashQuery,
  skillSentence,
  slashQueryAt,
} from "./composerActions";
import { ComposerTip } from "./ComposerTip";
import { type BlankField, FillBlanks } from "./FillBlanks";
import { chooseFolder, messagePlaceholder, useWorkingFolderName } from "./FolderChip";
import { type McpPreviewItem, McpPreviewPanel } from "./McpPreviewPanel";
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
import { DictateLine, MicButton, insertSpoken, placeSpoken, useDictateKeys } from "./MicButton";
import { fillBlanks, parseBlanks } from "./settings/blanks";
import { SlashMenu, slashOptionId } from "./SlashMenu";
import { COMPOSER_CHIP } from "./studio/styles";
import { TalkButton } from "./talk/TalkButton";
import { TalkPanel, talkHint, type ChatFix } from "./talk/TalkPanel";
import { MenuButton, MenuItem, MenuSub } from "./ui/MenuButton";
import { ignoreHeldKeys } from "./ui/heldKeys";
import { runGlint } from "./light/glint";
import { DropVeil, useFilesOver } from "./light/DropVeil";
import { ListMotion } from "./light/ListMotion";
import { WorkingRing } from "./light/Marks";
import { useGlide } from "./light/useGlide";
import { FOCUS_RING } from "./ui/styles";

/** Reads an optional IPC function without tripping Vitest's strict partial-mock proxy. */
function ipcFn<K extends keyof typeof ipc>(name: K): (typeof ipc)[K] | null {
  try {
    const fn = ipc[name];
    return typeof fn === "function" ? fn : null;
  } catch {
    return null;
  }
}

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
/** Wait after a keystroke before asking MCP servers for resources. */
const MCP_RESOURCE_DELAY_MS = 200;
/** Wait before asking again while the folders are still being indexed. */
const INDEXING_RETRY_MS = 400;

import {
  DOCUMENT_EXTENSIONS,
  IMAGE_TYPES,
  MAX_DOCUMENTS,
  MAX_IMAGES,
  type SentDraft as Sent,
  isPicture,
  messageOf,
  readDocument,
  readImage,
  readOnes,
  withDocuments,
  withPictures,
  withoutSent,
} from "./composer/attachments";
import { REVERSE_WORKFLOWS } from "./composer/reverseWorkflows";

export { readImage };

/** Pending FillBlanks modal for either a saved prompt or an MCP prompt with arguments. */
type PendingFill =
  | {
      kind: "saved";
      prompt: SavedPrompt;
      isPersona: boolean;
      fields: BlankField[];
      insertAt: number;
    }
  | {
      kind: "mcp";
      prompt: McpPromptInfo;
      fields: BlankField[];
    };

export function Composer(props: {
  busy: boolean;
  disabledReason: string | null;
  /** [0.4.0 A3] Why a message cannot go yet but will: the model is loading. Send is on and the
   *  message waits in the box, sent once this is null (cancelled by Don't send, by opening
   *  another chat, or, when `disabledReason` takes its place, kept in the box with a note).
   *  `disabledReason` still blocks. */
  holdReason?: string | null;
  /** [0.6.5 D3.2] Set after an idle unload: pressing Send loads the chat's model and holds the
   *  message until the load finishes (using the same queue as `holdReason`). Answers whether the
   *  model is loaded (or loading) once the load has ended: with false the message stays in the
   *  box, not sent, and the box says so. */
  onWakeBeforeSend?: (() => Promise<boolean> | void) | null;
  /** [0.6.5 D3.2] Muted line shown under the box after an idle unload. */
  idleUnloadHint?: string | null;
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
  onSend: (
    text: string,
    images: ImageInput[],
    documents: DocumentInput[],
    mentions: MentionInput[],
    mcpItems?: McpSendItem[],
  ) => Promise<boolean>;
  onStop: () => void;
  /** [0.4.1 T5] What the talk panel offers for the chat model while Talk needs one, as the
   *  reason this box cannot send says (see `ChatFix`). */
  talkChatFix?: ChatFix;
  /** [0.7.0 B10] Content drawn directly below the hint line (e.g., starter chips on empty page). */
  below?: ReactNode;
}) {
  const chatId = props.chatId ?? null;
  // [0.0.6 item 7] The placeholder names the working folder when there is one.
  const workingFolderName = useWorkingFolderName(chatId);
  const modelOptions = useApp((s) => s.modelOptions);
  const modelLabels = useMemo(() => {
    const map = new Map<string, string>();
    for (const m of modelOptions) map.set(m.ref, m.friendlyName || m.label);
    return map;
  }, [modelOptions]);
  // [0.3.0 F3] The open chat's own draft. A change made here and now is this chat's (`setDraft`);
  // one that comes later (a file read, the app's answer to a send) names the draft it was made
  // for (`editDraftById`), since another chat may be open by then, or the first screen's draft
  // may have gone to the chat made for it.
  const draft = useDraft(chatId);
  const { text, images, documents, chips, mcpItems, audios } = draft;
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
  // `refused`: the load asked for by Send ended without the model.
  const [queued, setQueued] = useState<{ chatId: number | null; fired: boolean; refused?: boolean } | null>(null);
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
  // [1.1.0 V6] What the "+" menu's Tools… does once the menu is gone: the menu gives the focus back
  // as it closes, and the Tools panel, opened sooner, closed again at that.
  const afterPlus = useRef<(() => void) | null>(null);
  const boxHasSomething = text !== "" || images.length + documents.length + audios.length + mcpItems.length > 0;
  // Mentions: the picker while an `@` is typed.
  const [picking, setPicking] = useState<{ start: number; query: string } | null>(null);
  const [hits, setHits] = useState<MentionHit[]>([]);
  const [mcpResources, setMcpResources] = useState<McpResourceInfo[]>([]);
  const [indexing, setIndexing] = useState(false);
  const [active, setActive] = useState(0);
  // [0.6.5 B14/C5] The "+" menu and "/" list state.
  const [plusOpen, setPlusOpen] = useState(false);
  const [slash, setSlash] = useState<{ start: number; query: string } | null>(null);
  const [slashActive, setSlashActive] = useState(0);
  const [skills, setSkills] = useState<SkillDto[]>([]);
  const [skillsOn, setSkillsOn] = useState(true);
  const [reverseOn, setReverseOn] = useState(false);
  const [savedPrompts, setSavedPrompts] = useState<SavedPrompt[]>([]);
  const [mcpPrompts, setMcpPrompts] = useState<McpPromptInfo[]>([]);
  const [pendingFill, setPendingFill] = useState<PendingFill | null>(null);
  const [fillBusy, setFillBusy] = useState(false);
  const [fillError, setFillError] = useState<string | null>(null);
  const [mcpPreview, setMcpPreview] = useState<McpPreviewItem | null>(null);
  // [0.3.0 F3] A message is on its way: its mentions are being checked, or the app has not
  // said yet whether it takes it. Nothing more is sent meanwhile.
  const [sending, setSending] = useState(false);
  // Another chat opened while the message waited: the queue is cancelled, and the message stays
  // in its own chat's box. The hold ended in a refusal (the model failed to load): nothing is
  // sent, and the box says so. Otherwise the message goes (`fired`).
  if (queued && queued.chatId !== chatId) setQueued(null);
  else if (queued?.refused && !queued.fired) {
    setQueued(null);
    setUnsent(true);
  } else if (queued && !queued.fired && !props.holdReason && !props.onWakeBeforeSend) {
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
    setMcpResources([]);
    setIndexing(false);
    setActive(0);
    setSlash(null);
    setSlashActive(0);
    setMcpPreview(null);
    // So does the dialog that asks for a prompt's blanks: its text was for the other chat's box.
    setPendingFill(null);
    setFillBusy(false);
    setFillError(null);
  }
  // The chat the box shows now, for what is decided after a wait (see `submit`).
  const shownNow = useRef(chatId);
  useLayoutEffect(() => {
    shownNow.current = chatId;
  }, [chatId]);
  const listId = useId();
  const slashListId = useId();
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
  const slashOpen = slash !== null;
  const visibleMcpResources = pickerOpen ? mcpResources : [];
  const totalMentions = hits.length + visibleMcpResources.length;

  const allSlashRows = useMemo(
    () =>
      composerActions({
        skills,
        skillsOn,
        reverseOn,
        savedPrompts,
        mcpPrompts,
        modelLabels,
      }),
    [skills, skillsOn, reverseOn, savedPrompts, mcpPrompts, modelLabels],
  );
  const filteredSlashRows = useMemo(
    () => (slash ? filterActions(allSlashRows, slash.query) : []),
    [allSlashRows, slash],
  );
  const clampedSlashActive = Math.min(slashActive, Math.max(0, filteredSlashRows.length - 1));
  const clampedActive = Math.min(active, Math.max(0, totalMentions - 1));
  const enabledSkills = useMemo(() => skills.filter((s) => s.enabled), [skills]);
  const personas = useMemo(() => savedPrompts.filter(isPersonaPrompt), [savedPrompts]);

  const toolsReqRef = useRef(0);
  const previewReqRef = useRef(0);
  const pendingFillRef = useRef(pendingFill);
  useEffect(() => {
    pendingFillRef.current = pendingFill;
  }, [pendingFill]);

  // Loads skills and whether `load_skill` / `reverse` tools are enabled for this chat (on menu or "/" open).
  const loadSkillSources = useCallback(() => {
    const req = ++toolsReqRef.current;
    const reqChatId = chatId;
    const listSkills = ipcFn("listSkills");
    if (listSkills) {
      listSkills()
        .then((list) => {
          if (req === toolsReqRef.current && shownNow.current === reqChatId) setSkills(list.skills);
        })
        .catch(() => undefined);
    }
    const listChatTools = ipcFn("listChatTools");
    const listPromptTools = ipcFn("listPromptTools");
    const applyTools = (tools: Awaited<ReturnType<typeof ipc.listChatTools>>) => {
      if (req !== toolsReqRef.current || shownNow.current !== reqChatId) return;
      const loadSkill = tools.find((t) => t.exposed === "load_skill" || t.original === "load_skill");
      setSkillsOn(loadSkill ? loadSkill.enabledInChat && loadSkill.available : true);
      const openBin = tools.find(
        (t) => t.server === "reverse" && (t.exposed === "open_binary" || t.original === "open_binary"),
      );
      setReverseOn(Boolean(openBin && openBin.enabledInChat && openBin.available));
    };
    if (chatId !== null && listChatTools) {
      listChatTools(chatId).then(applyTools).catch(() => undefined);
    } else if (listPromptTools) {
      listPromptTools().then(applyTools).catch(() => undefined);
    }
  }, [chatId]);

  // [1.1.0 V6] The saved prompts, for the "/" list and the "+" menu's personas.
  const loadSavedPrompts = useCallback(() => {
    ipcFn("listSavedPrompts")?.().then(setSavedPrompts).catch(() => undefined);
  }, []);

  // Loads saved prompts and (without blocking) MCP prompts whenever the "/" list opens.
  useEffect(() => {
    if (!slashOpen) return;
    loadSkillSources();
    loadSavedPrompts();
    let alive = true;
    const listMcpPrompts = ipcFn("listMcpPrompts");
    if (listMcpPrompts) {
      listMcpPrompts()
        .then((list) => {
          if (alive) setMcpPrompts(list);
        })
        .catch(() => {
          if (alive) setMcpPrompts([]);
        });
    }
    return () => {
      alive = false;
    };
  }, [slashOpen, loadSkillSources, loadSavedPrompts]);

  // Search as the query changes; ask again while the folders are still being indexed.
  useEffect(() => {
    if (!picking) return;
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ask = (delay: number) => {
      timer = setTimeout(() => {
        ipc
          .searchMentions(chatId, picking.query, 20)
          .then((found) => {
            if (!alive) return;
            setHits(found.hits);
            setIndexing(found.indexing);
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

  // [0.6.5 C5.3c] Fetch MCP resources under "@" after 200 ms debounce; drop stale answers.
  useEffect(() => {
    const listMcpResources = ipcFn("listMcpResources");
    if (!picking || !listMcpResources) return;
    let alive = true;
    const query = picking.query;
    const timer = setTimeout(() => {
      listMcpResources(query)
        .then((list) => {
          if (alive) setMcpResources(list);
        })
        .catch(() => {
          if (alive) setMcpResources([]);
        });
    }, MCP_RESOURCE_DELAY_MS);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [picking]);

  /** Opens, updates or closes the "@" and "/" pickers for the text and caret now in the box. */
  function track(value: string, caret: number) {
    const foundSlash = slashQueryAt(value, caret);
    setSlash((old) =>
      foundSlash && old && old.start === foundSlash.start && old.query === foundSlash.query ? old : foundSlash,
    );
    if (!foundSlash) setSlashActive(0);

    const found = foundSlash ? null : mentionQueryAt(value, caret);
    setPicking((old) => (found && old && old.start === found.start && old.query === found.query ? old : found));
    if (!found) {
      setHits([]);
      setMcpResources([]);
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
    setMcpResources([]);
    setActive(0);
    requestAnimationFrame(() => {
      box.focus();
      box.setSelectionRange(next.caret, next.caret);
    });
  }

  function chooseMcpResource(resource: McpResourceInfo) {
    const box = ref.current;
    if (picking && box) {
      const caret = box.selectionStart;
      const before = text.slice(0, picking.start);
      const after = text.slice(caret);
      const nextText = before + after;
      setDraft((d) => ({ ...d, text: nextText, chips: chipsInText(d.chips, nextText) }));
    }
    setPicking(null);
    setHits([]);
    setMcpResources([]);
    setActive(0);
    const previewMcpResource = ipcFn("previewMcpResource");
    if (!previewMcpResource) return;
    const req = ++previewReqRef.current;
    const reqChatId = chatId;
    previewMcpResource(resource.server, resource.uri)
      .then((preview) => {
        if (req !== previewReqRef.current || shownNow.current !== reqChatId) return;
        setMcpPreview({
          previewId: preview.previewId,
          server: preview.server,
          kind: "resource",
          name: preview.name || resource.name || resource.uri,
          text: preview.text,
          truncated: preview.truncated,
        });
      })
      .catch((err) => {
        if (req !== previewReqRef.current || shownNow.current !== reqChatId) return;
        setDraft((d) => ({ ...d, problem: messageOf(err) }));
      });
  }

  function removeChip(label: string) {
    setDraft((d) => ({ ...d, chips: d.chips.filter((c) => c.label !== label), text: removeToken(d.text, label) }));
  }

  function removeMcpItem(previewId: string) {
    setDraft((d) => ({ ...d, mcpItems: d.mcpItems.filter((m) => m.previewId !== previewId) }));
  }

  function insertSkill(name: string) {
    const prefix = skillSentence(name);
    let caretTo = prefix.length;
    setDraft((d) => {
      const nextText = d.text.startsWith(prefix) ? d.text : prefix + d.text;
      caretTo = prefix.length;
      return { ...d, text: nextText };
    });
    requestAnimationFrame(() => {
      const box = ref.current;
      if (!box) return;
      box.focus();
      box.setSelectionRange(caretTo, caretTo);
    });
  }

  /** Does `act` for the open chat. On the first screen (no chat open) the chat is made first, as
   *  the first Send makes it, taking what is written here, and `act` runs once it is drawn: its
   *  Tools panel and its instructions are there only then. */
  function withChat(act: (id: number) => void) {
    if (chatId !== null) {
      act(chatId);
      return;
    }
    useApp
      .getState()
      .newChat()
      .then(() => {
        const id = useApp.getState().activeChatId;
        if (id !== null) requestAnimationFrame(() => act(id));
      })
      .catch((e: unknown) => useApp.getState().showError(toErrorInfo(e)));
  }

  function triggerAddFolder() {
    // Approved strictly for this chat (never null, which would approve for every chat).
    withChat(chooseFolder);
  }

  function triggerTools() {
    withChat(() => openToolsPanel());
  }

  function triggerInstructions() {
    withChat((id) => window.dispatchEvent(new CustomEvent("app:open-chat-instructions", { detail: id })));
  }

  function applySavedPrompt(
    prompt: SavedPrompt,
    isPersona: boolean,
    filledText: string,
    insertAt: number,
  ) {
    if (isPersona) {
      void startPersona(prompt, filledText);
      return;
    }
    const nextCaret = insertAt + filledText.length;
    // Into the box's text as it is now: words can have come into it while the blanks were filled.
    setDraft((d) => {
      const nextText = d.text.slice(0, insertAt) + filledText + d.text.slice(insertAt);
      return { ...d, text: nextText, chips: chipsInText(d.chips, nextText) };
    });
    requestAnimationFrame(() => {
      const box = ref.current;
      if (!box) return;
      box.focus();
      box.setSelectionRange(nextCaret, nextCaret);
    });
  }

  /** [1.1.0 V6] A saved prompt chosen from "/" or "+": its blanks are asked for first, then it is
   *  written at `insertAt`, or, a persona, starts its chat. */
  function takeSavedPrompt(prompt: SavedPrompt, isPersona: boolean, insertAt: number) {
    const parsed = parseBlanks(prompt.text);
    if (parsed.ok && parsed.blanks.length > 0) {
      setFillError(null);
      setPendingFill({
        kind: "saved",
        prompt,
        isPersona,
        fields: parsed.blanks.map((name) => ({ name, required: true })),
        insertAt,
      });
      return;
    }
    applySavedPrompt(prompt, isPersona, fillBlanks(prompt.text, {}), insertAt);
  }

  function requestMcpPromptPreview(prompt: McpPromptInfo, args: Record<string, string>) {
    const previewMcpPrompt = ipcFn("previewMcpPrompt");
    if (!previewMcpPrompt) return;
    const req = ++previewReqRef.current;
    const reqChatId = chatId;
    setFillBusy(true);
    setFillError(null);
    previewMcpPrompt(prompt.server, prompt.name, args)
      .then((preview) => {
        if (req !== previewReqRef.current || shownNow.current !== reqChatId) return;
        setPendingFill(null);
        setMcpPreview({
          previewId: preview.previewId,
          server: preview.server,
          kind: "prompt",
          name: preview.name || prompt.title || prompt.name,
          text: preview.text,
          truncated: preview.truncated,
        });
      })
      .catch((err) => {
        if (req !== previewReqRef.current || shownNow.current !== reqChatId) return;
        if (pendingFillRef.current) {
          setFillError(messageOf(err));
        } else {
          setDraft((d) => ({ ...d, problem: messageOf(err) }));
        }
      })
      .finally(() => {
        if (req === previewReqRef.current) setFillBusy(false);
      });
  }

  function chooseSlashRow(row: ComposerActionRow) {
    // [1.1.0 V5] The Enter that chose the row can still be held as its dialog opens on a button.
    ignoreHeldKeys();
    const box = ref.current;
    const caret = box?.selectionStart ?? text.length;
    const removed = slash ? removeSlashQuery(text, slash.start, caret) : { text, caret };
    setSlash(null);
    setSlashActive(0);

    // Always strip the typed `/query` before running the action.
    if (slash) {
      setDraft((d) => ({ ...d, text: removed.text, chips: chipsInText(d.chips, removed.text) }));
    }

    switch (row.action.kind) {
      case "attach":
        fileInput.current?.click();
        return;
      case "folder":
        triggerAddFolder();
        return;
      case "tools":
        triggerTools();
        return;
      case "instructions":
        triggerInstructions();
        return;
      case "skill": {
        const prefix = skillSentence(row.action.skill.name);
        const nextText = removed.text.startsWith(prefix) ? removed.text : prefix + removed.text;
        setDraft((d) => ({ ...d, text: nextText, chips: chipsInText(d.chips, nextText) }));
        requestAnimationFrame(() => {
          const b = ref.current;
          if (!b) return;
          b.focus();
          b.setSelectionRange(prefix.length, prefix.length);
        });
        return;
      }
      case "reverseWorkflow": {
        const prompt = row.action.prompt;
        const nextText = removed.text.slice(0, removed.caret) + prompt + removed.text.slice(removed.caret);
        const nextCaret = removed.caret + prompt.length;
        setDraft((d) => ({ ...d, text: nextText, chips: chipsInText(d.chips, nextText) }));
        requestAnimationFrame(() => {
          const b = ref.current;
          if (!b) return;
          b.focus();
          b.setSelectionRange(nextCaret, nextCaret);
        });
        return;
      }
      case "prompt":
        takeSavedPrompt(row.action.prompt, row.action.isPersona, removed.caret);
        return;
      case "mcp": {
        const { prompt } = row.action;
        if (prompt.arguments.length > 0) {
          setFillError(null);
          setPendingFill({
            kind: "mcp",
            prompt,
            fields: prompt.arguments.map((a) => ({
              name: a.name,
              description: a.description,
              required: a.required,
            })),
          });
          return;
        }
        requestMcpPromptPreview(prompt, {});
        return;
      }
    }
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

  /** The words of the audio file `audioId` of the draft `id`, which can come after another chat was
   *  opened: at the caret when the box shows that draft, else at the end of its own text. */
  function placeAudioWords(id: number, audioId: number, words: string) {
    const write = (change: (text: string) => string) =>
      editDraftById(id, (d) => {
        const value = change(d.text);
        return { ...d, audios: d.audios.filter((x) => x.id !== audioId), text: value, chips: chipsInText(d.chips, value) };
      });
    const box = ref.current;
    if (box === null || draftOf(shownNow.current).id !== id) {
      write((old) => insertSpoken(old, old.length, old.length, words).value);
      return;
    }
    placeSpoken(box, words, (value) => {
      write(() => value);
      // As `setSpoken`: a message that waits does not go with words nobody has checked.
      setQueued((q) => (q && !q.fired ? null : q));
      setUnsent(false);
    });
    useDictate.getState().say("chat", DICTATE.checkIt);
  }

  /** The last suggestion `app:compose` put in the box by itself. */
  const composed = useRef<string | null>(null);
  // In a layout effect: a chat made a moment ago (Studio's *Send to chat* with no chat open)
  // is the one the pictures go to, as soon as the box shows it.
  useLayoutEffect(() => {
    function onFocus(event: Event) {
      const box = ref.current;
      if (!box) return;
      box.focus();
      // [1.1.0 V6] A persona's chat asks for the caret after its words (startPersona).
      if ((event as CustomEvent<FocusInputDetail | null>).detail?.caretAtEnd) {
        box.setSelectionRange(box.value.length, box.value.length);
      }
    }
    // A suggestion was chosen on the welcome screen: write it into the box, send nothing.
    function onCompose(event: Event) {
      const detail: unknown = (event as CustomEvent<unknown>).detail;
      // [0.4.1 T5] Not into the box hidden while Talk is on.
      if (typeof detail !== "string" || useTalk.getState().phase !== "off") return;
      // After what is written already, which stays; a suggestion put here a moment ago and not
      // changed since gives way to the next one.
      let next = detail;
      setText((old) => {
        next = old.trim() === "" || old === composed.current ? detail : `${old.trimEnd()}\n\n${detail}`;
        return next;
      });
      composed.current = next === detail ? detail : null;
      requestAnimationFrame(() => {
        const box = ref.current;
        if (!box) return;
        box.focus();
        box.setSelectionRange(next.length, next.length);
      });
    }
    // [0.6.5 B14.3] "What can this chat do?" focuses the box; when empty, writes "/" and opens the list.
    function onOpenSlash() {
      if (useTalk.getState().phase !== "off") return;
      let openedEmpty = false;
      setDraft((d) => {
        if (d.text === "") {
          openedEmpty = true;
          return { ...d, text: "/" };
        }
        return d;
      });
      if (openedEmpty) {
        setSlash({ start: 0, query: "" });
        setSlashActive(0);
      }
      requestAnimationFrame(() => {
        const box = ref.current;
        if (!box) return;
        box.focus();
        if (openedEmpty) box.setSelectionRange(1, 1);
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
    window.addEventListener("app:open-slash", onOpenSlash);
    window.addEventListener(COMPOSE_IMAGES_EVENT, onComposeImages);
    return () => {
      window.removeEventListener("app:focus-input", onFocus);
      window.removeEventListener("app:compose", onCompose);
      window.removeEventListener("app:open-slash", onOpenSlash);
      window.removeEventListener(COMPOSE_IMAGES_EVENT, onComposeImages);
    };
  }, [setDraft, setText]);

  // The box glides here from the middle of the home page, and a glint runs along it as a message
  // leaves it (styles/light.css).
  const boxRef = useRef<HTMLDivElement>(null);
  const glintRef = useRef<HTMLSpanElement>(null);
  useGlide(boxRef, "message-box");
  const cardRef = useRef<HTMLDivElement>(null);
  // What is attached, and what is mentioned: each comes in and goes by itself.
  const attachedRef = useRef<HTMLDivElement>(null);
  const mentionedRef = useRef<HTMLUListElement>(null);
  const filesOver = useFilesOver(cardRef, talking);

  async function submit() {
    // Whatever stopped this message from going, the box is not left waiting for it.
    setQueued(null);
    const t = text.trim();
    if (
      (!t && images.length === 0 && documents.length === 0 && mcpItems.length === 0) ||
      props.busy ||
      props.disabledReason ||
      sending
    ) {
      return;
    }
    if (picturesOff !== null) return;
    if (props.holdReason) {
      setUnsent(false);
      setQueued({ chatId, fired: false });
      return;
    }
    if (props.onWakeBeforeSend) {
      setUnsent(false);
      const waits = { chatId, fired: false };
      setQueued(waits);
      Promise.resolve(props.onWakeBeforeSend())
        .catch(() => false)
        .then((loaded) => {
          // The load ended without the model: nothing else would tell the box to stop waiting.
          if (loaded === false) setQueued((q) => (q === waits ? { ...q, refused: true } : q));
        });
      return;
    }
    // Only chips whose `@name` is still in the text are sent.
    const mentions = chipsInText(chips, t).map((c) => c.input);
    const sent: Sent = { text, images, documents, mcpItems };
    // The draft the message is taken from: the app's answer may come after another chat was
    // opened, or after this chat (the first screen's) got its id.
    const id = draft.id;
    setSending(true);
    runGlint(glintRef.current);
    setPicking(null);
    setSlash(null);
    try {
      if (mentions.length > 0 && chatId !== null) {
        // Checked first, so a mention that cannot be read says why here.
        try {
          const checks = await ipc.resolveMentions(chatId, mentions);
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
      // [0.6.5 C5.3c] When only MCP items are attached with an empty box, send the default sentence.
      const sendText =
        !t && mcpItems.length > 0 && images.length === 0 && documents.length === 0
          ? COMPOSER_ACTION_WORDS.defaultMcpMessage
          : t;
      // [0.3.0 F3] The box is emptied only once the app has taken the message: one it refuses
      // (the chat shows why) stays as it was written, with everything attached.
      const taken =
        mcpItems.length > 0
          ? await props.onSend(
              sendText,
              images,
              documents,
              mentions,
              mcpItems.map((m) => ({ previewId: m.previewId })),
            )
          : await props.onSend(sendText, images, documents, mentions);
      if (!taken) return;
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
    (!text.trim() && images.length === 0 && documents.length === 0 && mcpItems.length === 0) ||
    props.disabledReason !== null ||
    picturesOff !== null ||
    sending;

  const activeListboxId =
    slashOpen && filteredSlashRows.length > 0
      ? slashListId
      : pickerOpen && totalMentions > 0
        ? listId
        : undefined;
  const activeDescendantId =
    slashOpen && filteredSlashRows.length > 0
      ? slashOptionId(slashListId, clampedSlashActive)
      : pickerOpen && totalMentions > 0
        ? optionId(listId, clampedActive)
        : undefined;

  return (
    <div
      // The update box under the header ends above this (UpdateBox.tsx).
      ref={boxRef}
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
        {mcpPreview && (
          <McpPreviewPanel
            item={mcpPreview}
            onCancel={() => setMcpPreview(null)}
            onAttach={() => {
              const item = mcpPreview;
              setDraft((d) => ({
                ...d,
                mcpItems: d.mcpItems.some((m) => m.previewId === item.previewId)
                  ? d.mcpItems
                  : [
                      ...d.mcpItems,
                      {
                        previewId: item.previewId,
                        server: item.server,
                        kind: item.kind,
                        name: item.name,
                      },
                    ],
              }));
              setMcpPreview(null);
              requestAnimationFrame(() => ref.current?.focus());
            }}
          />
        )}
        {slashOpen && (
          <SlashMenu
            id={slashListId}
            rows={filteredSlashRows}
            active={clampedSlashActive}
            onChoose={chooseSlashRow}
            onHover={setSlashActive}
          />
        )}
        {!slashOpen && pickerOpen && (
          <MentionPicker
            id={listId}
            hits={hits}
            mcpResources={visibleMcpResources}
            active={clampedActive}
            indexing={indexing}
            onChoose={choose}
            onChooseResource={chooseMcpResource}
            onHover={setActive}
          />
        )}
        {/* [0.3.0 C3] One card in two rows, as Studio's composer: what is attached and the text,
            then the buttons. It reads (and tabs) in the order it is seen. */}
        <div ref={cardRef} className="composer flex flex-col gap-2 rounded-2xl p-2.5">
          <span ref={glintRef} aria-hidden className="glint" />
          <DropVeil over={filesOver} label={COMPOSER_WORDS.dropHere} />
          {talking && <TalkPanel chatFix={props.talkChatFix} />}
          {/* `contents`: the box's parts are the card's own rows, as if this were not here. */}
          <div data-composer-box hidden={talking} className={talking ? "hidden" : "contents"}>
            {(images.length > 0 || documents.length > 0 || audios.length > 0) && (
              <div
                ref={attachedRef}
                role="group"
                aria-label={COMPOSER_WORDS.attachments}
                className="enter-fade relative flex flex-wrap items-center gap-2 px-1 pt-1.5"
              >
                {images.map((img, i) => (
                  <div key={keyOf(img)} data-item={keyOf(img)} className="relative">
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
                  <span key={keyOf(d)} data-item={keyOf(d)} className={ATTACHMENT_CHIP}>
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
                    onText={(words) => placeAudioWords(draft.id, a.id, words)}
                    onProblem={(message) => editDraftById(draft.id, (d) => ({ ...d, problem: message }))}
                    onRemove={() => setDraft((d) => ({ ...d, audios: d.audios.filter((x) => x.id !== a.id) }))}
                  />
                ))}
              </div>
            )}
            {/* The first ones come with their row; after that each comes, goes and makes room by itself. */}
            <ListMotion
              list={attachedRef}
              items={[...images.map(keyOf), ...documents.map(keyOf), ...audios.map((a) => `audio-${a.id}`)]}
            />
            {/* [WW2 R2-22] What the box says about what was attached, or could not be: said
                politely, and always there (one that appears with its words is often not read).
                Empty, it takes no room: its gap above is taken back. */}
            <div data-composer-notices aria-live="polite" className="flex flex-col gap-1 px-1 text-xs empty:-mt-2">
              {draft.cut && <span className="enter-fade text-warning">{COMPOSER_WORDS.tooManyPictures(MAX_IMAGES)}</span>}
              {draft.filesCut && <span className="enter-fade text-warning">{COMPOSER_WORDS.tooManyFiles(MAX_DOCUMENTS)}</span>}
              {draft.problem && <span className="enter-fade text-danger">{draft.problem}</span>}
              <DictateLine where="chat" />
              {picturesOff !== null && (
                <span id={reasonId} className="enter-fade text-warning">
                  {picturesOff}
                </span>
              )}
              {queued !== null && (
                <span role="status" data-queued className="enter-fade text-fg-muted">
                  {COMPOSER_WORDS.queued}
                </span>
              )}
              {unsent && queued === null && (
                <span data-queue-unsent className="enter-fade text-warning">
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
            {(chips.length > 0 || mcpItems.length > 0) && (
              <ul ref={mentionedRef} aria-label="Mentions" className="enter-fade relative flex flex-wrap gap-1.5 px-1">
                {chips.map((c) => (
                  <li
                    key={c.label}
                    data-item={c.label}
                    className={`${ATTACHMENT_CHIP} font-mono`}
                    title={c.kind === "file" ? c.input.path : `${c.kind} in ${c.input.path}`} // title: shows the whole cut-off name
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
                {mcpItems.map((m) => (
                  <li
                    key={m.previewId}
                    data-item={m.previewId}
                    data-mcp-chip={m.previewId}
                    className={ATTACHMENT_CHIP}
                  >
                    <Plug size={11} className="shrink-0 text-accent" aria-hidden />
                    <Tip content={SAVED_PROMPT_WORDS.mcpFromOutside(m.server)}>
                      <span tabIndex={0} className="truncate rounded-sm">
                        {m.name}
                      </span>
                    </Tip>
                    <span className="shrink-0 text-fg-muted">{m.server}</span>
                    <button
                      type="button"
                      aria-label={`Remove ${m.name}`}
                      onClick={() => removeMcpItem(m.previewId)}
                      className={CHIP_REMOVE}
                    >
                      <X size={11} aria-hidden />
                    </button>
                  </li>
                ))}
              </ul>
            )}
            <ListMotion list={mentionedRef} items={[...chips.map((c) => c.label), ...mcpItems.map((m) => m.previewId)]} />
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
              aria-expanded={activeListboxId !== undefined}
              aria-controls={activeListboxId}
              aria-activedescendant={activeDescendantId}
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
              onBlur={() => {
                setPicking(null);
                setSlash(null);
              }}
              onPaste={(e) => {
                const files = [...e.clipboardData.files];
                if (files.length > 0) {
                  e.preventDefault();
                  void addFiles(files);
                }
              }}
              onKeyDown={(e) => {
                // Enter that accepts an input method's word is not Send. In WebKit the composition
                // has ended by then, and only the key's code (229) tells.
                if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
                if (slashOpen) {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setSlash(null);
                    return;
                  }
                  if (filteredSlashRows.length > 0) {
                    if (e.key === "ArrowDown") {
                      e.preventDefault();
                      setSlashActive((a) => (a + 1) % filteredSlashRows.length);
                      return;
                    }
                    if (e.key === "ArrowUp") {
                      e.preventDefault();
                      setSlashActive((a) => (a - 1 + filteredSlashRows.length) % filteredSlashRows.length);
                      return;
                    }
                    if ((e.key === "Enter" || e.key === "Tab") && !e.shiftKey) {
                      e.preventDefault();
                      const row = filteredSlashRows[clampedSlashActive] ?? filteredSlashRows[0];
                      if (row) chooseSlashRow(row);
                      return;
                    }
                  }
                }
                if (pickerOpen) {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setPicking(null);
                    return;
                  }
                  if (totalMentions > 0) {
                    if (e.key === "ArrowDown") {
                      e.preventDefault();
                      setActive((a) => (a + 1) % totalMentions);
                      return;
                    }
                    if (e.key === "ArrowUp") {
                      e.preventDefault();
                      setActive((a) => (a - 1 + totalMentions) % totalMentions);
                      return;
                    }
                    if ((e.key === "Enter" || e.key === "Tab") && !e.shiftKey) {
                      e.preventDefault();
                      if (clampedActive < hits.length) {
                        const hit = hits[clampedActive] ?? hits[0];
                        if (hit) choose(hit);
                      } else {
                        const res = visibleMcpResources[clampedActive - hits.length];
                        if (res) chooseMcpResource(res);
                      }
                      return;
                    }
                  }
                }
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  // [1.1.0 V6] Not one still held: what it chose (a persona, a saved prompt) can put
                  // the keyboard here, with words nobody has sent.
                  if (!e.repeat) void submit();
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
                        <>
                          <button
                            type="button"
                            onClick={() => {
                              const inChat = chatId;
                              void dropped.enableReverse().then((on) => {
                                if (on && shownNow.current === inChat) setReverseOn(true);
                              });
                            }}
                            className={`${DROP_NOTE_ACTION} font-medium`}
                          >
                            Turn on Reverse engineering
                          </button>
                          <button type="button" onClick={dropped.openTools} className={DROP_NOTE_ACTION}>
                            Open Tools panel
                          </button>
                        </>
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
              <MenuButton
                label={COMPOSER_ACTION_WORDS.addLabel}
                title={COMPOSER_ACTION_WORDS.addLabel}
                side="top"
                align="start"
                open={plusOpen}
                onOpenChange={(open) => {
                  setPlusOpen(open);
                  if (open) {
                    loadSkillSources();
                    loadSavedPrompts();
                  }
                }}
                onCloseAutoFocus={(e) => {
                  const next = afterPlus.current;
                  afterPlus.current = null;
                  if (!next) return;
                  e.preventDefault();
                  next();
                }}
                className={`${BOX_CHIP} text-fg-muted hover:text-fg`}
                contentClassName="max-h-72 overflow-y-auto"
                trigger={
                  <>
                    <Plus size={16} aria-hidden />
                    <span className={BOX_CHIP_WORD}>{COMPOSER_ACTION_WORDS.addWord}</span>
                  </>
                }
              >
                <MenuItem onSelect={() => fileInput.current?.click()}>
                  <Paperclip size={14} className="shrink-0 text-fg-muted" aria-hidden />
                  <span>{COMPOSER_ACTION_WORDS.attach}</span>
                </MenuItem>
                <MenuItem onSelect={triggerAddFolder}>
                  <FolderPlus size={14} className="shrink-0 text-fg-muted" aria-hidden />
                  <span>{COMPOSER_ACTION_WORDS.folder}</span>
                </MenuItem>
                <MenuSub
                  contentClassName="max-h-64 overflow-y-auto"
                  trigger={
                    <>
                      <GraduationCap size={14} className="shrink-0 text-fg-muted" aria-hidden />
                      <span>{COMPOSER_ACTION_WORDS.skill}</span>
                    </>
                  }
                >
                  {!skillsOn ? (
                    <>
                      <MenuItem disabled onSelect={() => undefined}>
                        <span className="text-xs text-fg-muted">{COMPOSER_ACTION_WORDS.skillsOff}</span>
                      </MenuItem>
                      <MenuItem onSelect={() => (afterPlus.current = triggerTools)}>
                        <Wrench size={14} className="shrink-0 text-fg-muted" aria-hidden />
                        <span>{COMPOSER_ACTION_WORDS.openTools}</span>
                      </MenuItem>
                    </>
                  ) : enabledSkills.length === 0 ? (
                    <MenuItem disabled onSelect={() => undefined}>
                      <span className="text-xs text-fg-muted">{COMPOSER_ACTION_WORDS.noSkills}</span>
                    </MenuItem>
                  ) : (
                    enabledSkills.map((skill) => (
                      <MenuItem key={skill.name} onSelect={() => insertSkill(skill.name)}>
                        <span className="truncate">{skill.name}</span>
                      </MenuItem>
                    ))
                  )}
                </MenuSub>
                <MenuSub
                  contentClassName="max-h-64 max-w-64 overflow-y-auto"
                  trigger={
                    <>
                      <UserRound size={14} className="shrink-0 text-fg-muted" aria-hidden />
                      <span>{PERSONA_WORDS.menu}</span>
                    </>
                  }
                >
                  {personas.length === 0 ? (
                    <MenuItem disabled onSelect={() => undefined}>
                      <span>{PERSONA_WORDS.none}</span>
                    </MenuItem>
                  ) : (
                    personas.map((p) => (
                      <MenuItem key={p.id} onSelect={() => takeSavedPrompt(p, true, 0)}>
                        <span className="truncate">{p.name}</span>
                      </MenuItem>
                    ))
                  )}
                </MenuSub>
                {reverseOn && (
                  <MenuSub
                    contentClassName="max-h-64 overflow-y-auto"
                    trigger={
                      <>
                        <Binary size={14} className="shrink-0 text-accent" aria-hidden />
                        <span>Reverse engineering</span>
                      </>
                    }
                  >
                    {REVERSE_WORKFLOWS.map((wf) => (
                      <MenuItem
                        key={wf.id}
                        onSelect={() => {
                          const box = ref.current;
                          const start = box?.selectionStart ?? text.length;
                          const end = box?.selectionEnd ?? start;
                          const nextText = text.slice(0, start) + wf.prompt + text.slice(end);
                          const nextCaret = start + wf.prompt.length;
                          setDraft((d) => ({ ...d, text: nextText, chips: chipsInText(d.chips, nextText) }));
                          requestAnimationFrame(() => {
                            if (!box) return;
                            box.focus();
                            box.setSelectionRange(nextCaret, nextCaret);
                          });
                        }}
                      >
                        <span className="truncate">{wf.label}</span>
                      </MenuItem>
                    ))}
                  </MenuSub>
                )}
                <MenuItem onSelect={() => (afterPlus.current = triggerTools)}>
                  <Wrench size={14} className="shrink-0 text-fg-muted" aria-hidden />
                  <span>{COMPOSER_ACTION_WORDS.tools}</span>
                </MenuItem>
                <MenuItem onSelect={triggerInstructions}>
                  <Terminal size={14} className="shrink-0 text-fg-muted" aria-hidden />
                  <span>{COMPOSER_ACTION_WORDS.instructions}</span>
                </MenuItem>
              </MenuButton>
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
                <Tip content="Stop">
                  <button
                    type="button"
                    // [WW2 R2-19] Stop and Send take each other's place: the message box keeps the
                    // keyboard's place, not the page.
                    onClick={() => {
                      ref.current?.focus();
                      props.onStop();
                    }}
                    className={`relative ml-auto grid size-9 shrink-0 place-items-center rounded-full bg-danger text-danger-fg shadow-soft hover:bg-danger-hover ${FOCUS_RING}`}
                    aria-label="Stop"
                  >
                    <WorkingRing />
                    <Square size={13} fill="currentColor" className="swap-in" aria-hidden />
                  </button>
                </Tip>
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
                <Tip content={props.holdReason ? COMPOSER_WORDS.queuedSendTitle : "Send (Enter)"}>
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
                  >
                    {sending ? (
                      <Loader2 size={16} className="animate-spin" aria-hidden />
                    ) : (
                      <ArrowUp size={16} strokeWidth={2.5} className="swap-in" aria-hidden />
                    )}
                  </button>
                </Tip>
              )}
            </div>
          </div>
        </div>
        {!talking && props.idleUnloadHint && (
          <p data-idle-unload-hint className="px-1.5 pt-1 text-xs text-fg-muted">
            {props.idleUnloadHint}
          </p>
        )}
        {/* [0.5.0 B4.3] One line from 36rem of box width; under it, wrapped as in 0.3.0 P1. Where a
            reason blocks sending, a page under 28rem high leaves it out (0.5.0 E1.1). */}
        <p
          data-composer-hint
          className={`${BOX_HINT}${props.disabledReason ? " [@media(max-height:28rem)]:hidden" : ""}`}
        >
          {talking ? (
            <span
              title={hint} // title: shows the whole cut-off name
              className={BOX_HINT_START}
            >
              {hint}
            </span>
          ) : (
            <>
              <span
                title={COMPOSER_WORDS.sendHint} // title: shows the whole cut-off name
                className={BOX_HINT_START}
              >
                {COMPOSER_WORDS.sendHint}
              </span>{" "}
              <span data-approval-hint className={BOX_HINT_END}>
                · <ApprovalHint />
              </span>
            </>
          )}
        </p>
        <ComposerTip target={micRef} box={ref} quiet={boxHasSomething} />
        {props.below}
      </div>
      {pendingFill && (
        <FillBlanks
          open
          title={
            pendingFill.kind === "saved"
              ? pendingFill.prompt.name
              : pendingFill.prompt.title?.trim() || pendingFill.prompt.name
          }
          subtitle={
            pendingFill.kind === "mcp"
              ? SAVED_PROMPT_WORDS.mcpFromOutside(pendingFill.prompt.server)
              : pendingFill.isPersona
                ? SAVED_PROMPT_WORDS.startsNewChat
                : undefined
          }
          fields={pendingFill.fields}
          submitLabel={
            pendingFill.kind === "mcp"
              ? SAVED_PROMPT_WORDS.mcpArgsPreview
              : pendingFill.isPersona
                ? SAVED_PROMPT_WORDS.fillStartChat
                : SAVED_PROMPT_WORDS.fillSubmit
          }
          busy={fillBusy}
          error={fillError}
          onCancel={() => {
            // A preview still on its way is not wanted any more.
            previewReqRef.current += 1;
            setPendingFill(null);
            setFillBusy(false);
            setFillError(null);
            requestAnimationFrame(() => ref.current?.focus());
          }}
          onSubmit={(values) => {
            if (pendingFill.kind === "saved") {
              const filled = fillBlanks(pendingFill.prompt.text, values);
              const { prompt, isPersona, insertAt } = pendingFill;
              setPendingFill(null);
              setFillError(null);
              applySavedPrompt(prompt, isPersona, filled, insertAt);
            } else {
              requestMcpPromptPreview(pendingFill.prompt, values);
            }
          }}
        />
      )}
    </div>
  );
}
