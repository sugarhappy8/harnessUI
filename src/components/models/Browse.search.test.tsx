import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ErrorInfo, RepoSummary, RepoView, SearchPage } from "../../lib/types";

// What the search box of Models → Browse does with the text in it (0.3.0 F4): "owner/name" is
// searched like any other text and opens a repository's page only when that repository is
// there, the list is never the answer to older text than the box holds, and "No matching
// models." waits for a search that found nothing. Made-up repository names only.

const ipcMock = vi.hoisted(() => ({
  isTauri: () => true,
  hubSearch: vi.fn<(text: string, sort: string, all: boolean) => Promise<SearchPage>>(),
  hubSearchNext: vi.fn<(next: string) => Promise<SearchPage>>(),
  hubRepo: vi.fn<(repo: string, ctx: number | null) => Promise<RepoView>>(),
  startDownload: vi.fn(),
}));
vi.mock("../../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("../../store/app", () => ({
  toErrorInfo: (e: unknown) =>
    typeof e === "object" && e !== null && "code" in e
      ? (e as ErrorInfo)
      : { code: "unexpected", message: String(e), nextStep: "", details: "" },
}));

const { Browse } = await import("./Browse");

const ALPHA = "someone/alpha-GGUF";
const BETA = "someone/beta-GGUF";

function hit(id: string): RepoSummary {
  return { id, downloads: 10, likes: 1, gated: "no", license: null, lastModified: null, pipelineTag: null };
}

function page(...ids: string[]): SearchPage {
  return { items: ids.map(hit), next: null };
}

const VIEW: RepoView = {
  id: ALPHA,
  commit: "a".repeat(40),
  gated: "no",
  license: null,
  architecture: "sample",
  architectureSupported: true,
  contextLength: 32768,
  parameters: 4e9,
  templateTools: true,
  templateThinking: false,
  projector: null,
  variants: [],
  incomplete: [],
  card: null,
  fitContext: 8192,
};

const NOT_FOUND: ErrorInfo = {
  code: "hf_not_found",
  message: "That repository was not found, or it is private.",
  nextStep: "Check the name.",
  details: "",
};
const NEEDS_TOKEN: ErrorInfo = {
  code: "hf_needs_token",
  message: "This model is gated.",
  nextStep: "Add a Hugging Face token in Settings → Hugging Face.",
  details: "",
};
const LIMITED: ErrorInfo = {
  code: "hf_rate_limited",
  message: "Hugging Face is limiting requests from this network.",
  nextStep: "Wait a minute, then try again.",
  details: "",
};

/** A promise settled by hand, for an answer that comes late. */
function later<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function box(): HTMLInputElement {
  return screen.getByRole("textbox", { name: "Search Hugging Face" });
}

/** The repositories listed, in order. */
function listed(): string[] {
  return screen.getAllByRole("listitem").map((li) => li.querySelector("[title]")?.getAttribute("title") ?? "");
}

/** Lets the wait after typing pass (and what was already answered arrive). */
async function wait(ms = 400) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

async function type(text: string) {
  fireEvent.change(box(), { target: { value: text } });
  await wait();
}

/** Browse with its first list (the empty box's) shown. */
async function open(first: SearchPage = page(BETA)) {
  ipcMock.hubSearch.mockResolvedValueOnce(first);
  render(<Browse onStarted={() => undefined} />);
  await wait(0);
}

/** What each `app:open-settings` asked for (its detail). */
let opened: unknown[] = [];
const onOpenSettings = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);

beforeEach(() => {
  vi.useFakeTimers();
  ipcMock.hubSearch.mockResolvedValue(page());
  ipcMock.hubRepo.mockRejectedValue(NOT_FOUND);
  opened = [];
  window.addEventListener("app:open-settings", onOpenSettings);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.resetAllMocks();
  window.removeEventListener("app:open-settings", onOpenSettings);
});

describe("owner/name in the search box", () => {
  it("searches for an author and part of a name: no such repository is not a dead end", async () => {
    await open();
    ipcMock.hubSearch.mockResolvedValueOnce(page(ALPHA));
    await type("someone/alph");
    expect(ipcMock.hubRepo).toHaveBeenCalledWith("someone/alph", null);
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith("someone/alph", "downloads", false);
    expect(listed()).toEqual([ALPHA]);
    // Still the search, with the text in the box, and no word of a repository not found.
    expect(box().value).toBe("someone/alph");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Back to results" })).toBeNull();
  });

  it("opens the page of a repository that is there, once it is known to be, and reads it once", async () => {
    await open();
    const found = later<RepoView>();
    ipcMock.hubRepo.mockReturnValueOnce(found.promise);
    await type(ALPHA);
    // Not yet known: the search stays on screen.
    expect(box().value).toBe(ALPHA);
    expect(screen.queryByRole("button", { name: "Back to results" })).toBeNull();
    await act(async () => found.resolve(VIEW));
    screen.getByRole("heading", { name: ALPHA });
    screen.getByText("This repository has no GGUF model files.");
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(1);
    expect(ipcMock.hubSearch).toHaveBeenCalledTimes(1); // the empty box's
  });

  it("Back to results lists what the box says, and a new sort does not open the page again", async () => {
    await open();
    ipcMock.hubRepo.mockResolvedValueOnce(VIEW);
    await type(ALPHA);
    ipcMock.hubSearch.mockResolvedValueOnce(page(ALPHA));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Back to results" })));
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith(ALPHA, "downloads", false);
    expect(listed()).toEqual([ALPHA]);
    expect(box().value).toBe(ALPHA);

    const sort = screen.getByRole("combobox", { name: "Sort by" });
    fireEvent.pointerDown(sort, { button: 0, ctrlKey: false, pointerType: "mouse" });
    fireEvent.click(document.querySelector('[role="option"][data-value="likes"]')!);
    await wait();
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith(ALPHA, "likes", false);
    expect(screen.queryByRole("button", { name: "Back to results" })).toBeNull();
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(1);
  });

  it("Back from a page opened from the list asks Hugging Face nothing more", async () => {
    await open();
    ipcMock.hubRepo.mockResolvedValueOnce({ ...VIEW, id: BETA });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: new RegExp(`^${BETA}`) })));
    screen.getByRole("heading", { name: BETA });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Back to results" })));
    expect(listed()).toEqual([BETA]);
    expect(ipcMock.hubSearch).toHaveBeenCalledTimes(1);
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(1);
  });

  it("opens the page of a gated repository, which says what it needs", async () => {
    await open();
    ipcMock.hubRepo.mockRejectedValue(NEEDS_TOKEN);
    await type("someone/gated-GGUF");
    screen.getByRole("heading", { name: "someone/gated-GGUF" });
    screen.getByText("This model is gated.");
    fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
    expect(opened).toEqual(["huggingface"]);
  });

  it("searches too when it could not be found out whether the repository is there", async () => {
    await open();
    ipcMock.hubRepo.mockRejectedValueOnce(LIMITED);
    ipcMock.hubSearch.mockResolvedValueOnce(page(ALPHA));
    await type(ALPHA);
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith(ALPHA, "downloads", false);
    expect(listed()).toEqual([ALPHA]);
    expect(box().value).toBe(ALPHA);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says why when neither the repository nor the search could be asked for", async () => {
    await open();
    ipcMock.hubRepo.mockRejectedValueOnce(LIMITED);
    ipcMock.hubSearch.mockRejectedValueOnce(LIMITED);
    await type(ALPHA);
    screen.getByText("Hugging Face is limiting requests from this network.");
    expect(box().value).toBe(ALPHA);
    expect(listed()).toEqual([BETA]); // the list as it was
  });

  it.each(["/alpha", "someone/", "some one/alpha", "someone/alpha/main", "alpha"])(
    "only searches for %j, which is no repository's name",
    async (text) => {
      await open();
      await type(text);
      expect(ipcMock.hubRepo).not.toHaveBeenCalled();
      expect(ipcMock.hubSearch).toHaveBeenLastCalledWith(text, "downloads", false);
    },
  );

  it("an empty box lists the models at once, and asks about no repository", async () => {
    await open(page(ALPHA, BETA));
    expect(ipcMock.hubSearch).toHaveBeenCalledTimes(1);
    expect(ipcMock.hubSearch).toHaveBeenCalledWith("", "downloads", false);
    expect(ipcMock.hubRepo).not.toHaveBeenCalled();
    expect(listed()).toEqual([ALPHA, BETA]);
  });
});

describe("answers that come late", () => {
  it("the list is never the answer to older text than the box holds", async () => {
    await open();
    const slow = later<SearchPage>();
    ipcMock.hubSearch.mockReturnValueOnce(slow.promise);
    await type("alpha");
    ipcMock.hubSearch.mockResolvedValueOnce(page(BETA, "someone/beta-2-GGUF"));
    await type("beta");
    expect(listed()).toEqual([BETA, "someone/beta-2-GGUF"]);
    await act(async () => slow.resolve(page(ALPHA)));
    expect(listed()).toEqual([BETA, "someone/beta-2-GGUF"]);
  });

  it("a late failure of an older search says nothing", async () => {
    await open();
    const slow = later<SearchPage>();
    ipcMock.hubSearch.mockReturnValueOnce(slow.promise);
    await type("alpha");
    ipcMock.hubSearch.mockResolvedValueOnce(page(BETA));
    await type("beta");
    await act(async () => slow.reject(LIMITED));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(listed()).toEqual([BETA]);
  });

  it("a repository found after the text changed does not open its page", async () => {
    await open();
    const slow = later<RepoView>();
    ipcMock.hubRepo.mockReturnValueOnce(slow.promise);
    await type(ALPHA);
    ipcMock.hubSearch.mockResolvedValueOnce(page(BETA));
    await type("beta");
    await act(async () => slow.resolve(VIEW));
    expect(screen.queryByRole("button", { name: "Back to results" })).toBeNull();
    expect(box().value).toBe("beta");
    expect(listed()).toEqual([BETA]);
  });

  it.each([
    [
      "a new sort",
      () => {
        const sort = screen.getByRole("combobox", { name: "Sort by" });
        fireEvent.pointerDown(sort, { button: 0, ctrlKey: false, pointerType: "mouse" });
        fireEvent.click(document.querySelector('[role="option"][data-value="likes"]')!);
      },
    ],
    ["Show every GGUF repository", () => fireEvent.click(screen.getByRole("button", { name: "Show every GGUF repository" }))],
  ])("a repository found after %s, with the text unchanged, opens its page", async (_what, change) => {
    await open();
    const slow = later<RepoView>();
    ipcMock.hubRepo.mockReturnValueOnce(slow.promise);
    await type(ALPHA);
    const list = later<SearchPage>();
    ipcMock.hubSearch.mockReturnValueOnce(list.promise);
    change();
    await wait();
    await act(async () => slow.resolve(VIEW));
    screen.getByRole("heading", { name: ALPHA });
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(1);
    // The newer list arrives behind the page, and Back shows it without asking again.
    await act(async () => list.resolve(page(ALPHA)));
    screen.getByRole("heading", { name: ALPHA });
    const asked = ipcMock.hubSearch.mock.calls.length;
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Back to results" })));
    expect(listed()).toEqual([ALPHA]);
    expect(ipcMock.hubSearch).toHaveBeenCalledTimes(asked);
  });

  it("a repository found after the text changed and changed back does not open its page twice", async () => {
    await open();
    const slow = later<RepoView>();
    ipcMock.hubRepo.mockReturnValueOnce(slow.promise);
    await type(ALPHA);
    ipcMock.hubSearch.mockResolvedValueOnce(page(BETA));
    await type("beta");
    const again = later<RepoView>();
    ipcMock.hubRepo.mockReturnValueOnce(again.promise);
    await type(ALPHA);
    // The first answer is for text typed over since: only the second opens the page.
    await act(async () => slow.resolve(VIEW));
    expect(screen.queryByRole("button", { name: "Back to results" })).toBeNull();
    await act(async () => again.resolve(VIEW));
    screen.getByRole("heading", { name: ALPHA });
  });

  it("a repository found after another page was opened from the list does not take its place", async () => {
    await open();
    const slow = later<RepoView>();
    ipcMock.hubRepo.mockReturnValueOnce(slow.promise);
    await type(ALPHA);
    ipcMock.hubRepo.mockResolvedValueOnce({ ...VIEW, id: BETA });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: new RegExp(`^${BETA}`) })));
    await act(async () => slow.resolve(VIEW));
    screen.getByRole("heading", { name: BETA });
    // Back: the list is still the empty box's, so the box's text is searched for.
    ipcMock.hubSearch.mockResolvedValueOnce(page(ALPHA));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Back to results" })));
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith(ALPHA, "downloads", false);
    expect(listed()).toEqual([ALPHA]);
  });

  it("Show more of an older list is not added to the newer one", async () => {
    await open({ items: [hit(ALPHA)], next: "cursor-1" });
    const slow = later<SearchPage>();
    ipcMock.hubSearchNext.mockReturnValueOnce(slow.promise);
    fireEvent.click(screen.getByRole("button", { name: "Show more" }));
    ipcMock.hubSearch.mockResolvedValueOnce({ items: [hit(BETA)], next: "cursor-2" });
    await type("beta");
    await act(async () => slow.resolve(page("someone/alpha-2-GGUF")));
    expect(listed()).toEqual([BETA]);
    // The newer list's own Show more is as its search left it.
    const showMore = screen.getByRole("button", { name: "Show more" }) as HTMLButtonElement;
    expect(showMore.disabled).toBe(false);
    ipcMock.hubSearchNext.mockResolvedValueOnce(page("someone/beta-2-GGUF"));
    await act(async () => fireEvent.click(showMore));
    expect(ipcMock.hubSearchNext).toHaveBeenLastCalledWith("cursor-2");
    expect(listed()).toEqual([BETA, "someone/beta-2-GGUF"]);
  });

  it("Show more adds to the list it belongs to", async () => {
    await open({ items: [hit(ALPHA)], next: "cursor-1" });
    ipcMock.hubSearchNext.mockResolvedValueOnce(page(BETA));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Show more" })));
    expect(ipcMock.hubSearchNext).toHaveBeenCalledWith("cursor-1");
    expect(listed()).toEqual([ALPHA, BETA]);
    expect(screen.queryByRole("button", { name: "Show more" })).toBeNull();
  });
});

describe("No matching models.", () => {
  const NONE = "No matching models.";

  it("is not said before the first search has answered", async () => {
    const first = later<SearchPage>();
    ipcMock.hubSearch.mockReturnValueOnce(first.promise);
    render(<Browse onStarted={() => undefined} />);
    expect(screen.queryByText(NONE)).toBeNull(); // drawn, nothing asked yet
    await wait(0);
    expect(screen.queryByText(NONE)).toBeNull(); // asked, no answer yet
    await act(async () => first.resolve(page()));
    screen.getByText(NONE);
  });

  it("is said for the text in the box only: not while new text waits for its answer", async () => {
    await open();
    await type("zzzz");
    screen.getByText(NONE);
    fireEvent.change(box(), { target: { value: "alpha" } });
    expect(screen.queryByText(NONE)).toBeNull();
    ipcMock.hubSearch.mockResolvedValueOnce(page(ALPHA));
    await wait();
    expect(screen.queryByText(NONE)).toBeNull();
    expect(listed()).toEqual([ALPHA]);
  });

  it("is not said when the search failed", async () => {
    ipcMock.hubSearch.mockRejectedValueOnce(LIMITED);
    render(<Browse onStarted={() => undefined} />);
    await wait(0);
    screen.getByRole("alert");
    expect(screen.queryByText(NONE)).toBeNull();
  });
});

describe("a search row's estimate (0.4.0)", () => {
  it("shows a size, a fit word and the download count in words, or only the count without an estimate", async () => {
    await open({
      items: [{ ...hit(ALPHA), estimate: { sizeBytes: 4.2e9, verdict: "green" } }, hit(BETA)],
      next: null,
    });
    const rows = screen.getAllByRole("listitem");
    const alpha = rows.find((r) => r.textContent?.includes(ALPHA))!;
    const beta = rows.find((r) => r.textContent?.includes(BETA))!;
    expect(alpha.textContent).toContain("about 4.2 GB");
    expect(alpha.textContent).toContain("Should fit");
    expect(alpha.textContent).toContain("10 downloads");
    expect(beta.textContent).not.toContain("about");
    expect(beta.textContent).not.toContain("Should fit");
    expect(beta.textContent).toContain("10 downloads");
    // The row looks clickable: a chevron at its end, inside the button that opens the page.
    expect(alpha.querySelector("button svg.lucide-chevron-right")).not.toBeNull();
  });
});

describe("Browse search ergonomics (0.6.6)", () => {
  it("offers quick search pills when empty and clears the query with the clear button", async () => {
    await open();
    ipcMock.hubSearch.mockResolvedValueOnce(page(ALPHA));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Qwen" }));
    });
    expect(box().value).toBe("Qwen");
    await wait();
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith("Qwen", "downloads", false);
    ipcMock.hubSearch.mockResolvedValueOnce(page(BETA));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Clear search" }));
    });
    expect(box().value).toBe("");
    await wait();
    expect(ipcMock.hubSearch).toHaveBeenLastCalledWith("", "downloads", false);
  });

  it("prefills and searches initialQuery when handed off from the chat model picker", async () => {
    ipcMock.hubSearch.mockResolvedValueOnce(page(ALPHA));
    render(<Browse onStarted={() => undefined} initialQuery="deepseek" />);
    expect(box().value).toBe("deepseek");
    await wait();
    expect(ipcMock.hubSearch).toHaveBeenCalledWith("deepseek", "downloads", false);
  });
});
