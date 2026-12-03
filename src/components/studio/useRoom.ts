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
 *
 * [Task M1] A line as wide as its own name, up to the room the page gives it (a model sheet's
 * row, a downloads list's), holds a hidden copy of the whole name (`data-cut-sizer`, `CutName`)
 * that keeps it that wide whatever is drawn: such a line whose copy is not clipped has room for
 * its name, and sets no room (with none clipped, the room has no end). A line of two lines
 * (`data-cut-lines="2"`) has room for twice as much, less a character for the place it wraps.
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
      let laidOut = false;
      for (const line of marked()) {
        const style = getComputedStyle(line);
        const inside = line.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0);
        if (inside <= 0) continue;
        laidOut = true;
        const sizer = line.querySelector<HTMLElement>("[data-cut-sizer]");
        const count = Number(line.dataset.cutLines) || 1;
        if (sizer) {
          const size = parseFloat(style.fontSize) || 0;
          const high = parseFloat(style.lineHeight) || size * 1.5;
          const fits = count > 1 ? sizer.scrollHeight <= count * high + 1 : sizer.scrollWidth <= sizer.clientWidth + 1;
          if (fits) continue;
          room = Math.min(room, count * (inside - SLACK) - (count - 1) * size);
        } else {
          room = Math.min(room, inside - SLACK);
        }
        font ||= style.font || `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
      }
      const next = laidOut ? { room, font } : null;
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
    // Every line has room for its name: none is cut, however wide.
    if (measured && !Number.isFinite(measured.room)) return { room: Infinity, width: unitCount };
    const width = measured ? widthIn(measured.font) : null;
    return measured && width ? { room: measured.room, width } : { room: unmeasured, width: unitCount };
  }, [measured, unmeasured]);
}
