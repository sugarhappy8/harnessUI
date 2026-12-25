import { describe, expect, it } from "vitest";
import {
  borderMask,
  clearStrokes,
  crc32,
  emptyMaskHistory,
  greyscalePng,
  maskPng,
  padPlan,
  pushStroke,
  rasterize,
  screenToPicture,
  undoStroke,
  type Stroke,
} from "./mask";

describe("Studio mask math (C8.1 / C8.4)", () => {
  it("maps a pointer on a scaled-down picture to picture pixels", () => {
    const pt = screenToPicture({ x: 256, y: 192 }, { left: 0, top: 0, width: 512, height: 384 }, 1024, 768);
    expect(pt).toEqual({ x: 512, y: 384 });
    // Clamps out-of-bounds pointer positions.
    expect(screenToPicture({ x: -10, y: 900 }, { left: 10, top: 20, width: 512, height: 384 }, 1024, 768)).toEqual({
      x: 0,
      y: 768,
    });
  });

  it("undo removes only the last stroke", () => {
    let h = emptyMaskHistory();
    const s1: Stroke = { tool: "brush", size: 20, soft: 0, points: [{ x: 10, y: 10 }] };
    const s2: Stroke = { tool: "brush", size: 20, soft: 0, points: [{ x: 40, y: 40 }] };
    h = pushStroke(h, s1, 100, 100);
    h = pushStroke(h, s2, 100, 100);
    expect(h.strokes).toHaveLength(2);
    h = undoStroke(h);
    expect(h.strokes).toEqual([s1]);
  });

  it("undo goes back at least 30 strokes", () => {
    let h = emptyMaskHistory();
    for (let i = 0; i < 40; i++) {
      h = pushStroke(h, { tool: "brush", size: 10, soft: 0, points: [{ x: i, y: i }] }, 100, 100);
    }
    expect(h.strokes).toHaveLength(40);
    for (let i = 0; i < 35; i++) {
      h = undoStroke(h);
    }
    expect(h.strokes).toHaveLength(5);
  });

  it("clear empties the strokes and invert is kept separately", () => {
    let h = emptyMaskHistory();
    h = { ...pushStroke(h, { tool: "brush", size: 20, soft: 0, points: [{ x: 5, y: 5 }] }, 50, 50), inverted: true };
    const cleared = clearStrokes(h);
    expect(cleared.strokes).toHaveLength(0);
    expect(cleared.base).toBeNull();
    expect(cleared.inverted).toBe(true);
  });

  it("a brush stroke is white in the middle and soft at its edge", () => {
    const stroke: Stroke = { tool: "brush", size: 40, soft: 10, points: [{ x: 50, y: 50 }] };
    const pixels = rasterize([stroke], false, 100, 100);
    // Center is solid white (255).
    expect(pixels[50 * 100 + 50]).toBe(255);
    // Mid-feather (~15 px from center: between inner=10 and radius=20) is strictly between 0 and 255.
    const edgeVal = pixels[50 * 100 + 65];
    expect(edgeVal).toBeGreaterThan(0);
    expect(edgeVal).toBeLessThan(255);
    // Outside radius is 0.
    expect(pixels[50 * 100 + 75]).toBe(0);
  });

  it("an eraser stroke removes what a brush painted", () => {
    const brush: Stroke = { tool: "brush", size: 40, soft: 0, points: [{ x: 50, y: 50 }] };
    const eraser: Stroke = { tool: "eraser", size: 20, soft: 0, points: [{ x: 50, y: 50 }] };
    const pixels = rasterize([brush, eraser], false, 100, 100);
    expect(pixels[50 * 100 + 50]).toBe(0);
    // Outer ring painted by brush but outside eraser stays white.
    expect(pixels[50 * 100 + 65]).toBe(255);
  });

  it("invert flips every byte", () => {
    const stroke: Stroke = { tool: "brush", size: 20, soft: 0, points: [{ x: 50, y: 50 }] };
    const normal = rasterize([stroke], false, 100, 100);
    const flipped = rasterize([stroke], true, 100, 100);
    expect(normal[50 * 100 + 50]).toBe(255);
    expect(flipped[50 * 100 + 50]).toBe(0);
    expect(normal[0]).toBe(0);
    expect(flipped[0]).toBe(255);
  });

  it("a mask PNG is the picture's size", async () => {
    const stroke: Stroke = { tool: "brush", size: 40, soft: 4, points: [{ x: 200, y: 200 }] };
    const blob = await maskPng([stroke], false, 1024, 768);
    expect(blob.type).toBe("image/png");
    const bytes = new Uint8Array(await blob.arrayBuffer());
    // PNG signature.
    expect(Array.from(bytes.slice(0, 8))).toEqual([137, 80, 78, 71, 13, 10, 26, 10]);
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    // Walk chunks and verify every CRC-32 plus IHDR fields.
    let offset = 8;
    const seen: string[] = [];
    while (offset < bytes.length) {
      const length = view.getUint32(offset, false);
      const type = String.fromCharCode(...bytes.slice(offset + 4, offset + 8));
      const dataStart = offset + 8;
      const crcStored = view.getUint32(dataStart + length, false);
      const crcComputed = crc32(bytes.slice(offset + 4, dataStart + length));
      expect(crcStored).toBe(crcComputed);
      if (type === "IHDR") {
        expect(view.getUint32(dataStart, false)).toBe(1024);
        expect(view.getUint32(dataStart + 4, false)).toBe(768);
        expect(bytes[dataStart + 8]).toBe(8); // 8-bit
        expect(bytes[dataStart + 9]).toBe(0); // greyscale
      }
      seen.push(type);
      offset = dataStart + length + 4;
    }
    expect(seen).toEqual(["IHDR", "IDAT", "IEND"]);
  });

  it("pads the picture and masks only the new border", () => {
    const plan = padPlan(256, 256, { left: 64, right: 0, top: 32, bottom: 0 }, 16, 1024);
    expect(plan).not.toBeNull();
    expect(plan?.width).toBe(320);
    expect(plan?.height).toBe(288);
    const mask = borderMask(plan!);
    // Top-left border is white (255).
    expect(mask[0]).toBe(255);
    // Original top-left corner at (64, 32) is black (0).
    expect(mask[32 * 320 + 64]).toBe(0);
    // Original bottom-right corner at (319, 287) is black (0).
    expect(mask[287 * 320 + 319]).toBe(0);
    // Left border adjacent to original is white (255).
    expect(mask[32 * 320 + 63]).toBe(255);
  });

  it("refuses an extended picture past the model's largest side", () => {
    const plan = padPlan(1024, 1024, { left: 256, right: 256, top: 0, bottom: 0 }, 64, 1280);
    expect(plan).toBeNull();
  });

  it("rejects cleanly when CompressionStream writer fails (TAIL-09)", async () => {
    const orig = globalThis.CompressionStream;
    class BrokenStream {
      writable = {
        getWriter: () => ({
          write: () => Promise.reject(new Error("compress write failed")),
          close: () => Promise.resolve(),
        }),
      };
      readable = {
        getReader: () => ({
          read: () => Promise.resolve({ done: true, value: undefined }),
          cancel: () => Promise.resolve(),
        }),
      };
    }
    globalThis.CompressionStream = BrokenStream as unknown as typeof CompressionStream;
    try {
      await expect(greyscalePng(new Uint8Array(4), 2, 2)).rejects.toThrow("compress write failed");
    } finally {
      globalThis.CompressionStream = orig;
    }
  });
});
