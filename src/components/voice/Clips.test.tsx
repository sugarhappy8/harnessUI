// Voice's clips (0.3.0 Task W2, design 6.1): each clip a card, newest first; "Nothing made yet."
// before any is made; *Show older* while an older page exists (the backend pages them 30 at a
// time); and the card of a clip just started brought into sight.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import type { VoiceClip, VoiceClipsPage } from "./types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
}));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));
// Each card's player, counted as it is drawn (Task WW3): which cards a clip's event draws again.
const drawn = vi.hoisted(() => new Map<string, number>());
vi.mock("./Player", async (original) => {
  const real = await original<typeof import("./Player")>();
  return {
    ...real,
    Player: (props: Parameters<typeof real.Player>[0]) => {
      drawn.set(props.clip.id, (drawn.get(props.clip.id) ?? 0) + 1);
      return real.Player(props);
    },
  };
});

const api = await import("./api");
const { clip, CLIPS, KOKORO, models, PREFS, QWEN } = await import("./testing/fixtures");
const { click, downloadListener, flush, heard, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

const NOT_READ: ErrorInfo = {
  code: "store_failed",
  message: "The older clips could not be read.",
  nextStep: "Try again.",
  details: "database is locked",
};

/** `count` finished clips, the newest first: "Clip 1" is the newest of the page starting at `from`. */
function page(count: number, from = 1): VoiceClip[] {
  return Array.from({ length: count }, (_, i) => {
    const n = from + i;
    const made = new Date(Date.UTC(2026, 10, 30, 12, 0, 0) - n * 60_000).toISOString();
    return clip({ id: `clip-${String(n).padStart(3, "0")}`, firstLine: `Clip ${n}`, text: `Clip ${n}`, createdAt: made });
  });
}

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
});
afterEach(cleanup);

const list = () => screen.getByRole("region", { name: "Clips" });
/** The cards' headings, top to bottom. (Read from the page itself: with dozens of cards, finding
 *  each by its role takes jsdom seconds.) */
const firstLines = () => Array.from(list().querySelectorAll("article[data-voice-clip] h3")).map((h) => h.textContent);

describe("the clips", () => {
  it("say nothing was made yet, with a model and no clip", async () => {
    await showVoice({ models: models([KOKORO]) });
    within(list()).getByText("Nothing made yet.");
    expect(within(list()).queryByRole("article")).toBeNull();
    expect(screen.queryByRole("button", { name: "Show older" })).toBeNull();
  });

  it("are cards, newest first, and a clip the backend reports joins them at the top", async () => {
    await showVoice({ models: models([KOKORO, QWEN]), prefs: { ...PREFS, defaultModelId: KOKORO.id }, clips: CLIPS });
    expect(screen.queryByText("Nothing made yet.")).toBeNull();
    expect(firstLines()).toEqual([
      "Mira: Where were you?",
      "Chapter one. The house stood at the end of the lane.",
      "Bob: This line has no voice of its own.",
      "A long story that could not be finished.",
    ]);
    await act(async () => heard.clip!({ ...CLIPS[1]!, id: "clip-9", seq: 1, firstLine: "One more.", createdAt: "2026-11-30T10:00:00Z" }));
    expect(firstLines()[0]).toBe("One more.");
    expect(firstLines()).toHaveLength(5);
  });

  // Task X1: the backend forgets a clip cancelled before any piece was made, and its last event
  // says it stopped with piecesDone 0 (clips.rs `finish`). That card goes; a copy of it read
  // before (a page on its way, with a lower seq) does not bring it back.
  it("drop a clip that stopped before anything was made, as the backend forgets it", async () => {
    await showVoice({ models: models([KOKORO]) });
    const working = clip({ id: "clip-7", seq: 1, state: "working", piecesDone: 0, piecesTotal: 3, seconds: 0, firstLine: "Cancelled soon." });
    await act(async () => heard.clip!(working));
    expect(firstLines()).toEqual(["Cancelled soon."]);
    await act(async () => heard.clip!({ ...working, seq: 5, state: "stopped" }));
    expect(firstLines()).toEqual([]);
    within(list()).getByText("Nothing made yet.");
    await act(async () => useVoice.getState().applyClip(working));
    expect(firstLines()).toEqual([]);
    // One stopped after a piece was made is kept, with what was made.
    await act(async () => heard.clip!(clip({ id: "clip-8", seq: 5, state: "stopped", piecesDone: 1, piecesTotal: 3, firstLine: "Stopped later." })));
    expect(firstLines()).toEqual(["Stopped later."]);
  });
});

describe("Show older", () => {
  it("is there while an older page exists; it reads that page with its cursor and adds its clips below", async () => {
    // A full page of 30, as the backend pages them, and 12 older.
    await showVoice({ models: models([KOKORO]), clips: page(30), next: "cursor-30" });
    expect(firstLines()).toHaveLength(30);
    vi.mocked(api.voiceClips).mockResolvedValue({ clips: page(12, 31), next: null });
    const older = within(list()).getByText("Show older") as HTMLButtonElement;
    expect(older.tagName).toBe("BUTTON");
    // Under the clips shown, where the older ones go.
    const cards = list().querySelectorAll("article");
    expect(cards[cards.length - 1]!.compareDocumentPosition(older) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await click(older);
    expect(api.voiceClips).toHaveBeenLastCalledWith("cursor-30");
    const lines = firstLines();
    expect(lines).toHaveLength(42);
    expect(lines.slice(28, 32)).toEqual(["Clip 29", "Clip 30", "Clip 31", "Clip 32"]);
    expect(lines[41]).toBe("Clip 42");
    // That was the last page.
    expect(within(list()).queryByText("Show older")).toBeNull();
  }, 20_000);

  it("stays while yet another page exists, and reads each page once however fast it is pressed", async () => {
    await showVoice({ models: models([KOKORO]), clips: page(4), next: "cursor-4" });
    let answer: (p: VoiceClipsPage) => void = () => undefined;
    vi.mocked(api.voiceClips).mockClear();
    vi.mocked(api.voiceClips).mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const older = screen.getByRole("button", { name: "Show older" }) as HTMLButtonElement;
    await act(async () => {
      fireEvent.click(older);
      fireEvent.click(older);
    });
    expect(older.disabled).toBe(true);
    expect(api.voiceClips).toHaveBeenCalledTimes(1);
    await act(async () => answer({ clips: page(4, 5), next: "cursor-8" }));
    await flush();
    expect(firstLines()).toHaveLength(8);
    expect((screen.getByRole("button", { name: "Show older" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("an older page that cannot be read is said on the banner, and Show older stays to be pressed again", async () => {
    await showVoice({ models: models([KOKORO]), clips: page(4), next: "cursor-4" });
    vi.mocked(api.voiceClips).mockRejectedValue(NOT_READ);
    await click(screen.getByRole("button", { name: "Show older" }));
    within(screen.getByRole("alert")).getByText("The older clips could not be read.");
    expect(firstLines()).toHaveLength(4);
    expect((screen.getByRole("button", { name: "Show older" }) as HTMLButtonElement).disabled).toBe(false);
  });
});

describe("a clip just started", () => {
  it("has its card brought into sight at the top of the clips", async () => {
    await showVoice({ models: models([KOKORO]), clips: page(4), next: "cursor-4" });
    const scroller = screen.getByRole("main");
    scroller.scrollTop = 900;
    vi.mocked(api.voiceClipStart).mockResolvedValue(
      clip({ id: "new", seq: 1, text: "Good morning.", firstLine: "Good morning.", state: "working", piecesDone: 0, piecesTotal: 3, seconds: 0, createdAt: "2026-11-30T13:00:00Z" }),
    );
    await act(async () => {
      fireEvent.change(screen.getByRole("textbox", { name: "Text to speak" }), { target: { value: "Good morning." } });
    });
    await click(screen.getByRole("button", { name: "Create" }));
    expect(firstLines()[0]).toBe("Good morning.");
    expect(scroller.scrollTop).toBe(0);
    // A clip that only changes state later does not move the page again.
    scroller.scrollTop = 400;
    await act(async () => heard.clip!(clip({ id: "new", seq: 2, firstLine: "Good morning.", state: "done", createdAt: "2026-11-30T13:00:00Z" })));
    expect(scroller.scrollTop).toBe(400);
  });
});

describe("a clip's event (Task WW3)", () => {
  it("draws that clip's card again, not every card held, and keeps the others in their places", async () => {
    const held = page(30);
    await showVoice({ models: models([KOKORO]), prefs: { ...PREFS, defaultModelId: KOKORO.id }, clips: held });
    expect(firstLines()).toHaveLength(30);
    const before = useVoice.getState().clips;
    drawn.clear();
    const changed = { ...held[4]!, seq: held[4]!.seq + 1, voiceLabel: "Mira" };
    act(() => useVoice.getState().applyClip(changed));
    expect([...drawn.keys()]).toEqual([changed.id]);
    const after = useVoice.getState().clips;
    expect(after[4]).toBe(changed);
    expect(after.filter((_, i) => i !== 4).every((c, i) => c === before.filter((_, j) => j !== 4)[i])).toBe(true);
    expect(firstLines()).toEqual(held.map((c) => c.firstLine));
    // A copy that is not newer changes nothing at all.
    act(() => useVoice.getState().applyClip({ ...held[7]!, voiceLabel: "Tom" }));
    expect(useVoice.getState().clips).toBe(after);
  });
});

