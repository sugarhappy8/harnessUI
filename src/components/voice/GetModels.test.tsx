// Voice's Get models (0.3.0 Task W5, design 6.3), drawn as Studio's is: the suggested models
// first, then one Hugging Face search that asks only on Search or Enter, whose results are cards
// with a verdict badge in the design's words, their downloads, likes and licence. An older answer
// never takes a newer one's place; a full repository id opens its page; Hugging Face limiting
// requests, or not reached, is one plain line with Try again (never an empty list); and a gated
// repository says what it needs with Open Settings.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, within } from "@testing-library/react";
import type { DownloadGroup, ErrorInfo } from "../../lib/types";
import type { VoiceSearchResult } from "./types";

const ipc = vi.hoisted(() => ({
  isTauri: () => true,
  listDownloads: vi.fn<() => Promise<DownloadGroup[]>>(),
  onDownloadProgress: vi.fn<(handler: (g: DownloadGroup) => void) => Promise<() => void>>(),
  pauseDownload: vi.fn<(groupId: string) => Promise<void>>(),
  resumeDownload: vi.fn<(groupId: string) => Promise<void>>(),
  cancelDownload: vi.fn<(groupId: string) => Promise<void>>(),
  hubTokenStatus: vi.fn<() => Promise<{ saved: boolean; account: string | null }>>(),
  thisComputer: vi.fn<() => Promise<import("../../lib/types").HardwareLine>>(),
}));
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("../../lib/ipc", () => ipc);
vi.mock("./api");
vi.mock("../studio/api");
vi.mock("@tauri-apps/plugin-dialog", () => dialog);

const api = await import("./api");
const { APACHE, KOKORO, models, repoDetail, RESULTS } = await import("./testing/fixtures");
const { click, downloadListener, flush, showVoice } = await import("./testing/voice");
const { useStudio } = await import("../../store/studio");
const { useVoice } = await import("../../store/voice");
const { useDownloads } = await import("../../store/downloads");
const { useDictate } = await import("../../store/dictate");
const { DICTATE, VOICE } = await import("../../lib/words");

const STUDIO = useStudio.getState();
const INITIAL = useVoice.getState();

const RATE_LIMITED: ErrorInfo = {
  code: "hf_rate_limited",
  message: "Hugging Face is limiting requests from this network.",
  nextStep: "Wait a minute, then try again.",
  details: "429",
};

const OFFLINE: ErrorInfo = {
  code: "network",
  message: "Hugging Face could not be reached.",
  nextStep: "Check your connection. Everything else in the app works offline.",
  details: "dns error",
};

beforeEach(() => {
  vi.clearAllMocks();
  useStudio.setState(STUDIO, true);
  useVoice.setState(INITIAL, true);
  useDownloads.setState({ groups: [] });
  useDictate.setState({ status: null });
  ipc.listDownloads.mockResolvedValue([]);
  ipc.onDownloadProgress.mockImplementation(downloadListener({}));
  ipc.hubTokenStatus.mockResolvedValue({ saved: false, account: null });
  dialog.open.mockResolvedValue(null);
});
afterEach(cleanup);

/** Voice shown with Kokoro installed, and Get models opened from the top bar. */
async function openGetModels() {
  await showVoice({ models: models([KOKORO]) });
  await click(screen.getByRole("button", { name: "Get models" }));
  return within(screen.getByRole("region", { name: "Get models" }));
}

/** Types `text` in the search field, as a person does (nothing is asked yet). */
async function type(text: string) {
  await act(async () => {
    fireEvent.change(screen.getByRole("searchbox", { name: "Search Hugging Face for voice models" }), { target: { value: text } });
  });
}

/** Types `text` and presses Search. */
async function search(text: string) {
  await type(text);
  await click(screen.getByRole("button", { name: "Search" }));
}

/** An answer held until the test gives it. */
function held<T>() {
  let give!: (value: T) => void;
  let refuse!: (e: unknown) => void;
  const promise = new Promise<T>((resolve, reject) => {
    give = resolve;
    refuse = reject;
  });
  return { promise, give, refuse };
}

const card = (repo: string) => within(screen.getByRole("article", { name: repo }));

describe("Get models' search", () => {
  it("shows the suggested models first, says where the words go, and asks Hugging Face only on Search", async () => {
    const view = await openGetModels();
    expect(view.getByRole("heading", { name: "Suggested" })).toBeTruthy();
    view.getByText("Searching sends your words to huggingface.co.");
    await type("chatterbox");
    expect(api.voiceSearch).not.toHaveBeenCalled();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await click(view.getByRole("button", { name: "Search" }));
    expect(api.voiceSearch).toHaveBeenCalledWith("chatterbox");
    expect(view.getByRole("heading", { name: "Found on Hugging Face" })).toBeTruthy();
    expect(view.queryByRole("heading", { name: "Suggested" })).toBeNull();
    expect(view.getAllByRole("article")).toHaveLength(RESULTS.length);
  });

  it("puts the speech model above Suggested, with a hint under Suggested that says what each is for", async () => {
    useDictate.setState({
      status: {
        offer: {
          catalogId: "qwen3-asr-0.6b-q8",
          name: "Qwen3-ASR 0.6B",
          why: "Turns your speech into text",
          languagesNote: "30 languages",
          sizeBytes: 1_019_142_080,
          repo: "ggml-org/Qwen3-ASR-0.6B-GGUF",
          licence: APACHE,
        },
        installed: null,
        downloadGroup: null,
      },
    });
    const view = await openGetModels();
    const speech = view.getByRole("heading", { name: DICTATE.card.title });
    const suggested = view.getByRole("heading", { name: "Suggested" });
    expect(speech.compareDocumentPosition(suggested) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    view.getByText(VOICE.getModels.suggestedHint);
  });

  it("leaves the hint out once the speech model is on this computer", async () => {
    useDictate.setState({
      status: {
        offer: {
          catalogId: "qwen3-asr-0.6b-q8",
          name: "Qwen3-ASR 0.6B",
          why: "Turns your speech into text",
          languagesNote: "30 languages",
          sizeBytes: 1_019_142_080,
          repo: "ggml-org/Qwen3-ASR-0.6B-GGUF",
          licence: APACHE,
        },
        installed: { catalogId: "qwen3-asr-0.6b-q8", name: "Qwen3-ASR 0.6B" },
        downloadGroup: null,
      },
    });
    const view = await openGetModels();
    view.getByRole("heading", { name: DICTATE.card.title });
    expect(view.queryByText(VOICE.getModels.suggestedHint)).toBeNull();
  });

  it("leaves the hint out when no speech model is offered", async () => {
    useDictate.setState({ status: { offer: null, installed: null, downloadGroup: null } });
    const view = await openGetModels();
    expect(view.queryByText(VOICE.getModels.suggestedHint)).toBeNull();
  });

  it("puts \"Top pick\" on the first suggested model only, under the same heading (0.4.0)", async () => {
    const view = await openGetModels();
    const cards = document.querySelectorAll("[data-suggested-card]");
    expect(cards.length).toBeGreaterThan(1);
    expect(within(cards[0] as HTMLElement).queryByText("Top pick")).not.toBeNull();
    expect(view.getAllByText("Top pick")).toHaveLength(1);
    expect(view.getByRole("heading", { name: "Suggested" })).toBeTruthy();
  });

  it("gives each result its verdict in the design's words, with why a model can't run", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("voice");
    card("ggml-org/chatterbox-turbo-GGUF").getByText("Works in Voice · Clones voices");
    card("ggml-org/tiny-voca-GGUF").getByText("Works in Voice · Built-in voices");
    card("ggml-org/Soprano-1.1-80M-GGUF").getByText("Works in Voice · One voice");
    card("ggml-org/ZONOS3-Mini-GGUF").getByText("Should work in Voice · not tried yet");
    const songs = card("ggml-org/YuE2-GGUF");
    songs.getByText("Can't run in Voice");
    songs.getByText("It makes songs, not speech.");
    card("someone/new-voice-GGUF").getByText("Not checked yet");
  });

  it("shows each result's downloads, likes and licence, and a result with no licence says so", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("voice");
    const chatterbox = card("ggml-org/chatterbox-turbo-GGUF");
    chatterbox.getByText("48.2k downloads");
    chatterbox.getByText("312 likes");
    chatterbox.getByText("Licence: mit");
    card("ggml-org/YuE2-GGUF").getByText("No licence named");
    card("someone/new-voice-GGUF").getByText("1 like");
  });

  it("keeps the results in step with the box: an older answer never replaces a newer one", async () => {
    await openGetModels();
    const first = held<VoiceSearchResult[]>();
    const second = held<VoiceSearchResult[]>();
    vi.mocked(api.voiceSearch).mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    await search("kokoro");
    await search("chatterbox");
    screen.getByText("Searching…");
    await act(async () => second.give([RESULTS[0]!]));
    await flush();
    await act(async () => first.give([RESULTS[1]!, RESULTS[2]!]));
    await flush();
    expect(screen.getAllByRole("article").map((a) => a.getAttribute("aria-label"))).toEqual(["ggml-org/chatterbox-turbo-GGUF"]);
  });

  it("emptying the box goes back to the suggested models, and a late answer is dropped", async () => {
    const view = await openGetModels();
    const late = held<VoiceSearchResult[]>();
    vi.mocked(api.voiceSearch).mockReturnValueOnce(late.promise);
    await search("kokoro");
    await type("");
    expect(view.getByRole("heading", { name: "Suggested" })).toBeTruthy();
    await act(async () => late.give(RESULTS));
    await flush();
    expect(view.queryByRole("heading", { name: "Found on Hugging Face" })).toBeNull();
    expect(view.getAllByRole("article")).toHaveLength(4);
  });

  it("Hugging Face limiting requests is one plain line with Try again, never a list that looks empty", async () => {
    const view = await openGetModels();
    vi.mocked(api.voiceSearch).mockRejectedValueOnce(RATE_LIMITED);
    await search("kokoro");
    view.getByText("Hugging Face is limiting requests from this network. Wait a minute, then try again.");
    expect(view.queryByText(/No voice models found/)).toBeNull();
    expect(view.queryAllByRole("article")).toHaveLength(0);
    vi.mocked(api.voiceSearch).mockResolvedValueOnce(RESULTS);
    await click(view.getByRole("button", { name: "Try again" }));
    expect(api.voiceSearch).toHaveBeenCalledTimes(2);
    expect(vi.mocked(api.voiceSearch).mock.calls[1]).toEqual(["kokoro"]);
    expect(view.getAllByRole("article")).toHaveLength(RESULTS.length);
  });

  it("offline, it says Hugging Face could not be reached, with Try again", async () => {
    const view = await openGetModels();
    vi.mocked(api.voiceSearch).mockRejectedValueOnce(OFFLINE);
    await search("kokoro");
    view.getByText("Hugging Face could not be reached. Check your connection. Everything else in the app works offline.");
    view.getByRole("button", { name: "Try again" });
    expect(view.queryAllByRole("article")).toHaveLength(0);
  });

  it("says how many models each search found, or that it found none, in a polite live region there before the answer (Task WW3, R3-24)", async () => {
    const view = await openGetModels();
    const region = screen.getByRole("region", { name: "Get models" });
    const live = () => {
      const found = Array.from(region.querySelectorAll<HTMLElement>('[aria-live="polite"]'));
      expect(found).toHaveLength(1);
      return found[0]!;
    };
    const answer = held<VoiceSearchResult[]>();
    vi.mocked(api.voiceSearch).mockReturnValueOnce(answer.promise);
    await search("voice");
    const said = live();
    expect(said.textContent).toBe("");
    await act(async () => answer.give(RESULTS));
    await flush();
    expect(live()).toBe(said);
    expect(said.textContent).toBe(`${RESULTS.length} voice models found for “voice”.`);
    // The next search empties it first, so its answer is said too.
    const next = held<VoiceSearchResult[]>();
    vi.mocked(api.voiceSearch).mockReturnValueOnce(next.promise);
    await search("kokoro");
    expect(live()).toBe(said);
    expect(said.textContent).toBe("");
    await act(async () => next.give([RESULTS[0]!]));
    await flush();
    expect(said.textContent).toBe("1 voice model found for “kokoro”.");
    vi.mocked(api.voiceSearch).mockResolvedValueOnce([]);
    await search("no such voice");
    expect(live()).toBe(said);
    expect(said.textContent).toBe("No voice models found for “no such voice”.");
    // Shown once: the words on the page are those said.
    expect(view.getAllByText("No voice models found for “no such voice”.")).toHaveLength(1);
  });

  // Task WW4 (P-6): a search answered with the same count as the one before it said the same
  // words in the same node, which a screen reader does not read again.
  it("says each search's answer once, with the words searched for, even when it found as many as the one before (Task WW4, P-6)", async () => {
    await openGetModels();
    const region = screen.getByRole("region", { name: "Get models" });
    const said = () => region.querySelector<HTMLElement>('[aria-live="polite"]')!;
    vi.mocked(api.voiceSearch).mockResolvedValue([RESULTS[0]!, RESULTS[1]!]);
    await search("kokoro");
    expect(said().textContent).toBe("2 voice models found for “kokoro”.");
    const first = said().firstElementChild;
    expect(first).not.toBeNull();
    // The same words searched for again: the same answer, said again as a new line.
    await click(screen.getByRole("button", { name: "Search" }));
    await flush();
    expect(api.voiceSearch).toHaveBeenCalledTimes(2);
    expect(said().textContent).toBe("2 voice models found for “kokoro”.");
    expect(said().firstElementChild).not.toBe(first);
    expect(first!.isConnected).toBe(false);
    // Other words, as many found: said with the new words.
    await search("chatterbox");
    expect(said().textContent).toBe("2 voice models found for “chatterbox”.");
    vi.mocked(api.voiceSearch).mockResolvedValue([]);
    await search("x");
    const none = said().firstElementChild;
    expect(said().textContent).toBe("No voice models found for “x”.");
    await click(screen.getByRole("button", { name: "Search" }));
    await flush();
    expect(said().textContent).toBe("No voice models found for “x”.");
    expect(said().firstElementChild).not.toBe(none);
  });

  it("says so when Hugging Face found nothing for the words asked", async () => {
    const view = await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue([]);
    await search("no such voice");
    view.getByText("No voice models found for “no such voice”.");
  });

  it("a full repository id opens its page as it is searched for", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue([RESULTS[0]!]);
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    await search("ggml-org/chatterbox-turbo-GGUF");
    expect(api.voiceRepo).toHaveBeenCalledWith("ggml-org/chatterbox-turbo-GGUF");
    const panel = within(screen.getByRole("dialog", { name: "ggml-org/chatterbox-turbo-GGUF" }));
    panel.getByRole("radio", { name: /Q4_K_M/ });
  });

  it("words that are not a repository id open nothing", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("chatterbox turbo");
    expect(api.voiceRepo).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("a result opens its page", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    vi.mocked(api.voiceRepo).mockResolvedValue(repoDetail());
    await search("chatterbox");
    await click(card("ggml-org/chatterbox-turbo-GGUF").getByRole("button", { name: "ggml-org/chatterbox-turbo-GGUF" }));
    expect(api.voiceRepo).toHaveBeenCalledWith("ggml-org/chatterbox-turbo-GGUF");
    screen.getByRole("dialog", { name: "ggml-org/chatterbox-turbo-GGUF" });
  });

  it("a result whose files could not be read keeps its own verdict on its card, not Can't run in Voice (Task WW3, R3-23)", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("voice");
    for (const [repo, words] of [
      ["someone/new-voice-GGUF", "Not checked yet"],
      ["ggml-org/chatterbox-turbo-GGUF", "Works in Voice · Clones voices"],
    ] as const) {
      vi.mocked(api.voiceRepo).mockResolvedValueOnce(
        repoDetail({ repo, verdict: { kind: "cantRun", reason: "notRead", projector: null }, pairs: [], chosen: null }),
      );
      await click(card(repo).getByRole("button", { name: repo }));
      await act(async () => useVoice.getState().closeRepo());
      card(repo).getByText(words);
      expect(card(repo).queryByText("Can't run in Voice")).toBeNull();
    }
  });

  it("a result the search could not read the files of says neither that it can't run nor why (Task WW3, R3-23)", async () => {
    await openGetModels();
    const unread: VoiceSearchResult = { ...RESULTS[0]!, verdict: { kind: "cantRun", reason: "notRead", projector: null } };
    vi.mocked(api.voiceSearch).mockResolvedValue([unread]);
    await search("voice");
    card(unread.repo).getByText("Not checked yet");
    expect(card(unread.repo).queryByText("Its files could not be read.")).toBeNull();
    expect(card(unread.repo).getByRole("button", { name: unread.repo }).hasAttribute("aria-describedby")).toBe(false);
  });

  it("a gated result with no Hugging Face token saved says so, and Open Settings opens Settings on its Hugging Face page", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("voice");
    const gated = card("someone/voice-experiments-GGUF");
    gated.getByText("This model is gated. Add a Hugging Face token in Settings → Hugging Face first.");
    const opened = vi.fn();
    window.addEventListener("app:open-settings", opened);
    await click(gated.getByRole("button", { name: "Open Settings" }));
    window.removeEventListener("app:open-settings", opened);
    expect((opened.mock.calls[0]![0] as CustomEvent).detail).toBe("huggingface");
    // Another result is not gated: it says nothing of a token.
    expect(card("ggml-org/chatterbox-turbo-GGUF").queryByText(/Hugging Face token/)).toBeNull();
  });

  it("with a token saved, a gated result says nothing of a token", async () => {
    ipc.hubTokenStatus.mockResolvedValue({ saved: true, account: "me" });
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("voice");
    const gated = card("someone/voice-experiments-GGUF");
    expect(gated.queryByRole("button", { name: "Open Settings" })).toBeNull();
    expect(gated.queryByText("Gated")).toBeNull();
  });

  it("while whether a token is saved is not known, a gated result says Gated with nothing to press, then the full line once known (0.3.0 VP2)", async () => {
    const status = held<{ saved: boolean; account: string | null }>();
    ipc.hubTokenStatus.mockReturnValue(status.promise);
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("voice");
    const gated = card("someone/voice-experiments-GGUF");
    const pill = gated.getByText("Gated").closest<HTMLElement>("[data-voice-gated]")!;
    expect(pill.closest("button, a")).toBeNull();
    expect(pill.querySelector("button, a")).toBeNull();
    expect(gated.queryByText(/Hugging Face token/)).toBeNull();
    expect(gated.queryByRole("button", { name: "Open Settings" })).toBeNull();
    // A result that is not gated says neither.
    expect(card("ggml-org/chatterbox-turbo-GGUF").queryByText("Gated")).toBeNull();
    await act(async () => status.give({ saved: false, account: null }));
    await flush();
    gated.getByText("This model is gated. Add a Hugging Face token in Settings → Hugging Face first.");
    gated.getByRole("button", { name: "Open Settings" });
    expect(gated.queryByText("Gated")).toBeNull();
  });

  it("a result that cannot run says why as its page's foot does: the slash in red, never Studio's amber warning (0.3.0 VP2)", async () => {
    await openGetModels();
    vi.mocked(api.voiceSearch).mockResolvedValue(RESULTS);
    await search("voice");
    const reason = card("ggml-org/YuE2-GGUF").getByText("It makes songs, not speech.").closest<HTMLElement>("[data-voice-cant-run]");
    expect(reason).not.toBeNull();
    expect(reason!.querySelector("svg.lucide-circle-slash.text-danger")).not.toBeNull();
    expect(reason!.className).not.toMatch(/text-warning/);
  });

  it("names its search in words that fit a narrow window (0.3.0 VP2)", async () => {
    await openGetModels();
    expect(screen.getByRole("searchbox", { name: "Search Hugging Face for voice models" }).getAttribute("placeholder")).toBe("Search voice models");
  });

  it("takes at most 200 characters, as many as Hugging Face is asked with (0.3.0 FW2)", async () => {
    await openGetModels();
    const box = screen.getByRole("searchbox", { name: "Search Hugging Face for voice models" }) as HTMLInputElement;
    expect(box.maxLength).toBe(200);
  });

  it("Add a model file opens the app's file chooser", async () => {
    const view = await openGetModels();
    await click(view.getByRole("button", { name: "Add a model file" }));
    expect(dialog.open).toHaveBeenCalledTimes(1);
  });

  it("shows this computer under the header", async () => {
    ipc.thisComputer.mockResolvedValue({
      device: "Apple M3",
      graphicsBytes: 12 * 1024 ** 3,
      sharedMemory: true,
      ramBytes: 16 * 1024 ** 3,
      freeDiskBytes: 240e9,
    });
    const view = await openGetModels();
    const strip = await view.findByRole("list", { name: "This computer" });
    expect(strip.textContent).toContain("Apple M3 · 16 GB shared memory");
    expect(strip.textContent).toContain("240.0 GB free");
    const heading = view.getByRole("heading", { name: "Get models" });
    expect(heading.compareDocumentPosition(strip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});
