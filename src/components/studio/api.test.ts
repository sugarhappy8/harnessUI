// Where a native drop landed: Tauri hands the handler Windows' place in the screen's pixels, and
// macOS's and Linux's in points, both under the same type.
import { afterEach, expect, it, vi } from "vitest";

type Drop = { payload: { type: string; paths: string[]; position: { x: number; y: number } } };
const webview = vi.hoisted(() => ({ handler: (() => undefined) as (e: unknown) => void }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: async (handler: (e: unknown) => void) => {
      webview.handler = handler;
      return () => undefined;
    },
  }),
}));

const { onNativeDrop } = await import("./api");

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140.0.0.0 Edg/140.0.0.0";

it.each([
  ["macOS", MAC, { x: 300, y: 200 }],
  ["Linux", LINUX, { x: 300, y: 200 }],
  ["Windows", WINDOWS, { x: 150, y: 100 }],
])("on %s at 200%% a drop is given in CSS pixels", async (_os, userAgent, at) => {
  vi.spyOn(navigator, "userAgent", "get").mockReturnValue(userAgent);
  vi.stubGlobal("devicePixelRatio", 2);
  const heard = vi.fn();
  await onNativeDrop(heard);
  const drop: Drop = { payload: { type: "drop", paths: ["/a.png", "/b.png"], position: { x: 300, y: 200 } } };
  webview.handler(drop);
  expect(heard).toHaveBeenCalledWith(2, at);
});
