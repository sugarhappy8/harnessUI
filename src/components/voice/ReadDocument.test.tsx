import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AUDIOBOOK_WORDS } from "../../lib/words";
import { useBooks } from "../../store/books";
import { useStudio } from "../../store/studio";
import { useVoice } from "../../store/voice";
import * as api from "./api";
import { ReadDocumentView } from "./ReadDocument";
import { CHATTERBOX, KOKORO, models, PREFS, QWEN, QWEN_READY, VOICES } from "./testing/fixtures";
import type { VoiceBook, VoiceBookChapter } from "./types";

const mocks = vi.hoisted(() => ({ drop: null as ((paths: string[]) => void) | null }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("./api", async (original) => ({ ...(await original<typeof import("./api")>()), voiceBooks: vi.fn() }));
vi.mock("../../lib/ipc", async (original) => ({
  ...(await original<typeof import("../../lib/ipc")>()),
  isTauri: () => true,
  onDroppedPaths: async (handler: (paths: string[]) => void) => {
    mocks.drop = handler;
    return () => undefined;
  },
}));
// The list Radix draws needs a browser's layout: here its options are plain buttons.
vi.mock("../ui/SelectField", () => ({
  SelectField: (p: { label: string; value: string | null; options: { value: string; label: string }[]; onChange(v: string): void }) => (
    <div role="group" aria-label={p.label} data-value={p.value ?? ""}>
      {p.options.map((o) => (
        <button key={o.value} type="button" onClick={() => p.onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  ),
}));

const INITIAL = useBooks.getState();
const INITIAL_VOICE = useVoice.getState();
let update: ReturnType<typeof vi.fn>;
let resume: ReturnType<typeof vi.fn>;
let open: ReturnType<typeof vi.fn>;

function chapter(n: number, patch: Partial<VoiceBookChapter> = {}): VoiceBookChapter {
  return { id: `c${n}`, idx: n, title: `Chapter ${n}`, chars: 10, skipped: false, state: "pending", partsDone: 0, partsTotal: 0, seconds: 0, ...patch };
}
function book(patch: Partial<VoiceBook> = {}): VoiceBook {
  return {
    id: "b1",
    title: "A book",
    sourceName: "a.epub",
    modelId: KOKORO.id,
    modelName: KOKORO.name,
    voiceLabel: "Default voice",
    state: "draft",
    pronunciations: [],
    chapters: [chapter(1)],
    partsDone: 0,
    partsTotal: 0,
    totalSeconds: 0,
    error: null,
    createdAt: "",
    updatedAt: "",
    ...patch,
  };
}
async function show(b: VoiceBook | null) {
  useBooks.setState({ loaded: true, books: b ? [b] : [], update, resume, open } as never);
  await act(async () => {
    render(<ReadDocumentView />);
  });
}
const press = (name: string) => act(async () => fireEvent.click(screen.getByRole("button", { name })));

beforeEach(() => {
  update = vi.fn(() => Promise.resolve(null));
  resume = vi.fn(() => Promise.resolve());
  open = vi.fn(() => Promise.resolve(null));
  useStudio.setState({ view: "voice" });
  useVoice.setState({ models: models([KOKORO, QWEN_READY, CHATTERBOX]), voices: VOICES, prefs: PREFS });
});
afterEach(() => {
  cleanup();
  useBooks.setState(INITIAL, true);
  useVoice.setState(INITIAL_VOICE, true);
  useStudio.setState({ view: "chat" });
});

describe("ReadDocumentView", () => {
  it("goes on with a finished document once a skipped chapter is ticked", async () => {
    await show(book({ state: "done", chapters: [chapter(1, { state: "done" }), chapter(2)] }));
    await press(AUDIOBOOK_WORDS.resume);
    expect(resume).toHaveBeenCalledWith("b1");
  });

  it("offers nothing more for a finished document whose other chapters are skipped", async () => {
    await show(book({ state: "done", chapters: [chapter(1, { state: "done" }), chapter(2, { skipped: true })] }));
    expect(screen.queryByRole("button", { name: AUDIOBOOK_WORDS.resume })).toBeNull();
  });

  it("shows no model as chosen while there is none, and Default sends Settings' own", async () => {
    useVoice.setState({ prefs: { ...PREFS, defaultModelId: KOKORO.id, defaultVoice: { kind: "builtIn", name: "af_bella" } } });
    await show(book({ modelId: null, modelName: "" }));
    expect(screen.getByRole("group", { name: "Voice model" }).getAttribute("data-value")).toBe("");
    await press("Default");
    expect(update).toHaveBeenCalledWith("b1", { modelId: KOKORO.id, voice: { kind: "builtIn", name: "af_bella" } });
  });

  it("gives a model with no voice of its own one of the person's, which can be changed", async () => {
    await show(book());
    expect(screen.queryByRole("group", { name: AUDIOBOOK_WORDS.voice })).toBeNull();
    await press(QWEN_READY.name);
    expect(update).toHaveBeenCalledWith("b1", { modelId: QWEN_READY.id, voice: { kind: "own", voiceId: "voice-mira" } });
    act(() => useBooks.setState({ books: [book({ modelId: QWEN_READY.id, voiceLabel: "Mira" })] }));
    expect(screen.getByRole("group", { name: AUDIOBOOK_WORDS.voice }).getAttribute("data-value")).toBe("voice-mira");
    await press("Tom");
    expect(update).toHaveBeenLastCalledWith("b1", { voice: { kind: "own", voiceId: "voice-tom" } });
  });

  it("finds the voices of a cloning model never loaded before it is chosen", async () => {
    const prepareModel = vi.fn(() => Promise.resolve(QWEN_READY));
    useVoice.setState({ models: models([KOKORO, QWEN]), prepareModel });
    await show(book());
    await press(QWEN.name);
    expect(prepareModel).toHaveBeenCalledWith(QWEN.id);
    expect(update).toHaveBeenCalledWith("b1", { modelId: QWEN.id, voice: { kind: "own", voiceId: "voice-mira" } });
  });

  it("opens a document dropped on it", async () => {
    await show(null);
    await act(async () => mocks.drop!(["/a/cover.png", "/a/Book.EPUB"]));
    expect(open).toHaveBeenCalledWith("/a/Book.EPUB");
  });

  it("a dialog open over it keeps the drop, and the hidden chat's approval card does not", async () => {
    await show(null);
    const over = render(<div role="dialog" />);
    await act(async () => mocks.drop!(["/a/Book.EPUB"]));
    expect(open).not.toHaveBeenCalled();
    over.rerender(
      <div hidden>
        <div role="alertdialog" />
      </div>,
    );
    await act(async () => mocks.drop!(["/a/Book.EPUB"]));
    expect(open).toHaveBeenCalledWith("/a/Book.EPUB");
  });

  it("reads the documents again after a read that failed: on Try again, and the next time it opens", async () => {
    vi.mocked(api.voiceBooks)
      .mockReset()
      .mockRejectedValueOnce({ code: "db", message: "The database is busy.", nextStep: "", details: "" })
      .mockRejectedValueOnce({ code: "db", message: "The database is busy.", nextStep: "", details: "" })
      .mockResolvedValue([book()]);
    await act(async () => void render(<ReadDocumentView />));
    expect(screen.getByText("The database is busy.")).toBeTruthy();
    cleanup();
    await act(async () => void render(<ReadDocumentView />));
    expect(api.voiceBooks).toHaveBeenCalledTimes(2);
    await press("Try again");
    expect(screen.queryByText("The database is busy.")).toBeNull();
    expect(screen.getAllByText("A book").length).toBeGreaterThan(0);
    // Read: not once more.
    cleanup();
    await act(async () => void render(<ReadDocumentView />));
    expect(api.voiceBooks).toHaveBeenCalledTimes(3);
  });

  it("marks the one chapter that is read now, and none while it is paused", () => {
    const chapters = [chapter(1, { state: "done" }), chapter(2, { state: "working", partsDone: 1, partsTotal: 4 }), chapter(3)];
    useBooks.setState({ loaded: true, books: [book({ state: "working", chapters, partsDone: 5, partsTotal: 12 })] });
    const { container } = render(<ReadDocumentView />);
    expect(container.querySelectorAll(".row-lit")).toHaveLength(1);
    expect(container.querySelector(".row-lit")!.textContent).toContain("Chapter 2");
    act(() => useBooks.setState({ books: [book({ state: "paused", chapters, partsDone: 5, partsTotal: 12 })] }));
    expect(container.querySelector(".row-lit")).toBeNull();
    expect(container.querySelector(".voice-bars")).toBeNull();
  });
});
