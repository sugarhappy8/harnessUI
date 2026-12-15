/** [0.5.0 A8.3] Stored once Talk has shown the first-time headphones tip on this computer.
 *  Kept beside `src/lib/theme.ts` so Talk's own modules stay free of browser storage calls;
 *  holds only a one-bit seen flag (never audio or transcript). */
export const TALK_TIP_KEY = "harnessui.talkTipSeen";

export function readTalkTipSeen(): boolean {
  try {
    return window.localStorage.getItem(TALK_TIP_KEY) === "1";
  } catch {
    return false;
  }
}

export function markTalkTipSeen(): void {
  try {
    window.localStorage.setItem(TALK_TIP_KEY, "1");
  } catch {
    // Storage failure shows the tip without throwing (0.5.0 A8.3).
  }
}
