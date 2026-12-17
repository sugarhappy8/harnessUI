// Measures long-chat streaming performance against the preview server (D6.1 / D6.2 / D6.3).
//
// Usage:
//   npm run preview:serve   # in one terminal (default http://127.0.0.1:4173)
//   node e2e/preview/longchat.mjs [url]
//
// Opens `/?longchat=1000`, sends one message (which streams 300 saved tool steps + reply),
// records browser Long Tasks (> 50 ms), total turn time, and IPC `get_chat` vs
// `get_messages_after` counts, then scrolls the message list to check frame cadence.
import { chromium } from "playwright";

const baseUrl = process.argv[2] ?? "http://127.0.0.1:4173";
const target = `${baseUrl.replace(/\/$/, "")}/?longchat=1000`;

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1200, height: 800 } });

await page.addInitScript(() => {
  const longTasks = [];
  window.__longchatMetrics = { longTasks };
  if (typeof PerformanceObserver !== "undefined") {
    try {
      const obs = new PerformanceObserver((list) => {
        for (const entry of list.getEntries()) {
          longTasks.push({ start: entry.startTime, duration: entry.duration });
        }
      });
      obs.observe({ type: "longtask", buffered: true });
    } catch {
      // Older Chromium builds may not expose longtask.
    }
  }
});

const tLoadStart = Date.now();
await page.goto(target, { waitUntil: "networkidle" });
await page.locator("textarea").waitFor({ state: "visible", timeout: 15_000 });
const loadMs = Date.now() - tLoadStart;

const before = await page.evaluate(() => ({
  counters: { ...(window.__preview?.counters ?? {}) },
  longTasks: window.__longchatMetrics.longTasks.length,
}));

const tTurnStart = Date.now();
await page.locator("textarea").fill("Run the 300-step check.");
await page.locator("textarea").press("Enter");
// Wait for the streamed reply to finish (Stop button disappears, Send returns).
await page.locator('button[aria-label="Stop"]').waitFor({ state: "visible", timeout: 10_000 }).catch(() => {});
await page.locator('button[aria-label="Stop"]').waitFor({ state: "detached", timeout: 60_000 });
const turnMs = Date.now() - tTurnStart;

// Scroll pass: measure frame deltas while scrolling up 20 steps.
const scrollStats = await page.evaluate(async () => {
  const scroller = document.querySelector("[data-chat-scroller]") ?? document.querySelector("main .overflow-y-auto");
  if (!scroller) return { frames: 0, maxFrameMs: 0, dropped: 0 };
  const deltas = [];
  let prev = performance.now();
  for (let i = 0; i < 20; i++) {
    scroller.scrollTop = Math.max(0, scroller.scrollTop - 120);
    await new Promise((r) => requestAnimationFrame(r));
    const now = performance.now();
    deltas.push(now - prev);
    prev = now;
  }
  return {
    frames: deltas.length,
    maxFrameMs: Math.round(Math.max(...deltas) * 10) / 10,
    dropped: deltas.filter((d) => d > 33.4).length,
  };
});

const after = await page.evaluate(() => ({
  counters: { ...(window.__preview?.counters ?? {}) },
  longTasks: window.__longchatMetrics.longTasks,
}));

const turnLongTasks = after.longTasks.slice(before.longTasks);
const maxLongTaskMs =
  turnLongTasks.length > 0 ? Math.round(Math.max(...turnLongTasks.map((t) => t.duration)) * 10) / 10 : 0;

const summary = {
  target,
  loadMs,
  turnMs,
  getChatDuringTurn: (after.counters.getChat ?? 0) - (before.counters.getChat ?? 0),
  getMessagesAfterDuringTurn: (after.counters.getMessagesAfter ?? 0) - (before.counters.getMessagesAfter ?? 0),
  longTaskCount: turnLongTasks.length,
  maxLongTaskMs,
  scrollStats,
};

console.log(JSON.stringify(summary, null, 2));
await browser.close();
