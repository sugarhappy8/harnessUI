// [0.7.0 C8.1 / C8.4] Pure TypeScript mask painting math, 8-bit greyscale PNG encoding, and
// Extend-the-picture padding plan. No React and no canvas dependency so it runs identically in
// WebKit (macOS 13.3+), Chromium/WebView2, and Vitest jsdom.

export interface MaskPoint {
  x: number;
  y: number;
}

export interface Stroke {
  tool: "brush" | "eraser";
  /** Diameter in picture pixels (5–200). */
  size: number;
  /** Feather width in picture pixels (0–50). */
  soft: number;
  points: MaskPoint[];
}

export interface MaskHistory {
  /** Base greyscale bytes folded from strokes beyond MAX_HISTORY_STROKES, if any. */
  base: Uint8Array | null;
  baseWidth: number;
  baseHeight: number;
  strokes: Stroke[];
  inverted: boolean;
}

export const MAX_HISTORY_STROKES = 200;

export function emptyMaskHistory(): MaskHistory {
  return { base: null, baseWidth: 0, baseHeight: 0, strokes: [], inverted: false };
}

/** Maps a pointer position in client coordinates over `rect` to picture pixel coordinates,
 *  clamped to `[0, width]` × `[0, height]`. */
export function screenToPicture(
  point: { x: number; y: number },
  rect: { left: number; top: number; width: number; height: number },
  width: number,
  height: number,
): MaskPoint {
  if (rect.width <= 0 || rect.height <= 0 || width <= 0 || height <= 0) {
    return { x: 0, y: 0 };
  }
  const nx = (point.x - rect.left) / rect.width;
  const ny = (point.y - rect.top) / rect.height;
  return {
    x: Math.max(0, Math.min(width, nx * width)),
    y: Math.max(0, Math.min(height, ny * height)),
  };
}

/** Stamps a single disc centered at `(cx, cy)` with radius `r` and feather `soft` into `buf`. */
function stampDisc(
  buf: Uint8Array,
  width: number,
  height: number,
  cx: number,
  cy: number,
  radius: number,
  soft: number,
  eraser: boolean,
): void {
  const r = Math.max(0.5, radius);
  const inner = Math.max(0, r - Math.max(0, soft));
  const minX = Math.max(0, Math.floor(cx - r));
  const maxX = Math.min(width - 1, Math.ceil(cx + r));
  const minY = Math.max(0, Math.floor(cy - r));
  const maxY = Math.min(height - 1, Math.ceil(cy + r));
  const r2 = r * r;
  const span = Math.max(1e-6, r - inner);

  for (let y = minY; y <= maxY; y++) {
    const dy = y + 0.5 - cy;
    const dy2 = dy * dy;
    const row = y * width;
    for (let x = minX; x <= maxX; x++) {
      const dx = x + 0.5 - cx;
      const d2 = dx * dx + dy2;
      if (d2 > r2) continue;
      const dist = Math.sqrt(d2);
      const alpha = dist <= inner ? 255 : Math.round(((r - dist) / span) * 255);
      if (alpha <= 0) continue;
      const idx = row + x;
      const cur = buf[idx] ?? 0;
      if (eraser) {
        const next = 255 - alpha;
        if (next < cur) buf[idx] = next;
      } else if (alpha > cur) {
        buf[idx] = alpha;
      }
    }
  }
}

/** Draws one stroke into `buf` at the given scale factor (1 = picture pixels). */
function applyStroke(buf: Uint8Array, width: number, height: number, stroke: Stroke, scale: number): void {
  const pts = stroke.points;
  const first = pts[0];
  if (!first) return;
  const radius = Math.max(0.5, (stroke.size * scale) / 2);
  const soft = Math.max(0, stroke.soft * scale);
  const step = Math.max(1, (stroke.size * scale) / 4);
  const eraser = stroke.tool === "eraser";

  stampDisc(buf, width, height, first.x * scale, first.y * scale, radius, soft, eraser);
  for (let i = 1; i < pts.length; i++) {
    const prev = pts[i - 1];
    const curr = pts[i];
    if (!prev || !curr) continue;
    const ax = prev.x * scale;
    const ay = prev.y * scale;
    const bx = curr.x * scale;
    const by = curr.y * scale;
    const dist = Math.hypot(bx - ax, by - ay);
    const steps = Math.max(1, Math.ceil(dist / step));
    for (let s = 1; s <= steps; s++) {
      const t = s / steps;
      stampDisc(buf, width, height, ax + (bx - ax) * t, ay + (by - ay) * t, radius, soft, eraser);
    }
  }
}

/** Rasterizes `strokes` into an 8-bit greyscale mask (`0` = keep, `255` = change).
 *  `scale` allows drawing a smaller preview copy for the on-screen tint overlay. */
export function rasterize(
  strokes: readonly Stroke[],
  inverted: boolean,
  width: number,
  height: number,
  scale = 1,
  base: Uint8Array | null = null,
): Uint8Array {
  const outW = Math.max(1, Math.round(width * scale));
  const outH = Math.max(1, Math.round(height * scale));
  const buf = new Uint8Array(outW * outH);
  if (base && base.length === buf.length) {
    buf.set(base);
  } else if (base && width > 0 && height > 0 && base.length === width * height) {
    // Nearest-neighbour downsample base layer for preview overlay.
    for (let y = 0; y < outH; y++) {
      const sy = Math.min(height - 1, Math.floor(y / scale));
      const dstRow = y * outW;
      const srcRow = sy * width;
      for (let x = 0; x < outW; x++) {
        const sx = Math.min(width - 1, Math.floor(x / scale));
        buf[dstRow + x] = base[srcRow + sx] ?? 0;
      }
    }
  }
  for (const stroke of strokes) {
    applyStroke(buf, outW, outH, stroke, scale);
  }
  if (inverted) {
    for (let i = 0; i < buf.length; i++) {
      buf[i] = 255 - (buf[i] ?? 0);
    }
  }
  return buf;
}

/** Appends a stroke while keeping at most `MAX_HISTORY_STROKES` entries; if exceeded, the oldest
 *  stroke is folded into `base` so Undo still steps back well past 30 strokes. */
export function pushStroke(history: MaskHistory, stroke: Stroke, width: number, height: number): MaskHistory {
  const strokes = [...history.strokes, stroke];
  if (strokes.length <= MAX_HISTORY_STROKES) {
    return { ...history, strokes };
  }
  const oldest = strokes[0];
  const rest = strokes.slice(1);
  const nextBase = new Uint8Array(Math.max(1, width * height));
  if (history.base && history.baseWidth === width && history.baseHeight === height) {
    nextBase.set(history.base);
  }
  if (oldest) {
    applyStroke(nextBase, width, height, oldest, 1);
  }
  return {
    base: nextBase,
    baseWidth: width,
    baseHeight: height,
    strokes: rest,
    inverted: history.inverted,
  };
}

/** Removes only the last stroke. */
export function undoStroke(history: MaskHistory): MaskHistory {
  if (history.strokes.length === 0) return history;
  return { ...history, strokes: history.strokes.slice(0, -1) };
}

/** Empties strokes and base layer while keeping `inverted` separate. */
export function clearStrokes(history: MaskHistory): MaskHistory {
  return { base: null, baseWidth: 0, baseHeight: 0, strokes: [], inverted: history.inverted };
}

// ---- 8-bit greyscale PNG encoding (CRC-32 + CompressionStream("deflate")) --------------------

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) {
      c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[n] = c >>> 0;
  }
  return table;
})();

export function crc32(bytes: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) {
    c = (CRC_TABLE[(c ^ (bytes[i] ?? 0)) & 0xff] ?? 0) ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function adler32(bytes: Uint8Array): number {
  let s1 = 1;
  let s2 = 0;
  for (let i = 0; i < bytes.length; i++) {
    s1 = (s1 + (bytes[i] ?? 0)) % 65521;
    s2 = (s2 + s1) % 65521;
  }
  return ((s2 << 16) | s1) >>> 0;
}

/** Zlib-wrapped uncompressed stored blocks fallback when `CompressionStream` is absent. */
function zlibUncompressed(raw: Uint8Array): Uint8Array {
  const maxBlock = 65535;
  const blockCount = Math.max(1, Math.ceil(raw.length / maxBlock));
  const out = new Uint8Array(2 + raw.length + blockCount * 5 + 4);
  out[0] = 0x78;
  out[1] = 0x01;
  let dst = 2;
  let src = 0;
  for (let b = 0; b < blockCount; b++) {
    const len = Math.min(maxBlock, raw.length - src);
    const isFinal = b === blockCount - 1 ? 1 : 0;
    out[dst++] = isFinal;
    out[dst++] = len & 0xff;
    out[dst++] = (len >>> 8) & 0xff;
    const nlen = ~len & 0xffff;
    out[dst++] = nlen & 0xff;
    out[dst++] = (nlen >>> 8) & 0xff;
    out.set(raw.subarray(src, src + len), dst);
    dst += len;
    src += len;
  }
  const adler = adler32(raw);
  out[dst++] = (adler >>> 24) & 0xff;
  out[dst++] = (adler >>> 16) & 0xff;
  out[dst++] = (adler >>> 8) & 0xff;
  out[dst++] = adler & 0xff;
  return out.subarray(0, dst);
}

async function zlibDeflate(raw: Uint8Array): Promise<Uint8Array> {
  if (typeof CompressionStream === "undefined") {
    return zlibUncompressed(raw);
  }
  const cs = new CompressionStream("deflate");
  const writer = cs.writable.getWriter();
  const copy = new Uint8Array(raw.byteLength);
  copy.set(raw);
  const writeDone = writer.write(copy).then(() => writer.close());
  const chunks: Uint8Array[] = [];
  const reader = cs.readable.getReader();
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      chunks.push(value);
      total += value.byteLength;
    }
    await writeDone;
  } catch (err) {
    await reader.cancel(err).catch(() => undefined);
    await writeDone.catch(() => undefined);
    throw err;
  }
  const out = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

function pngChunk(type: string, data: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + data.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length, false);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  out.set(data, 8);
  const crc = crc32(out.subarray(4, 8 + data.length));
  view.setUint32(8 + data.length, crc, false);
  return out;
}

/** Encodes a `width × height` 8-bit greyscale buffer into a valid PNG Blob. */
export async function greyscalePng(pixels: Uint8Array, width: number, height: number): Promise<Blob> {
  if (width <= 0 || height <= 0 || pixels.length !== width * height) {
    throw new Error(`Invalid mask dimensions ${width}x${height} for ${pixels.length} bytes`);
  }
  const sig = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);

  const ihdrData = new Uint8Array(13);
  const ihdrView = new DataView(ihdrData.buffer);
  ihdrView.setUint32(0, width, false);
  ihdrView.setUint32(4, height, false);
  ihdrData[8] = 8; // bit depth: 8
  ihdrData[9] = 0; // colour type: 0 (greyscale)
  ihdrData[10] = 0; // compression: deflate
  ihdrData[11] = 0; // filter: adaptive
  ihdrData[12] = 0; // interlace: none
  const ihdr = pngChunk("IHDR", ihdrData);

  // Each scanline is prefixed with filter byte 0 (None).
  const stride = width + 1;
  const raw = new Uint8Array(stride * height);
  for (let y = 0; y < height; y++) {
    raw[y * stride] = 0;
    raw.set(pixels.subarray(y * width, (y + 1) * width), y * stride + 1);
  }
  const compressed = await zlibDeflate(raw);
  const idat = pngChunk("IDAT", compressed);
  const iend = pngChunk("IEND", new Uint8Array(0));

  const bytes = new Uint8Array(sig.length + ihdr.length + idat.length + iend.length);
  let offset = 0;
  for (const part of [sig, ihdr, idat, iend]) {
    bytes.set(part, offset);
    offset += part.length;
  }
  return new Blob([bytes], { type: "image/png" });
}

/** Rasterizes `strokes` (with optional `base` layer and `inverted` flag) and encodes as an 8-bit
 *  greyscale PNG Blob of size `width × height`. White (`255`) means "change this". */
export async function maskPng(
  strokes: readonly Stroke[],
  inverted: boolean,
  width: number,
  height: number,
  base: Uint8Array | null = null,
): Promise<Blob> {
  const pixels = rasterize(strokes, inverted, width, height, 1, base);
  return greyscalePng(pixels, width, height);
}

// ---- Extend the picture (C8.4) ---------------------------------------------------------------

export interface PadSides {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

export interface PadPlan {
  width: number;
  height: number;
  offsetX: number;
  offsetY: number;
  sourceWidth: number;
  sourceHeight: number;
  left: number;
  right: number;
  top: number;
  bottom: number;
}

export const MAX_EXTEND_SIDE = 512;

function roundToMultiple(value: number, multiple: number): number {
  const m = Math.max(1, Math.round(multiple));
  const clamped = Math.max(0, Math.min(MAX_EXTEND_SIDE, Math.round(value)));
  return Math.floor(clamped / m) * m;
}

/** Computes the extended picture dimensions and placement offsets. Each side is snapped to a
 *  multiple of `multiple` (0 to 512 px). Returns `null` if the resulting width or height exceeds
 *  `maxSide`. */
export function padPlan(
  width: number,
  height: number,
  sides: PadSides,
  multiple: number,
  maxSide: number,
): PadPlan | null {
  const left = roundToMultiple(sides.left, multiple);
  const right = roundToMultiple(sides.right, multiple);
  const top = roundToMultiple(sides.top, multiple);
  const bottom = roundToMultiple(sides.bottom, multiple);
  const outWidth = width + left + right;
  const outHeight = height + top + bottom;
  if (outWidth <= 0 || outHeight <= 0 || outWidth > maxSide || outHeight > maxSide) {
    return null;
  }
  return {
    width: outWidth,
    height: outHeight,
    offsetX: left,
    offsetY: top,
    sourceWidth: width,
    sourceHeight: height,
    left,
    right,
    top,
    bottom,
  };
}

/** Produces an 8-bit greyscale mask (`255` on the newly added border, `0` over the original
 *  picture) for `plan`. */
export function borderMask(plan: PadPlan): Uint8Array {
  const pixels = new Uint8Array(plan.width * plan.height);
  pixels.fill(255);
  for (let y = 0; y < plan.sourceHeight; y++) {
    const row = (plan.offsetY + y) * plan.width + plan.offsetX;
    pixels.fill(0, row, row + plan.sourceWidth);
  }
  return pixels;
}
