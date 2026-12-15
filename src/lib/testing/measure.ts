// [0.5.0 B1.1] Test helper: stubs ResizeObserver and element widths so jsdom tests can drive
// `useWide` across compact and wide thresholds.
import { vi } from "vitest";

export interface MeasureStub {
  setWidth(width: number): void;
  restore(): void;
}

/** Stubs `ResizeObserver` and `getBoundingClientRect` width (optionally scoped to elements matching
 *  `selector`, default all elements) so `setWidth` updates the measured width and notifies observers. */
export function stubMeasure(initialWidth: number, selector?: string): MeasureStub {
  let current = initialWidth;
  const observers = new Set<{ cb: ResizeObserverCallback; targets: Set<Element> }>();
  const origRO = globalThis.ResizeObserver;
  const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const matches = !selector || this.matches(selector);
    const w = matches ? current : 0;
    return {
      width: w,
      height: w > 0 ? 48 : 0,
      top: 0,
      left: 0,
      right: w,
      bottom: w > 0 ? 48 : 0,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    } as DOMRect;
  });

  class FakeResizeObserver {
    private entry: { cb: ResizeObserverCallback; targets: Set<Element> };
    constructor(cb: ResizeObserverCallback) {
      this.entry = { cb, targets: new Set() };
      observers.add(this.entry);
    }
    observe(target: Element) {
      this.entry.targets.add(target);
    }
    unobserve(target: Element) {
      this.entry.targets.delete(target);
    }
    disconnect() {
      this.entry.targets.clear();
      observers.delete(this.entry);
    }
  }
  vi.stubGlobal("ResizeObserver", FakeResizeObserver);

  return {
    setWidth(width: number) {
      current = width;
      for (const o of [...observers]) {
        const entries = [...o.targets].map((target) => ({ target }) as ResizeObserverEntry);
        if (entries.length > 0) o.cb(entries, {} as ResizeObserver);
      }
    },
    restore() {
      observers.clear();
      rectSpy.mockRestore();
      vi.stubGlobal("ResizeObserver", origRO);
    },
  };
}
