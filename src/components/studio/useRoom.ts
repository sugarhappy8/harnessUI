import { useLayoutEffect, useMemo, useState, type RefObject } from "react";
import { unitCount, type Width } from "./middleCut";

// The room lines of text have on the page, for `middleCut` (known item D15, fix round 1): a
// name is cut to the room it really has, in the font it is really drawn in, whatever the
// window's width or the computer's font. Nothing is measured where nothing is laid out (a
// test): the room is then a number of characters.

/** The room a line of text has, and how wide a text is on it, in the same unit. */
export interface Room {
  room: number;
  width: Width;
}

/** Pixels kept free at a line's end: a text is not drawn to the last fraction as wide as it is
 *  measured. */
const SLACK = 2;

let pen: CanvasRenderingContext2D | null | undefined;

/** How wide a text is drawn in `font`, in pixels; `null` in a webview that cannot say. */
function widthIn(font: string): Width | null {
  if (pen === undefined) pen = document.createElement("canvas").getContext("2d");
  const drawing = pen;
  if (!drawing) return null;
  return (text) => {
    drawing.font = font;
    return drawing.measureText(text).width;
  };
}

/**
 * The room the lines marked `data-cut="<mark>"` inside `container` have for their text: the
 * narrowest line's, so that the names of one list are cut alike. Measured once the page is laid
 * out, and again when the container or a line changes size; until then, and where nothing is
 * laid out, `unmeasured` characters. `lines` says which lines there are: it changes when they
 * do.
 */
export function useRoom(container: RefObject<HTMLElement | null>, mark: string, unmeasured: number, lines: string): Room {
  const [measured, setMeasured] = useState<{ room: number; font: string } | null>(null);
  useLayoutEffect(() => {
    const el = container.current;
    if (!el) return;
    const marked = () => Array.from(el.querySelectorAll<HTMLElement>(`[data-cut="${mark}"]`));
    const measure = () => {
      let room = Infinity;
      let font = "";
      for (const line of marked()) {
        const style = getComputedStyle(line);
        const inside = line.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0);
        if (inside <= 0) continue;
        room = Math.min(room, inside);
        font ||= style.font || `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
      }
      const next = Number.isFinite(room) ? { room: room - SLACK, font } : null;
      setMeasured((now) => (now?.room === next?.room && now?.font === next?.font ? now : next));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    for (const line of marked()) observer.observe(line);
    return () => observer.disconnect();
  }, [container, mark, lines]);
  return useMemo(() => {
    const width = measured ? widthIn(measured.font) : null;
    return measured && width ? { room: measured.room, width } : { room: unmeasured, width: unitCount };
  }, [measured, unmeasured]);
}
