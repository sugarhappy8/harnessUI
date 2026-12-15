import { useLayoutEffect, useState, type RefObject } from "react";

/** [0.5.0 B1.1] Whether `ref`'s element is at least `rem` root font sizes wide, followed as it is
 *  resized. A width of 0 (jsdom, or a hidden section) never changes the answer: before the first
 *  non-zero measurement it returns `unmeasured`; after one, it keeps the last answer. */
export function useWide(ref: RefObject<HTMLElement | null>, rem: number, unmeasured: boolean): boolean {
  const [wide, setWide] = useState(unmeasured);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      const width = el.getBoundingClientRect().width;
      if (width === 0) return;
      const rootRem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      setWide(width >= rem * rootRem);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref, rem]);
  return wide;
}
