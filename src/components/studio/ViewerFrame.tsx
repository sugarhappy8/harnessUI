import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { EASE, MOTION, move } from "../../lib/motion";

// How the viewer's picture arrives (docs/architecture/DESIGN.md): it grows out of the tile that was
// pressed, and goes one step to the side when the arrows move on. The tile's own small picture
// stands in until the whole one is read, so the view is never empty in between.

/** Result `outputId`'s tile in the stream or the grid under the viewer, if it is there. */
function tileOf(outputId: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-output-tile="${CSS.escape(outputId)}"]`);
}

/** From what a picture of `w` × `h`, shown whole and never enlarged in `frame`, starts to grow
 *  where `tile` stands. `null` when the tile is out of sight. */
export function growFrom(
  tile: Pick<DOMRect, "left" | "top" | "width" | "height">,
  frame: Pick<DOMRect, "left" | "top" | "width" | "height">,
  [w, h]: readonly [number, number],
): string | null {
  const seen =
    tile.width > 0 && tile.left < window.innerWidth && tile.left + tile.width > 0 && tile.top < window.innerHeight && tile.top + tile.height > 0;
  if (!seen || frame.width <= 0 || frame.height <= 0) return null;
  const fit = Math.min(1, frame.width / w, frame.height / h);
  const scale = Math.max(tile.width / (w * fit), tile.height / (h * fit));
  const x = tile.left + tile.width / 2 - (frame.left + frame.width / 2);
  const y = tile.top + tile.height / 2 - (frame.top + frame.height / 2);
  return `translate(${x}px, ${y}px) scale(${scale})`;
}

/** The tile's own picture at the size of the whole one, until that is read. */
export function StandIn(props: { outputId: string; sides: readonly [number, number] }) {
  const [src] = useState(() => tileOf(props.outputId)?.querySelector("img")?.getAttribute("src") ?? null);
  const [width, height] = props.sides;
  if (!src) return null;
  return (
    <img
      src={src}
      alt=""
      aria-hidden
      data-stand-in
      style={{ width, height }}
      className="absolute inset-0 m-auto max-h-full max-w-full object-contain"
    />
  );
}

/** The place of the result in the viewer. `index`: where it is among its run's results, which says
 *  the side the next one comes from. `sides`: its size, when that is known. */
export function ViewerFrame(props: { outputId: string; index: number; sides: readonly [number, number] | null; children: ReactNode }) {
  const { outputId, index, sides } = props;
  const frame = useRef<HTMLDivElement>(null);
  const last = useRef<{ outputId: string; index: number } | null>(null);
  useLayoutEffect(() => {
    const was = last.current;
    last.current = { outputId, index };
    const el = frame.current;
    if (!el || was?.outputId === outputId) return;
    if (was === null) {
      const tile = tileOf(outputId);
      const from = tile && sides ? growFrom(tile.getBoundingClientRect(), el.getBoundingClientRect(), sides) : null;
      if (from) move(el, [{ transform: from }, { transform: "none" }], { ms: MOTION.slow, ease: EASE.out, name: "step" });
      return;
    }
    const by = index < was.index ? -16 : 16;
    move(el, [{ opacity: 0.3, transform: `translateX(${by}px)` }, { opacity: 1, transform: "none" }], { ms: MOTION.quick, name: "step" });
  }, [outputId, index, sides]);
  return (
    <div ref={frame} data-viewer-frame className="relative flex size-full items-center justify-center">
      {props.children}
    </div>
  );
}
