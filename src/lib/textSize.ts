/** [0.5.0 E1.2] Root text size choices in percent, stored in localStorage under "textSize" and
 *  applied before first paint by public/theme-boot.js. */
export const TEXT_SIZES = [90, 100, 110, 125, 150] as const;

export type TextSize = (typeof TEXT_SIZES)[number];

const STORAGE_KEY = "textSize";

export function loadTextSize(): TextSize {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw !== null) {
      const n = Number(raw);
      if ((TEXT_SIZES as readonly number[]).includes(n)) return n as TextSize;
    }
  } catch {
    // Storage can be unavailable; fall back to 100%.
  }
  return 100;
}

export function applyTextSize(pct: TextSize): void {
  document.documentElement.style.fontSize = `${pct}%`;
  // The room there is for the chat list and the Panel is counted in rem (lib/layout.ts): what
  // measures the window measures it again.
  window.dispatchEvent(new Event("resize"));
  try {
    window.localStorage.setItem(STORAGE_KEY, String(pct));
  } catch {
    // Not persisted; the choice still applies for this session.
  }
}
