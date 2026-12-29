// [0.7.0 C8.2 / C8.4] Modal mask painter and Extend-the-picture dialog for Studio inpainting.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Dialog } from "radix-ui";
import { Eraser, FlipHorizontal2, Paintbrush, RotateCcw, Trash2, X } from "lucide-react";
import { isMacNow } from "../../lib/shortcut";
import { MASK_PAINTER } from "../../lib/words";
import type { MaskStrokesState } from "../../store/studio";
import { FOCUS_RING } from "../ui/styles";
import * as api from "./api";
import {
  borderMask,
  clearStrokes,
  emptyMaskHistory,
  greyscalePng,
  maskPng,
  MAX_EXTEND_SIDE,
  padPlan,
  pushStroke,
  rasterize,
  screenToPicture,
  undoStroke,
  type MaskHistory,
  type Stroke,
} from "./mask";
import { BOX, PRIMARY_BUTTON, SECONDARY_BUTTON } from "./styles";
import type { RefItem } from "./types";

const DEFAULT_SIZE = 40;
const DEFAULT_SOFT = 8;
const MIN_SIZE = 5;
const MAX_SIZE = 200;
const MIN_SOFT = 0;
const MAX_SOFT = 50;
const MAX_PREVIEW_DIM = 512;

/** Loads `source` bytes from Studio refs as an object URL and its natural dimensions: `loaded` once
 *  the picture drawn has said them (`onLoad`), `failed` when it could not be read or drawn. */
function useSourceImage(open: boolean, source: RefItem | null) {
  const [url, setUrl] = useState<string | null>(null);
  const [dims, setDims] = useState<{ width: number; height: number }>({ width: 512, height: 512 });
  const [loaded, setLoaded] = useState(false);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!open || !source) return;
    let active = true;
    let objectUrl: string | null = null;
    api
      .studioRefBytes(source.sha256)
      .then((buf) => {
        if (!active) return;
        const blob = new Blob([buf], { type: source.mime || "image/png" });
        objectUrl = URL.createObjectURL(blob);
        setUrl(objectUrl);
      })
      .catch(() => {
        if (active) setFailed(true);
      });
    return () => {
      active = false;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [open, source]);

  /** The picture drawn (its size is known), or not one that can be. */
  const onLoad = (img: HTMLImageElement) => {
    if (img.naturalWidth <= 0 || img.naturalHeight <= 0) {
      setFailed(true);
      return;
    }
    setDims({ width: img.naturalWidth, height: img.naturalHeight });
    setLoaded(true);
    setFailed(false);
  };
  const onError = () => setFailed(true);

  return { url, dims, loaded, failed, onLoad, onError };
}

/** Modal painter over the draft's `source` picture (C8.2). */
export function MaskPainter(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  source: RefItem | null;
  initial: MaskStrokesState | null;
  onDone: (file: File, nextState: MaskStrokesState) => void;
}) {
  const { open, onOpenChange, source, initial, onDone } = props;
  const sessionKey = `${source?.sha256 ?? "none"}-${open ? "open" : "closed"}`;
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content className="fixed top-1/2 left-1/2 flex h-[42rem] max-h-[calc(100vh-1rem)] w-[54rem] max-w-[calc(100vw-1rem)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-border bg-surface shadow-pop">
          <div className="flex items-center justify-between border-b border-border px-4 py-2.5">
            <Dialog.Title className="text-base font-semibold">{MASK_PAINTER.title}</Dialog.Title>
            <Dialog.Close
              className={`rounded-lg p-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
              aria-label={MASK_PAINTER.cancel}
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">{MASK_PAINTER.foot}</Dialog.Description>
          {open && source && (
            <MaskPainterBody
              key={sessionKey}
              source={source}
              initial={initial}
              onCancel={() => onOpenChange(false)}
              onDone={(file, nextState) => {
                onDone(file, nextState);
                onOpenChange(false);
              }}
            />
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function MaskPainterBody(props: {
  source: RefItem;
  initial: MaskStrokesState | null;
  onCancel: () => void;
  onDone: (file: File, nextState: MaskStrokesState) => void;
}) {
  const { source, initial, onCancel, onDone } = props;
  const { url, dims, loaded, failed, onLoad, onError } = useSourceImage(true, source);
  const [tool, setTool] = useState<"brush" | "eraser">("brush");
  const [size, setSize] = useState(DEFAULT_SIZE);
  const [soft, setSoft] = useState(DEFAULT_SOFT);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [history, setHistory] = useState<MaskHistory>(() => {
    if (initial && initial.sourceSha256 === source.sha256) {
      return {
        base: initial.base ?? null,
        baseWidth: initial.baseWidth ?? 0,
        baseHeight: initial.baseHeight ?? 0,
        strokes: [...initial.strokes],
        inverted: initial.inverted,
      };
    }
    return emptyMaskHistory();
  });

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const activeStrokeRef = useRef<Stroke | null>(null);
  const mac = useMemo(() => isMacNow(), []);

  // Redraw the accent tint overlay from `rasterize(...)` so what the person sees matches what is saved.
  const redrawTint = useCallback(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const scale = Math.min(1, MAX_PREVIEW_DIM / Math.max(dims.width, dims.height, 1));
    const pw = Math.max(1, Math.round(dims.width * scale));
    const ph = Math.max(1, Math.round(dims.height * scale));
    if (canvas.width !== pw || canvas.height !== ph) {
      canvas.width = pw;
      canvas.height = ph;
    }
    const mask = rasterize(history.strokes, history.inverted, dims.width, dims.height, scale, history.base);
    if (typeof ctx.createImageData !== "function") return;
    const img = ctx.createImageData(pw, ph);
    const data = img.data;
    // The accent as light on the picture, at up to 55 %: seen on dark and on bright ones.
    for (let i = 0; i < mask.length; i++) {
      const m = mask[i] ?? 0;
      const o = i * 4;
      data[o] = 38;
      data[o + 1] = 168;
      data[o + 2] = 200;
      data[o + 3] = Math.round(m * 0.55);
    }
    ctx.putImageData(img, 0, 0);
  }, [dims.height, dims.width, history]);

  useEffect(() => {
    redrawTint();
  }, [redrawTint]);

  const finish = useCallback(async () => {
    // Before the picture's size is known the mask would not match it.
    if (saving || !loaded) return;
    setSaving(true);
    setError(null);
    try {
      const blob = await maskPng(history.strokes, history.inverted, dims.width, dims.height, history.base);
      const file = new File([blob], "mask.png", { type: "image/png" });
      onDone(file, {
        sourceSha256: source.sha256,
        strokes: history.strokes,
        inverted: history.inverted,
        base: history.base,
        baseWidth: history.baseWidth,
        baseHeight: history.baseHeight,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  }, [dims.height, dims.width, history, loaded, onDone, saving, source.sha256]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const target = e.target as HTMLElement | null;
      const isInput = target?.tagName === "INPUT" || target?.tagName === "TEXTAREA";
      const isInteractive = Boolean(target?.closest?.("button, [role='button'], a, select"));
      if (e.key === "Escape") {
        e.preventDefault();
        onCancel();
        return;
      }
      if (e.key === "Enter" && !isInput && !isInteractive) {
        e.preventDefault();
        void finish();
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        setHistory((h) => undoStroke(h));
        return;
      }
      if (isInput || e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key.toLowerCase() === "b") {
        setTool("brush");
      } else if (e.key.toLowerCase() === "e") {
        setTool("eraser");
      } else if (e.key === "[") {
        setSize((s) => Math.max(MIN_SIZE, s - 5));
      } else if (e.key === "]") {
        setSize((s) => Math.min(MAX_SIZE, s + 5));
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [finish, onCancel]);

  function drawLiveDot(pt: { x: number; y: number }, stroke: Stroke) {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx || typeof ctx.beginPath !== "function") return;
    const sx = canvas.width / Math.max(1, dims.width);
    const sy = canvas.height / Math.max(1, dims.height);
    const radius = Math.max(1, (stroke.size * sx) / 2);
    // Inverted, the whole mask is flipped after its strokes: the brush takes tint away and the
    // eraser adds it, as the redraw at the stroke's end shows.
    const clears = (stroke.tool === "eraser") !== history.inverted;
    ctx.save();
    ctx.globalCompositeOperation = clears ? "destination-out" : "source-over";
    ctx.fillStyle = clears ? "rgba(0,0,0,1)" : "rgba(59,130,246,0.45)";
    ctx.beginPath();
    ctx.arc(pt.x * sx, pt.y * sy, radius, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  function onPointerDown(e: React.PointerEvent<HTMLCanvasElement>) {
    // A stroke's points are in the picture's pixels, which are not known until it is drawn.
    if (!loaded || (e.button !== 0 && e.pointerType === "mouse")) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    if (typeof canvas.setPointerCapture === "function") {
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch {
        // Ignore synthetic test pointer ids.
      }
    }
    const pt = screenToPicture({ x: e.clientX, y: e.clientY }, canvas.getBoundingClientRect(), dims.width, dims.height);
    const stroke: Stroke = { tool, size, soft, points: [pt] };
    activeStrokeRef.current = stroke;
    drawLiveDot(pt, stroke);
  }

  function onPointerMove(e: React.PointerEvent<HTMLCanvasElement>) {
    const stroke = activeStrokeRef.current;
    const canvas = canvasRef.current;
    if (!stroke || !canvas) return;
    const pt = screenToPicture({ x: e.clientX, y: e.clientY }, canvas.getBoundingClientRect(), dims.width, dims.height);
    stroke.points.push(pt);
    drawLiveDot(pt, stroke);
  }

  function onPointerUp(e: React.PointerEvent<HTMLCanvasElement>) {
    const stroke = activeStrokeRef.current;
    if (!stroke) return;
    activeStrokeRef.current = null;
    const canvas = canvasRef.current;
    if (canvas && typeof canvas.releasePointerCapture === "function") {
      try {
        canvas.releasePointerCapture(e.pointerId);
      } catch {
        // Ignore synthetic test pointer ids.
      }
    }
    setHistory((h) => pushStroke(h, stroke, dims.width, dims.height));
  }

  return (
    <>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-border bg-bg-subtle/60 px-4 py-2 text-xs">
        <div className="flex items-center gap-1" role="group" aria-label="Tool">
          <button
            type="button"
            aria-pressed={tool === "brush"}
            onClick={() => setTool("brush")}
            className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 ${FOCUS_RING} ${
              tool === "brush"
                ? "border-accent bg-accent/15 font-medium text-fg"
                : "border-border bg-surface text-fg-muted hover:text-fg"
            }`}
          >
            <Paintbrush size={13} aria-hidden />
            {MASK_PAINTER.brush}
          </button>
          <button
            type="button"
            aria-pressed={tool === "eraser"}
            onClick={() => setTool("eraser")}
            className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 ${FOCUS_RING} ${
              tool === "eraser"
                ? "border-accent bg-accent/15 font-medium text-fg"
                : "border-border bg-surface text-fg-muted hover:text-fg"
            }`}
          >
            <Eraser size={13} aria-hidden />
            {MASK_PAINTER.eraser}
          </button>
        </div>

        <label className="inline-flex items-center gap-2 text-fg-muted">
          <span>{MASK_PAINTER.size}</span>
          <input
            type="range"
            min={MIN_SIZE}
            max={MAX_SIZE}
            value={size}
            aria-label={MASK_PAINTER.size}
            onChange={(e) => setSize(Number(e.target.value))}
            className="w-24 accent-accent"
          />
          <span className="w-7 text-right tabular-nums text-fg">{size}</span>
        </label>

        <label className="inline-flex items-center gap-2 text-fg-muted">
          <span>{MASK_PAINTER.soft}</span>
          <input
            type="range"
            min={MIN_SOFT}
            max={MAX_SOFT}
            value={soft}
            aria-label={MASK_PAINTER.soft}
            onChange={(e) => setSoft(Number(e.target.value))}
            className="w-20 accent-accent"
          />
          <span className="w-6 text-right tabular-nums text-fg">{soft}</span>
        </label>

        <div className="flex items-center gap-1.5 ml-auto">
          <button
            type="button"
            aria-pressed={history.inverted}
            onClick={() => setHistory((h) => ({ ...h, inverted: !h.inverted }))}
            className={`inline-flex items-center gap-1 rounded-lg border px-2 py-1 ${FOCUS_RING} ${
              history.inverted
                ? "border-accent bg-accent/15 font-medium text-fg"
                : "border-border bg-surface text-fg-muted hover:text-fg"
            }`}
          >
            <FlipHorizontal2 size={13} aria-hidden />
            {MASK_PAINTER.invert}
          </button>
          <button
            type="button"
            onClick={() => setHistory((h) => clearStrokes(h))}
            className={`inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2 py-1 text-fg-muted hover:text-fg ${FOCUS_RING}`}
          >
            <Trash2 size={13} aria-hidden />
            {MASK_PAINTER.clear}
          </button>
          <button
            type="button"
            disabled={history.strokes.length === 0}
            onClick={() => setHistory((h) => undoStroke(h))}
            className={`inline-flex items-center gap-1 rounded-lg border border-border bg-surface px-2 py-1 text-fg-muted hover:text-fg disabled:opacity-40 ${FOCUS_RING}`}
          >
            <RotateCcw size={13} aria-hidden />
            {MASK_PAINTER.undo}
          </button>
        </div>
      </div>

      <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-bg p-4">
        <div className="relative flex max-h-full max-w-full items-center justify-center">
          {url && (
            <img
              src={url}
              alt=""
              draggable={false}
              onLoad={(e) => onLoad(e.currentTarget)}
              onError={onError}
              className="max-h-[28rem] max-w-full select-none rounded-lg object-contain"
            />
          )}
          <canvas
            ref={canvasRef}
            data-mask-canvas
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            onPointerCancel={onPointerUp}
            style={{ touchAction: "none" }}
            className={
              url
                ? "absolute inset-0 h-full w-full cursor-crosshair rounded-lg"
                : "h-64 w-64 cursor-crosshair rounded-lg border border-border bg-bg-subtle"
            }
          />
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border px-4 py-2.5 text-xs">
        <div className="space-y-0.5 text-fg-muted">
          {failed && (
            <p role="alert" className="text-danger">
              {MASK_PAINTER.unreadable}
            </p>
          )}
          {error && (
            <p role="alert" className="text-danger">
              {error}
            </p>
          )}
          <p>{MASK_PAINTER.foot}</p>
          <p>{MASK_PAINTER.keys(mac)}</p>
        </div>
        <div className="flex items-center gap-2">
          <button type="button" onClick={onCancel} className={SECONDARY_BUTTON}>
            {MASK_PAINTER.cancel}
          </button>
          <button
            type="button"
            disabled={saving || !loaded}
            onClick={() => void finish()}
            className={`${PRIMARY_BUTTON} disabled:opacity-50`}
          >
            {MASK_PAINTER.done}
          </button>
        </div>
      </div>
    </>
  );
}

/** Pads `img` with stretched edge pixels onto an offscreen canvas and encodes as PNG (C8.4). */
async function padImageToPng(
  img: HTMLImageElement,
  plan: NonNullable<ReturnType<typeof padPlan>>,
): Promise<File> {
  const canvas = document.createElement("canvas");
  canvas.width = plan.width;
  canvas.height = plan.height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas context unavailable");
  const sw = plan.sourceWidth;
  const sh = plan.sourceHeight;
  const ox = plan.offsetX;
  const oy = plan.offsetY;
  // Center original picture.
  ctx.drawImage(img, 0, 0, sw, sh, ox, oy, sw, sh);
  // Stretch edges outward without reading pixels.
  if (plan.left > 0) ctx.drawImage(img, 0, 0, 1, sh, 0, oy, plan.left, sh);
  if (plan.right > 0) ctx.drawImage(img, sw - 1, 0, 1, sh, ox + sw, oy, plan.right, sh);
  if (plan.top > 0) ctx.drawImage(img, 0, 0, sw, 1, ox, 0, sw, plan.top);
  if (plan.bottom > 0) ctx.drawImage(img, 0, sh - 1, sw, 1, ox, oy + sh, sw, plan.bottom);
  // Stretch 1×1 corners.
  if (plan.left > 0 && plan.top > 0) ctx.drawImage(img, 0, 0, 1, 1, 0, 0, plan.left, plan.top);
  if (plan.right > 0 && plan.top > 0) ctx.drawImage(img, sw - 1, 0, 1, 1, ox + sw, 0, plan.right, plan.top);
  if (plan.left > 0 && plan.bottom > 0) ctx.drawImage(img, 0, sh - 1, 1, 1, 0, oy + sh, plan.left, plan.bottom);
  if (plan.right > 0 && plan.bottom > 0) {
    ctx.drawImage(img, sw - 1, sh - 1, 1, 1, ox + sw, oy + sh, plan.right, plan.bottom);
  }
  const blob = await new Promise<Blob>((resolve, reject) => {
    canvas.toBlob((b) => (b ? resolve(b) : reject(new Error("Could not encode extended picture"))), "image/png");
  });
  return new File([blob], "extended.png", { type: "image/png" });
}

/** Extend-the-picture modal dialog (C8.4). */
export function ExtendPictureDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  source: RefItem | null;
  multiple: number;
  maxSide: number;
  onApply: (extendedSource: File, maskFile: File, maskBase: Uint8Array, width: number, height: number) => Promise<void>;
}) {
  const { open, onOpenChange, source, multiple, maxSide, onApply } = props;
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dialog-overlay fixed inset-0" />
        <Dialog.Content className="fixed top-1/2 left-1/2 w-[30rem] max-w-[calc(100vw-1rem)] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-border bg-surface p-5 shadow-pop">
          <div className="mb-3 flex items-center justify-between">
            <Dialog.Title className="text-base font-semibold">{MASK_PAINTER.extendTitle}</Dialog.Title>
            <Dialog.Close
              className={`rounded-lg p-1 text-fg-muted hover:bg-bg-muted hover:text-fg ${FOCUS_RING}`}
              aria-label={MASK_PAINTER.cancel}
            >
              <X size={16} aria-hidden />
            </Dialog.Close>
          </div>
          <Dialog.Description className="mb-3 text-xs text-fg-muted">
            {MASK_PAINTER.extendHint}
          </Dialog.Description>
          {open && source && (
            <ExtendPictureBody
              key={source.sha256}
              source={source}
              multiple={multiple}
              maxSide={maxSide}
              onCancel={() => onOpenChange(false)}
              onApply={async (srcFile, mFile, mBase, w, h) => {
                await onApply(srcFile, mFile, mBase, w, h);
                onOpenChange(false);
              }}
            />
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function ExtendPictureBody(props: {
  source: RefItem;
  multiple: number;
  maxSide: number;
  onCancel: () => void;
  onApply: (extendedSource: File, maskFile: File, maskBase: Uint8Array, width: number, height: number) => Promise<void>;
}) {
  const { source, multiple, maxSide, onCancel, onApply } = props;
  const step = Math.max(8, multiple);
  const { url, dims, loaded, failed, onLoad, onError } = useSourceImage(true, source);
  const [left, setLeft] = useState(0);
  const [right, setRight] = useState(0);
  const [top, setTop] = useState(0);
  const [bottom, setBottom] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);

  const plan = padPlan(dims.width, dims.height, { left, right, top, bottom }, step, maxSide);
  // What is really added: each side is rounded down to the model's step, so a few pixels may be none.
  const totalAdded = plan ? plan.left + plan.right + plan.top + plan.bottom : 0;

  async function apply() {
    if (!plan || totalAdded === 0 || !loaded || !imgRef.current) return;
    setSaving(true);
    setError(null);
    try {
      const paddedSource = await padImageToPng(imgRef.current, plan);
      const maskPixels = borderMask(plan);
      const maskBlob = await greyscalePng(maskPixels, plan.width, plan.height);
      const maskFile = new File([maskBlob], "mask.png", { type: "image/png" });
      await onApply(paddedSource, maskFile, maskPixels, plan.width, plan.height);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="space-y-4 text-sm">
      <div className="grid grid-cols-2 gap-3">
        {(
          [
            ["left", MASK_PAINTER.left, left, setLeft],
            ["right", MASK_PAINTER.right, right, setRight],
            ["top", MASK_PAINTER.top, top, setTop],
            ["bottom", MASK_PAINTER.bottom, bottom, setBottom],
          ] as const
        ).map(([id, label, val, setter]) => (
          <label key={id} className="flex flex-col gap-1 text-xs">
            <span className="font-medium">{label}</span>
            <input
              type="number"
              min={0}
              max={MAX_EXTEND_SIDE}
              step={step}
              value={val}
              onChange={(e) => setter(Math.max(0, Math.min(MAX_EXTEND_SIDE, Number(e.target.value) || 0)))}
              className={`${BOX} w-full`}
            />
          </label>
        ))}
      </div>

      <div className="flex flex-col items-center gap-2 rounded-xl border border-border bg-bg p-3">
        {url && (
          <img
            ref={imgRef}
            src={url}
            alt=""
            onLoad={(e) => onLoad(e.currentTarget)}
            onError={onError}
            className="max-h-36 rounded-md object-contain"
          />
        )}
        <p className="text-xs text-fg-muted tabular-nums">
          {plan ? `${plan.width} × ${plan.height} px` : MASK_PAINTER.tooBig}
        </p>
      </div>

      {failed && (
        <p role="alert" className="text-xs text-danger">
          {MASK_PAINTER.unreadable}
        </p>
      )}
      {!plan && (
        <p role="alert" className="text-xs text-danger">
          {MASK_PAINTER.tooBig}
        </p>
      )}
      {error && (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}
      <p className="text-xs text-fg-muted">{MASK_PAINTER.extendFoot}</p>

      <div className="flex justify-end gap-2">
        <button type="button" onClick={onCancel} className={SECONDARY_BUTTON}>
          {MASK_PAINTER.cancel}
        </button>
        <button
          type="button"
          disabled={saving || !loaded || !plan || totalAdded === 0}
          onClick={() => void apply()}
          className={`${PRIMARY_BUTTON} disabled:opacity-40`}
        >
          {MASK_PAINTER.done}
        </button>
      </div>
    </div>
  );
}
