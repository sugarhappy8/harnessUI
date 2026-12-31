import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { ListMotion } from "../light/ListMotion";
import { MovingLight } from "../light/MovingLight";
import { cancelOnEscape } from "../ui/cancelOnEscape";
import { ChipGroup } from "../ui/ChipGroup";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";
import { ArrowDown, ArrowUp, Pencil, Pin as PinIcon, X } from "lucide-react";
import { PROJECT_WORDS } from "../../lib/words";
import { toErrorInfo } from "../../store/app";
import * as api from "./api";
import type { Pin, PinList, PinScope, PinTarget } from "./types";

/** Characters as the app counts them: code points, so "🙂" is one, as in the store. */
export function charCount(text: string): number {
  return [...text].length;
}

function grouped(n: number): string {
  return n.toLocaleString("en-US");
}

/** "12 of 1,000 characters", in the warning colour past the limit. */
function CharCounter(props: { text: string; max: number; id: string }) {
  const n = charCount(props.text);
  const over = n > props.max;
  return (
    <span id={props.id} className={"text-xs tabular-nums " + (over ? "font-medium text-danger" : "text-fg-muted")}>
      {grouped(n)} of {grouped(props.max)} characters
      {over && ": too long"}
    </span>
  );
}

/** A pin's text can be kept when it has something in it and is not too long. */
function keepable(text: string, max: number): boolean {
  return text.trim() !== "" && charCount(text) <= max;
}

function dataScope(scope: PinScope): string {
  return scope === "everyChat" ? "every" : scope;
}

function ScopeSwitch(props: {
  pin: Pin;
  inProject: boolean;
  busy: boolean;
  onChange: (scope: PinScope) => void;
}) {
  const box = useRef<HTMLSpanElement>(null);
  const option = (scope: PinScope, label: string) => {
    const on = props.pin.scope === scope;
    return (
      <button
        type="button"
        aria-pressed={on}
        disabled={props.busy}
        onClick={() => !on && props.onChange(scope)}
        className={
          `rounded-[0.3125rem] px-2 py-0.5 text-xs ${FOCUS_RING} ` + (on ? "font-medium text-fg" : "text-fg-muted hover:text-fg")
        }
      >
        {label}
      </button>
    );
  };
  return (
    <span
      ref={box}
      role="group"
      aria-label="Applies to"
      className="niche relative isolate inline-flex rounded-lg p-0.5"
      data-scope={dataScope(props.pin.scope)}
    >
      <MovingLight within={box} watch={props.pin.scope} />
      {option("chat", PROJECT_WORDS.scopeChat)}
      {props.inProject && option("project", PROJECT_WORDS.scopeProject)}
      {option("everyChat", PROJECT_WORDS.scopeEveryChat)}
    </span>
  );
}

function IconButton(props: { label: string; disabled?: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <Tip content={props.label}>
      <button
        type="button"
        aria-label={props.label}
        disabled={props.disabled}
        onClick={props.onClick}
        className="rounded-md p-1 text-fg-muted hover:bg-bg-muted hover:text-fg disabled:opacity-40 disabled:hover:bg-transparent"
      >
        {props.children}
      </button>
    </Tip>
  );
}

function PinItem(props: {
  pin: Pin;
  index: number;
  maxChars: number;
  first: boolean;
  last: boolean;
  busy: boolean;
  run: (call: () => Promise<PinList>) => Promise<boolean>;
  target: PinTarget;
  inProject: boolean;
}) {
  const { pin, target, run } = props;
  const [draft, setDraft] = useState<string | null>(null);
  const editing = draft !== null;
  const counterId = `pin-${pin.id}-count`;
  const chatId = "chatId" in target ? target.chatId : null;

  const keep = async () => {
    if (draft === null || !keepable(draft, props.maxChars)) return;
    if (await run(() => api.editPin(target, pin.id, draft))) setDraft(null);
  };
  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void keep();
    }
  };

  return (
    <li
      className="slab rounded-xl p-3 text-sm"
      data-item={pin.id}
      data-pin={pin.id}
      data-scope={dataScope(pin.scope)}
      aria-label={`Pinned instruction ${props.index + 1}`}
    >
      {editing ? (
        <div className="space-y-2" data-pin-edit onKeyDown={(e) => cancelOnEscape(e, () => setDraft(null))}>
          <textarea
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={onKey}
            rows={3}
            autoFocus
            aria-label="Pinned instruction"
            aria-describedby={counterId}
            className={`niche w-full resize-y rounded-lg p-2 text-sm ${FOCUS_RING}`}
          />
          <div className="flex items-center gap-2">
            <CharCounter text={draft} max={props.maxChars} id={counterId} />
            <div className="flex-1" />
            <button
              type="button"
              onClick={() => setDraft(null)}
              className="rounded-lg px-2.5 py-1 text-xs text-fg-muted hover:bg-bg-muted hover:text-fg"
            >
              Discard changes
            </button>
            <button
              type="button"
              disabled={props.busy || !keepable(draft, props.maxChars)}
              onClick={() => void keep()}
              className="btn-primary rounded-lg px-2.5 py-1 text-xs font-medium"
            >
              Keep changes
            </button>
          </div>
        </div>
      ) : (
        <p className="whitespace-pre-wrap break-words" data-pin-text>
          {pin.text}
        </p>
      )}
      {!editing && (
        <div className="mt-2 flex flex-wrap items-center gap-1">
          {chatId !== null && (
            <ScopeSwitch
              pin={pin}
              inProject={props.inProject}
              busy={props.busy}
              onChange={(scope) => void run(() => api.setPinScope(chatId, pin.id, scope))}
            />
          )}
          <div className="flex-1" />
          <IconButton
            label="Move up"
            disabled={props.busy || props.first}
            onClick={() => void run(() => api.movePin(target, pin.id, true))}
          >
            <ArrowUp size={14} aria-hidden />
          </IconButton>
          <IconButton
            label="Move down"
            disabled={props.busy || props.last}
            onClick={() => void run(() => api.movePin(target, pin.id, false))}
          >
            <ArrowDown size={14} aria-hidden />
          </IconButton>
          <IconButton label="Edit pin" disabled={props.busy} onClick={() => setDraft(pin.text)}>
            <Pencil size={14} aria-hidden />
          </IconButton>
          <IconButton
            label="Unpin"
            disabled={props.busy}
            onClick={() => void run(() => api.removePin(target, pin.id))}
          >
            <X size={14} aria-hidden />
          </IconButton>
        </div>
      )}
    </li>
  );
}

/** The pinned instructions of a chat (every-chat, project, then chat's own) or of a project
 *  (in the Edit project dialog). */
export function PinnedList(props: { chatId?: number; projectId?: number; projectName?: string | null }) {
  const isProjectMode = props.projectId !== undefined && props.chatId === undefined;
  const chatId = props.chatId;
  const projectId = props.projectId;
  const inProject = !isProjectMode && Boolean(props.projectName);

  const [list, setList] = useState<PinList | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [text, setText] = useState("");
  const [scope, setScope] = useState<PinScope>(isProjectMode ? "project" : "chat");
  const scopeKey = `${isProjectMode ? "p" : "c"}:${chatId ?? ""}:${projectId ?? ""}`;
  const [prevScopeKey, setPrevScopeKey] = useState(scopeKey);
  if (scopeKey !== prevScopeKey) {
    setPrevScopeKey(scopeKey);
    setScope(isProjectMode ? "project" : "chat");
  }

  const target: PinTarget = isProjectMode
    ? { projectId: projectId! }
    : { chatId: chatId! };

  useEffect(() => {
    let gone = false;
    let unlisten: (() => void) | undefined;
    const req: PinTarget = isProjectMode ? { projectId: projectId! } : { chatId: chatId! };
    const reload = () =>
      api.listPins(req).then(
        (pins) => !gone && setList(pins),
        (err: unknown) => !gone && setError(toErrorInfo(err).message),
      );
    void reload();
    void api
      .onPinsChanged((changed) => {
        if (changed === null || (!isProjectMode && changed === chatId)) void reload();
      })
      .then((u) => {
        if (gone) u();
        else unlisten = u;
      });
    return () => {
      gone = true;
      unlisten?.();
    };
  }, [isProjectMode, chatId, projectId]);

  /** Runs one change; true when it went through. */
  const run = useCallback(async (call: () => Promise<PinList>) => {
    setBusy(true);
    setError(null);
    try {
      setList(await call());
      return true;
    } catch (err) {
      setError(toErrorInfo(err).message);
      return false;
    } finally {
      setBusy(false);
    }
  }, []);

  const max = list?.max ?? 20;
  const maxChars = list?.maxChars ?? 1000;
  const pins = list?.pins ?? [];
  const full = pins.length >= max;
  const activeScope: PinScope = isProjectMode
    ? "project"
    : !inProject && scope === "project"
      ? "chat"
      : scope;

  const add = async () => {
    if (!keepable(text, maxChars) || full) return;
    if (await run(() => api.addPin(target, text, activeScope))) setText("");
  };

  const rows = useRef<HTMLOListElement>(null);
  const firstProjectIdx = !isProjectMode && props.projectName ? pins.findIndex((p) => p.scope === "project") : -1;

  return (
    <section className={isProjectMode ? "space-y-3" : "space-y-3 p-4"} aria-labelledby="pinned-heading">
      {!isProjectMode && (
        <>
          <header className="flex items-baseline gap-2">
            <h2 id="pinned-heading" className="flex items-center gap-1.5 text-sm font-medium">
              <PinIcon size={14} aria-hidden className="text-accent" />
              Pinned instructions
            </h2>
            <span className="text-xs text-fg-muted tabular-nums" data-pin-count>
              {pins.length} of {max}
            </span>
          </header>
          <p className="text-xs text-fg-muted">
            Sent with every message, right after the system prompt. Stored as plain text: do not put passwords or keys in
            a pin.
          </p>
        </>
      )}

      {pins.length === 0 && list !== null && <p className="text-sm text-fg-muted">Nothing is pinned yet.</p>}
      {pins.length > 0 && (
        <ol ref={rows} className="relative space-y-2" aria-label="Pinned instructions">
          {pins.map((pin, i) => (
            <div key={pin.id} className="contents">
              {i === firstProjectIdx && props.projectName && (
                <p
                  data-project-pins-heading
                  className="pt-1 text-xs font-medium text-fg-muted"
                >
                  {PROJECT_WORDS.projectHeading(props.projectName)}
                </p>
              )}
              <PinItem
                pin={pin}
                index={i}
                target={target}
                inProject={inProject}
                maxChars={maxChars}
                first={i === 0 || pins[i - 1]!.scope !== pin.scope}
                last={i === pins.length - 1 || pins[i + 1]!.scope !== pin.scope}
                busy={busy}
                run={run}
              />
            </div>
          ))}
        </ol>
      )}
      <ListMotion list={rows} items={pins.map((p) => p.id)} />

      {error && (
        <p className="text-sm text-danger" data-pin-error>
          {error}
        </p>
      )}

      <div className="slab space-y-2 rounded-xl p-3">
        <textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              void add();
            } else if (e.key === "Escape" && text !== "" && !e.nativeEvent.isComposing && e.nativeEvent.keyCode !== 229) {
              // [1.1.0 V7] Esc with text in the box keeps it: the panel would close and throw it away.
              // With the box empty, Esc closes the panel as it does anywhere else in it.
              e.preventDefault();
            }
          }}
          rows={3}
          disabled={full}
          placeholder={full ? `${max} of ${max}: unpin one to add another.` : "An instruction to keep, such as “Answer in British English.”"}
          aria-label="New pinned instruction"
          aria-describedby="new-pin-count"
          className={`niche w-full resize-y rounded-lg p-2 text-sm disabled:opacity-60 ${FOCUS_RING}`}
        />
        <div className="flex flex-wrap items-center gap-3">
          <CharCounter text={text} max={maxChars} id="new-pin-count" />
          <div className="flex-1" />
          {!isProjectMode && (
            <ChipGroup
              label="Pin for"
              value={activeScope}
              options={[
                { value: "chat" as PinScope, label: PROJECT_WORDS.scopeChat },
                ...(inProject ? [{ value: "project" as PinScope, label: PROJECT_WORDS.scopeProject }] : []),
                { value: "everyChat" as PinScope, label: PROJECT_WORDS.scopeEveryChat },
              ]}
              onChange={(v) => {
                if (!full) setScope(v);
              }}
            />
          )}
          <button
            type="button"
            disabled={busy || full || !keepable(text, maxChars)}
            onClick={() => void add()}
            className="btn-primary rounded-lg px-3 py-1 text-xs font-medium"
          >
            Pin it
          </button>
        </div>
      </div>
    </section>
  );
}
