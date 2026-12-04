import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Plus, X } from "lucide-react";
import { VOICE } from "../../lib/words";
import { GHOST_BUTTON, PANEL_CARD } from "../studio/styles";
import { FOCUS_RING } from "../ui/styles";
import { lengthWords } from "./Player";
import type { ReferenceFile, ReferencePart } from "./types";

// One file's waveform in *Make a voice* (0.3.0 Task W3, design 6.4 "Choose the clip"). The
// file's sound is drawn on a canvas with the 2D API from the peaks the backend read (never as
// HTML), as bars: in the accent inside a picked part and muted outside, in the theme's own
// colours (its CSS variables), drawn again when a part changes, the canvas changes size, or
// the theme changes. Over it, each part is a box the person can change:
// - by pointer: drag an end to resize the part, its middle to move it, or across the empty
//   waveform to add one (a drag under a second adds nothing);
// - by keyboard: the part and each of its ends is a slider; the arrow keys move it by a tenth
//   of a second (a second with Shift), Home and End as far as it goes, Delete removes it;
// - and each part has its own Remove button, under the waveform.
// *Add a part* adds a short one in the widest stretch not picked; while it cannot (the parts at
// the backend's limit, or no free second left in the file) it stays, off, with why beside it.
// A part is at least a second long (as the backend picks them), stays inside its file, and
// never overlaps another. The parts are numbered on from the files before this one.

/** The shortest part, in seconds (the backend's own picks are never shorter). */
export const MIN_PART = 1;
/** How far an arrow key moves a part or one of its ends; with Shift, a second. */
const STEP = 0.1;
const BIG_STEP = 1;
/** How long a part made with *Add a part* is, when there is room. */
const NEW_PART = 2;
/** The bars on the canvas: one every 3 px, 2 px wide. */
const PITCH = 3;
const BAR = 2;

/** A time within a file, to the tenth of a second: "0:03.2", "1:05.0". */
export function timeWords(seconds: number): string {
  const tenths = Math.max(0, Math.round(seconds * 10));
  const minutes = Math.floor(tenths / 600);
  const rest = (tenths - minutes * 600) / 10;
  return `${minutes}:${rest.toFixed(1).padStart(4, "0")}`;
}

/** A time kept to the hundredth of a second, so steps of a tenth add up as they read. */
const round = (s: number) => Math.round(s * 100) / 100;
const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi));

/** Where part `i` of `parts` may go: from the end of the part before it (or the file's start)
 *  to the start of the part after it (or the file's end). */
function room(parts: readonly ReferencePart[], i: number, seconds: number): { lo: number; hi: number } {
  return { lo: parts[i - 1]?.end ?? 0, hi: parts[i + 1]?.start ?? seconds };
}

/** The stretches of the file no part covers, in order. */
function gaps(parts: readonly ReferencePart[], seconds: number): { lo: number; hi: number }[] {
  const out: { lo: number; hi: number }[] = [];
  let from = 0;
  for (const part of parts) {
    if (part.start > from) out.push({ lo: from, hi: part.start });
    from = Math.max(from, part.end);
  }
  if (seconds > from) out.push({ lo: from, hi: seconds });
  return out;
}

/** The theme's colours, read from its CSS variables each time the canvas is drawn. */
function colours(): { picked: string; rest: string } {
  const css = getComputedStyle(document.documentElement);
  return { picked: css.getPropertyValue("--accent").trim(), rest: css.getPropertyValue("--border-strong").trim() };
}

/** Draws `file`'s peaks on `canvas` as bars, those inside one of `parts` in the accent. */
function draw(canvas: HTMLCanvasElement, file: ReferenceFile, parts: readonly ReferencePart[]): void {
  const context = canvas.getContext("2d");
  if (!context) return;
  // jsdom and a canvas not laid out yet have no size: draw as if it were a common one.
  const width = canvas.clientWidth || 600;
  const height = canvas.clientHeight || 64;
  const scale = window.devicePixelRatio || 1;
  const w = Math.round(width * scale);
  const h = Math.round(height * scale);
  if (canvas.width !== w) canvas.width = w;
  if (canvas.height !== h) canvas.height = h;
  context.setTransform(scale, 0, 0, scale, 0, 0);
  context.clearRect(0, 0, width, height);
  const { picked, rest } = colours();
  const peaks = file.peaks;
  const count = Math.max(1, Math.floor(width / PITCH));
  for (let i = 0; i < count; i++) {
    const from = Math.floor((i / count) * peaks.length);
    const to = Math.max(from + 1, Math.floor(((i + 1) / count) * peaks.length));
    let peak = 0;
    for (let j = from; j < to && j < peaks.length; j++) peak = Math.max(peak, peaks[j] ?? 0);
    const tall = Math.max(2, Math.min(1, peak) * (height - 6));
    const time = ((i + 0.5) / count) * file.seconds;
    context.fillStyle = parts.some((p) => p.start <= time && time <= p.end) ? picked : rest;
    context.fillRect(i * PITCH, (height - tall) / 2, BAR, tall);
  }
}

/** What a pointer is doing on the waveform, from when it is pressed until it is let go. */
type Drag =
  | { mode: "start" | "end" | "move"; index: number; pointer: number; from: number; origin: ReferencePart }
  | { mode: "add"; pointer: number; from: number; lo: number; hi: number };

/** The waveform of `file` with its picked `parts` (only this file's, in order), numbered from
 *  `firstNumber`. `canAdd` is false once no more parts can be picked (the backend uses 15 at
 *  most). Every change is reported whole through `onChange`. */
export function Waveform(props: {
  file: ReferenceFile;
  parts: ReferencePart[];
  firstNumber: number;
  canAdd: boolean;
  onChange(parts: ReferencePart[]): void;
}) {
  const { file, parts, firstNumber, canAdd, onChange } = props;
  const nameId = useId();
  const keysId = useId();
  const addWhyId = useId();
  const root = useRef<HTMLDivElement>(null);
  const track = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const drag = useRef<Drag | null>(null);
  // A part being added by a drag, before it is let go.
  const [draft, setDraft] = useState<{ start: number; end: number } | null>(null);
  // Which part takes the focus once the parts change (after one is added or removed).
  const focusNext = useRef<number | null>(null);

  // What the canvas draws (the parts, and one being added), kept for whatever asks it to draw
  // again.
  const shown = useMemo(() => (draft ? [...parts, { file: file.index, ...draft }] : parts), [parts, draft, file.index]);
  const drawn = useRef<{ file: ReferenceFile; parts: readonly ReferencePart[] }>({ file, parts: shown });
  const redraw = useCallback(() => {
    if (canvas.current) draw(canvas.current, drawn.current.file, drawn.current.parts);
  }, []);

  useLayoutEffect(() => {
    drawn.current = { file, parts: shown };
    redraw();
  }, [redraw, file, shown]);

  // Drawn again when the canvas changes size, and in the new colours when the theme changes:
  // the app's theme is an attribute on the root element, and "system" follows the computer.
  useEffect(() => {
    const sized = new ResizeObserver(() => redraw());
    if (canvas.current) sized.observe(canvas.current);
    const themed = new MutationObserver(() => redraw());
    themed.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "class", "style"] });
    const scheme = typeof window.matchMedia === "function" ? window.matchMedia("(prefers-color-scheme: dark)") : null;
    scheme?.addEventListener("change", redraw);
    return () => {
      sized.disconnect();
      themed.disconnect();
      scheme?.removeEventListener("change", redraw);
    };
  }, [redraw]);

  useEffect(() => {
    const want = focusNext.current;
    if (want === null) return;
    focusNext.current = null;
    const bodies = root.current?.querySelectorAll<HTMLElement>("[data-part-body]") ?? [];
    const add = addButton.current !== null && !addButton.current.disabled ? addButton.current : null;
    const target = bodies[Math.min(want, bodies.length - 1)] ?? add ?? root.current;
    target?.focus();
  }, [parts]);

  /** Part `i` changed to `part`. */
  const put = (i: number, part: ReferencePart) => onChange(parts.map((p, n) => (n === i ? part : p)));

  const remove = (i: number) => {
    focusNext.current = i;
    onChange(parts.filter((_, n) => n !== i));
  };

  /** A new part from `start` to `end`, in its place among the others. */
  const insert = (start: number, end: number, focus: boolean) => {
    const part = { file: file.index, start: round(start), end: round(end) };
    const next = [...parts, part].sort((a, b) => a.start - b.start);
    if (focus) focusNext.current = next.indexOf(part);
    onChange(next);
  };

  const widest = gaps(parts, file.seconds).reduce<{ lo: number; hi: number } | null>(
    (best, g) => (best === null || g.hi - g.lo > best.hi - best.lo ? g : best),
    null,
  );
  const addable = canAdd && widest !== null && widest.hi - widest.lo >= MIN_PART;
  // Why *Add a part* is off: the parts are at the backend's limit, or no free second is left.
  const addWhy = addable ? null : canAdd ? VOICE.make.noRoom : VOICE.make.partsFull;

  /** *Add a part*: a short part in the middle of the widest stretch not picked. */
  const addPart = () => {
    if (!addable || widest === null) return;
    const length = Math.min(NEW_PART, widest.hi - widest.lo);
    const start = (widest.lo + widest.hi) / 2 - length / 2;
    insert(start, start + length, true);
  };

  /** Moves part `i`'s `which` (its start, its end, or the whole part by its start) to `to`. */
  const moveTo = (i: number, which: "start" | "end" | "move", to: number) => {
    const part = parts[i];
    if (!part) return;
    const { lo, hi } = room(parts, i, file.seconds);
    if (which === "start") put(i, { ...part, start: round(clamp(to, lo, part.end - MIN_PART)) });
    else if (which === "end") put(i, { ...part, end: round(clamp(to, part.start + MIN_PART, hi)) });
    else {
      const length = part.end - part.start;
      const start = round(clamp(to, lo, hi - length));
      put(i, { ...part, start, end: round(start + length) });
    }
  };

  const onKey = (e: KeyboardEvent, i: number, which: "start" | "end" | "move") => {
    const part = parts[i];
    if (!part) return;
    const value = which === "end" ? part.end : part.start;
    const step = e.shiftKey ? BIG_STEP : STEP;
    let to: number;
    switch (e.key) {
      case "ArrowLeft":
      case "ArrowDown":
        to = value - step;
        break;
      case "ArrowRight":
      case "ArrowUp":
        to = value + step;
        break;
      case "PageDown":
        to = value - BIG_STEP;
        break;
      case "PageUp":
        to = value + BIG_STEP;
        break;
      case "Home":
        to = -Infinity;
        break;
      case "End":
        to = Infinity;
        break;
      case "Delete":
      case "Backspace":
        e.preventDefault();
        remove(i);
        return;
      default:
        return;
    }
    e.preventDefault();
    moveTo(i, which, to);
  };

  /** The time under a pointer at `clientX`. */
  const timeAt = (clientX: number): number => {
    const box = track.current?.getBoundingClientRect();
    if (!box || box.width <= 0) return 0;
    return clamp((clientX - box.left) / box.width, 0, 1) * file.seconds;
  };

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    const at = timeAt(e.clientX);
    const box = target.closest<HTMLElement>("[data-part]");
    if (box) {
      const index = Number(box.dataset.part);
      const origin = parts[index];
      if (!origin) return;
      const end = target.closest<HTMLElement>("[data-part-end]")?.dataset.partEnd;
      drag.current = { mode: end === "start" || end === "end" ? end : "move", index, pointer: e.pointerId, from: at, origin };
    } else {
      if (!canAdd) return;
      const gap = gaps(parts, file.seconds).find((g) => g.lo <= at && at <= g.hi);
      if (!gap) return;
      drag.current = { mode: "add", pointer: e.pointerId, from: at, lo: gap.lo, hi: gap.hi };
      setDraft({ start: at, end: at });
    }
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };

  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    const at = timeAt(e.clientX);
    if (d.mode === "add") {
      setDraft({ start: clamp(Math.min(d.from, at), d.lo, d.hi), end: clamp(Math.max(d.from, at), d.lo, d.hi) });
    } else if (d.mode === "move") {
      moveTo(d.index, "move", d.origin.start + (at - d.from));
    } else {
      moveTo(d.index, d.mode, at);
    }
  };

  const finish = (e: PointerEvent<HTMLDivElement>, keep: boolean) => {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    drag.current = null;
    if (e.currentTarget.hasPointerCapture?.(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    if (d.mode !== "add") return;
    setDraft(null);
    if (keep && draft && draft.end - draft.start >= MIN_PART) insert(draft.start, draft.end, false);
  };

  const share = (seconds: number) => `${(seconds / Math.max(file.seconds, 0.01)) * 100}%`;

  return (
    <div ref={root} tabIndex={-1} className={`${PANEL_CARD} flex min-w-0 flex-col gap-2 p-3 outline-none`}>
      <div className="flex min-w-0 items-center gap-2">
        <h4 id={nameId} className="min-w-0 flex-1 truncate text-sm font-medium">
          {file.name}
        </h4>
        <span className="shrink-0 text-xs text-fg-muted tabular-nums">{lengthWords(file.seconds)}</span>
        {addWhy !== null && (
          <span id={addWhyId} className="shrink-0 text-xs text-fg-muted">
            {addWhy}
          </span>
        )}
        <button
          ref={addButton}
          type="button"
          disabled={!addable}
          aria-describedby={addWhy !== null ? `${nameId} ${addWhyId}` : nameId}
          onClick={addPart}
          className={`${GHOST_BUTTON} shrink-0 py-0.5 text-xs disabled:opacity-50`}
        >
          <Plus size={13} aria-hidden />
          {VOICE.make.addPart}
        </button>
      </div>
      <p id={keysId} className="sr-only">
        {VOICE.make.keys}
      </p>
      {/* The rounded ground holds the track a handle's half-width in from each side, so a part's
          end handle at the file's start or end sits whole on it, never cut at the edge. */}
      <div
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={(e) => finish(e, true)}
        onPointerCancel={(e) => finish(e, false)}
        className={`h-16 touch-none rounded-lg bg-surface px-1.5 select-none ${canAdd ? "cursor-crosshair" : ""}`}
      >
        <div ref={track} data-waveform-track className="relative size-full">
          <canvas ref={canvas} aria-hidden className="absolute inset-0 size-full" />
          {parts.map((part, i) => {
            const n = firstNumber + i;
            const { lo, hi } = room(parts, i, file.seconds);
            const length = part.end - part.start;
            return (
              <div
                key={i}
                data-part={i}
                className="absolute inset-y-0"
                style={{ left: share(part.start), width: share(length) }}
              >
                <div
                  role="slider"
                  tabIndex={0}
                  data-part-body
                  aria-label={VOICE.make.part(n)}
                  aria-describedby={keysId}
                  aria-valuemin={round(lo)}
                  aria-valuemax={round(Math.max(lo, hi - length))}
                  aria-valuenow={round(part.start)}
                  aria-valuetext={VOICE.make.span(timeWords(part.start), timeWords(part.end))}
                  onKeyDown={(e) => onKey(e, i, "move")}
                  className={`absolute inset-0 cursor-grab overflow-hidden rounded-md border-2 border-accent/80 bg-accent/10 active:cursor-grabbing ${FOCUS_RING}`}
                >
                  <span aria-hidden className="block pt-0.5 pl-2.5 text-[10px] leading-4 font-semibold text-accent">
                    {n}
                  </span>
                </div>
                {(["start", "end"] as const).map((which) => (
                  <div
                    key={which}
                    role="slider"
                    tabIndex={0}
                    data-part-end={which}
                    aria-label={which === "start" ? VOICE.make.partStart(n) : VOICE.make.partEnd(n)}
                    aria-describedby={keysId}
                    aria-valuemin={round(which === "start" ? lo : part.start + MIN_PART)}
                    aria-valuemax={round(which === "start" ? Math.max(lo, part.end - MIN_PART) : hi)}
                    aria-valuenow={round(which === "start" ? part.start : part.end)}
                    aria-valuetext={timeWords(which === "start" ? part.start : part.end)}
                    onKeyDown={(e) => onKey(e, i, which)}
                    className={`absolute inset-y-0 z-10 flex w-3 cursor-ew-resize items-center justify-center rounded-sm ${
                      which === "start" ? "-left-1.5" : "-right-1.5"
                    } ${FOCUS_RING}`}
                  >
                    <span aria-hidden className="h-7 w-1 rounded-full bg-accent shadow-soft" />
                  </div>
                ))}
              </div>
            );
          })}
          {draft && (
            <div
              aria-hidden
              className="pointer-events-none absolute inset-y-0 rounded-md border-2 border-dashed border-accent/70 bg-accent/10"
              style={{ left: share(draft.start), width: share(draft.end - draft.start) }}
            />
          )}
        </div>
      </div>
      {parts.length > 0 && (
        <ul className="flex min-w-0 flex-wrap gap-1.5">
          {parts.map((part, i) => (
            <li
              key={i}
              className="inline-flex items-center gap-1 rounded-full bg-accent/10 py-0.5 pr-0.5 pl-2.5 text-xs text-fg tabular-nums"
            >
              <span className="font-medium text-accent">{VOICE.make.part(firstNumber + i)}</span>
              <span className="text-fg-muted">
                {timeWords(part.start)}–{timeWords(part.end)}
              </span>
              <button
                type="button"
                aria-label={VOICE.make.removePart(firstNumber + i)}
                onClick={() => remove(i)}
                className={`grid size-5 place-items-center rounded-full text-fg-muted hover:bg-accent/15 hover:text-fg ${FOCUS_RING}`}
              >
                <X size={12} aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
