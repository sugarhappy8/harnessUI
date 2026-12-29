import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { FileCheck, FitResult, RepoView, UpdateStatus } from "../../lib/types";

// [0.0.7 P6] Download on a repository page. Made-up repository names only.

const ipcMock = vi.hoisted(() => ({
  isTauri: () => true,
  hubRepo: vi.fn<(repo: string, ctx: number | null) => Promise<RepoView>>(),
  hubFileChecks: vi.fn<(repo: string, revision: string) => Promise<Record<string, FileCheck | null>>>(),
  startDownload: vi.fn<(repo: string, commit: string, label: string, withProjector: boolean) => Promise<string>>(),
  checkForUpdate: vi.fn<() => Promise<unknown>>(),
  updateStatus: vi.fn<() => Promise<UpdateStatus>>(),
  onUpdateState: vi.fn(async () => () => undefined),
}));
vi.mock("../../lib/ipc", () => ipcMock);
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("../../store/app", () => ({
  toErrorInfo: (e: unknown) =>
    typeof e === "object" && e !== null && "message" in e
      ? (e as { code: string; message: string; nextStep: string; details: string })
      : { code: "unexpected", message: String(e), nextStep: "", details: "" },
}));

const { RepoDetail } = await import("./RepoDetail");

const fit: FitResult = {
  verdict: "green",
  neededBytes: 1,
  availableBytes: 2,
  suggestedCtx: null,
  partialOffload: false,
  device: "graphicsCard",
  computerBytes: 0,
  computerFreeBytes: 0,
  computerShort: false,
  sentence: "Fits easily.",
};

const VIEW: RepoView = {
  id: "someone/alpha-GGUF",
  commit: "a".repeat(40),
  gated: "no",
  license: null,
  architecture: "sample",
  architectureSupported: true,
  contextLength: 32768,
  parameters: 4e9,
  templateTools: true,
  templateThinking: false,
  projector: { path: "mmproj-alpha-F16.gguf", size: 9e8, sha256: "1".repeat(64) },
  variants: ["Q4_K_M", "Q8_0"].map((label) => ({
    label,
    files: [{ path: `alpha-${label}.gguf`, size: 1e9, sha256: "0".repeat(64) }],
    totalSize: 1e9,
    bits: null,
    fit,
    installed: false,
    hasChecksum: true,
    // Each file's own first bytes were read, and the chat can open it.
    check: "opens" as const,
  })),
  incomplete: [],
  card: null,
  fitContext: 8192,
};

beforeEach(() => {
  // The checks of the page's files, asked once it shows: by default they find nothing more.
  ipcMock.hubFileChecks.mockResolvedValue({});
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

async function show(onStarted: () => void) {
  ipcMock.hubRepo.mockResolvedValue(VIEW);
  render(<RepoDetail repoId="someone/alpha-GGUF" onBack={() => undefined} onStarted={onStarted} />);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 5));
  });
  return screen.getAllByRole("listitem").map((row) => within(row).getByRole("button", { name: "Download" }));
}

describe("Download on a repository page", () => {
  it("starts one download for a double click, and is off until that start is done", async () => {
    let started: (id: string) => void = () => undefined;
    ipcMock.startDownload.mockImplementation(() => new Promise<string>((resolve) => (started = resolve)));
    const onStarted = vi.fn();
    const [q4, q8] = (await show(onStarted)) as HTMLButtonElement[];
    fireEvent.click(q4!);
    fireEvent.click(q4!);
    fireEvent.click(q8!);
    expect(ipcMock.startDownload).toHaveBeenCalledTimes(1);
    expect(ipcMock.startDownload).toHaveBeenCalledWith("someone/alpha-GGUF", "a".repeat(40), "Q4_K_M", true);
    expect(q4!.disabled).toBe(true);
    expect(q8!.disabled).toBe(true);
    await act(async () => started("group-1"));
    expect(onStarted).toHaveBeenCalledTimes(1);
    expect(q4!.disabled).toBe(false);
  });

  it("says why a start was refused, and Download works again", async () => {
    ipcMock.startDownload.mockRejectedValueOnce({
      code: "already_downloading",
      message: "One of this model's files is already being downloaded.",
      nextStep: "Wait until that download is done (see Downloads), then try again.",
      details: "",
    });
    const onStarted = vi.fn();
    const [, q8] = (await show(onStarted)) as HTMLButtonElement[];
    await act(async () => fireEvent.click(q8!));
    expect(screen.getByText("One of this model's files is already being downloaded.")).toBeTruthy();
    expect(onStarted).not.toHaveBeenCalled();
    expect(q8!.disabled).toBe(false);
    // Only a gated model's error sends the person to Settings.
    expect(screen.queryByRole("button", { name: "Open Settings" })).toBeNull();
  });
});

// ---- A gated repository (0.3.0 F4) ----------------------------------------------------
//
// "Add a Hugging Face token in Settings → Hugging Face." used to name a page Settings does
// not have, with no way there. The error now has the button Studio's gate line has.

describe("a gated repository's page", () => {
  const NEEDS_TOKEN = {
    code: "hf_needs_token",
    message: "This model is gated.",
    nextStep: "Add a Hugging Face token in Settings → Hugging Face.",
    details: "",
  };

  /** What each `app:open-settings` asked for (its detail), while `during` runs. */
  async function settingsOpened(during: () => Promise<void>): Promise<unknown[]> {
    const opened: unknown[] = [];
    const onOpen = (e: Event) => opened.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-settings", onOpen);
    try {
      await during();
    } finally {
      window.removeEventListener("app:open-settings", onOpen);
    }
    return opened;
  }

  async function showGated() {
    ipcMock.hubRepo.mockRejectedValue(NEEDS_TOKEN);
    render(<RepoDetail repoId="someone/alpha-GGUF" onBack={() => undefined} onStarted={() => undefined} />);
    await act(async () => {
      await new Promise((r) => setTimeout(r, 5));
    });
  }

  it("that could not be read without a token has Open Settings, which opens the Hugging Face page", async () => {
    const opened = await settingsOpened(async () => {
      await showGated();
      const alert = screen.getByRole("alert");
      within(alert).getByText("This model is gated.");
      within(alert).getByText("Add a Hugging Face token in Settings → Hugging Face.");
      fireEvent.click(within(alert).getByRole("button", { name: "Open Settings" }));
    });
    expect(opened).toEqual(["huggingface"]);
  });

  it("has it too when a download is refused for want of a token", async () => {
    ipcMock.startDownload.mockRejectedValueOnce({
      ...NEEDS_TOKEN,
      nextStep: "Add a Hugging Face token in Settings → Hugging Face, then resume the download.",
    });
    const opened = await settingsOpened(async () => {
      const [q4] = await show(() => undefined);
      await act(async () => fireEvent.click(q4!));
      fireEvent.click(within(screen.getByRole("alert")).getByRole("button", { name: "Open Settings" }));
    });
    expect(opened).toEqual(["huggingface"]);
  });

  it("is read again once Settings closes, as Studio's is: a token saved there shows the files", async () => {
    await showGated();
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(1);
    ipcMock.hubRepo.mockResolvedValue(VIEW);
    await act(async () => {
      window.dispatchEvent(new Event("app:settings-closed"));
      await new Promise((r) => setTimeout(r, 5));
    });
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getAllByRole("button", { name: "Download" })).toHaveLength(2);
  });

  it("says the same again when Settings closes with no token saved", async () => {
    await showGated();
    await act(async () => {
      window.dispatchEvent(new Event("app:settings-closed"));
      await new Promise((r) => setTimeout(r, 5));
    });
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(2);
    within(screen.getByRole("alert")).getByRole("button", { name: "Open Settings" });
  });

  it("a page read for any other reason is left alone when Settings closes", async () => {
    await show(() => undefined);
    await act(async () => {
      window.dispatchEvent(new Event("app:settings-closed"));
      await new Promise((r) => setTimeout(r, 5));
    });
    expect(ipcMock.hubRepo).toHaveBeenCalledTimes(1);
  });
});

describe("a page Browse has already read", () => {
  it("shows what was read, and asks Hugging Face nothing more", async () => {
    render(
      <RepoDetail repoId={VIEW.id} loaded={VIEW} onBack={() => undefined} onStarted={() => undefined} />,
    );
    await act(async () => {
      await new Promise((r) => setTimeout(r, 5));
    });
    expect(ipcMock.hubRepo).not.toHaveBeenCalled();
    expect(screen.getAllByRole("button", { name: "Download" })).toHaveLength(2);
  });
});

// ---- A model whose kind this version can't open yet ----------------------------------
//
// The owner's photo: a red box saying the files "would not load", over a memory verdict on
// every row ("Too large", "Fits with limits"), a ticked box offering the image file, and
// four dimmed Download buttons with no word beside them. The page must say one true thing.

/** The sizes of the owner's repository (its real file list, 2026-11-27) under another name. */
const SIZES: [string, number][] = [
  ["Q8_0", 27_820_341_856],
  ["Q6_K", 23_490_083_680],
  ["Q5_K_M", 19_906_679_008],
  ["Q5_K_S", 18_628_899_040],
];

const red: FitResult = { ...fit, verdict: "red", sentence: "Too large." };
const yellow: FitResult = { ...fit, verdict: "yellow", sentence: "Fits with limits." };

const CANT_OPEN_VIEW: RepoView = {
  ...VIEW,
  id: "someone/inkling-next-GGUF",
  architecture: "futurearch",
  architectureSupported: false,
  contextLength: 1_048_576,
  parameters: 26e9,
  projector: { path: "mmproj-F16.gguf", size: 639_348_160, sha256: "1".repeat(64) },
  variants: SIZES.map(([label, size], i) => ({
    label,
    files: [{ path: `next-${label}.gguf`, size, sha256: "0".repeat(64) }],
    totalSize: size,
    bits: null,
    fit: i === 0 ? red : yellow,
    installed: false,
    hasChecksum: true,
  })),
};

const STATUS: UpdateStatus = {
  configured: true,
  autoCheck: true,
  currentVersion: "0.2.1",
  checking: false,
  checked: true,
  downloading: null,
  available: null,
  ready: null,
  error: null,
};

async function open(view: RepoView) {
  ipcMock.hubRepo.mockResolvedValue(view);
  render(<RepoDetail repoId={view.id} onBack={() => undefined} onStarted={() => undefined} />);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 5));
  });
}

// D3 and "an early layout hidden in a file that is not the smallest": the page judged the
// repository by one file and the listing, and each row promised Download whatever its own file
// was. A row now says what its own file's first bytes say (`check`), read when the page opens.
describe("what a file's row promises before the click", () => {
  const variant = (label: string, check: RepoView["variants"][number]["check"]) => ({
    label,
    files: [{ path: `alpha-${label}.gguf`, size: 1e9, sha256: "0".repeat(64) }],
    totalSize: 1e9,
    bits: null,
    fit,
    installed: false,
    hasChecksum: true,
    check,
  });
  /** The page could read no kind for the repository: its smallest file names none, and so does the listing. */
  const NOTHING_READ: RepoView = {
    ...VIEW,
    architecture: null,
    architectureSupported: null,
    projector: null,
    variants: [variant("Q8_0", "opens"), variant("Q4_K_M", null)],
  };
  const rowOf = (label: string) => screen.getByText(label).closest("li") as HTMLElement;

  it("says Not checked yet for a file it could not read, and makes no promise for it", async () => {
    await open(NOTHING_READ);
    const row = rowOf("Q4_K_M");
    const label = within(row).getByText("Not checked yet");
    // No verdict and no filled button: nothing positive before the file is read.
    expect(row.textContent).not.toContain("Fits");
    const button = within(row).getByRole("button", { name: "Download" });
    expect(button.className).not.toContain("btn-primary");
    expect(button.getAttribute("aria-describedby")).toBe(label.id);
    expect(label.getAttribute("data-tip")).toBe(
      "The app could not read this file yet. Download reads it first, and starts only if this version can open it.",
    );
    // No box: nothing says the model cannot open.
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("fills only the best file's Download once one is marked", async () => {
    await open({ ...NOTHING_READ, variants: [{ ...variant("Q8_0", "opens"), bits: 8.5 }, { ...variant("Q4_K_M", "opens"), bits: 4.8 }] });
    const download = (label: string) => within(rowOf(label)).getByRole("button", { name: "Download" }).className;
    expect(download("Q8_0")).toContain("btn-primary");
    expect(download("Q4_K_M")).toContain("raised");
    expect(download("Q4_K_M")).not.toContain("btn-primary");
  });

  it("keeps Download and the verdict for a file it read and can open", async () => {
    await open(NOTHING_READ);
    const row = rowOf("Q8_0");
    expect(within(row).queryByText("Not checked yet")).toBeNull();
    expect(row.textContent).toContain("Fits");
    expect(within(row).getByRole("button", { name: "Download" }).getAttribute("aria-describedby")).toBeNull();
  });

  it("reads the file first when Download is clicked, and says why when the app then refuses it", async () => {
    ipcMock.startDownload.mockRejectedValueOnce({
      code: "cant_open",
      message: "This file does not say what kind of model it is, so this version can't open it.",
      nextStep: "Pick another file. Nothing was downloaded.",
      details: "",
    });
    await open(NOTHING_READ);
    await act(async () => fireEvent.click(within(rowOf("Q4_K_M")).getByRole("button", { name: "Download" })));
    expect(ipcMock.startDownload).toHaveBeenCalledWith("someone/alpha-GGUF", "a".repeat(40), "Q4_K_M", false);
    const alert = screen.getByRole("alert");
    within(alert).getByText("This file does not say what kind of model it is, so this version can't open it.");
    within(alert).getByText("Pick another file. Nothing was downloaded.");
  });

  it("says a file is in an early layout on its own row, while the files that open keep Download", async () => {
    await open({ ...VIEW, projector: null, variants: [variant("Q8_0", "opens"), variant("Q4_K_M", "layout")] });
    const early = rowOf("Q4_K_M");
    within(early).getByText("Can't be read");
    // R3-33: the reason is words on the row, under its name, not a tooltip only a mouse reaches.
    expect(within(early).getByText("This file is in an early layout.").tagName).toBe("P");
    expect(within(early).queryByRole("button", { name: "Download" })).toBeNull();
    expect(early.textContent).not.toContain("Fits");
    // It can still be compared.
    expect(within(early).getByRole("button", { name: /Add to comparison/ })).toBeTruthy();
    expect(within(rowOf("Q8_0")).getByRole("button", { name: "Download" })).toBeTruthy();
    // The repository as a whole opens: no box above the list.
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("says the same for a file that is not for chat, or of a kind the runner has not learned", async () => {
    await open({
      ...VIEW,
      projector: null,
      variants: [variant("Q8_0", "opens"), variant("speech", "speech"), variant("picture", "picture"), variant("next", "unknownKind")],
    });
    for (const [label, short, title] of [
      ["speech", "Not for chat", "This is a speech or sound model"],
      ["picture", "Not for chat", "This is a picture or video model"],
      ["next", "Can't open yet", "This version can't open this model yet"],
    ] as const) {
      const row = rowOf(label);
      within(row).getByText(short);
      within(row).getByText(`${title}.`);
      expect(within(row).queryByRole("button", { name: "Download" })).toBeNull();
      expect(row.textContent).not.toContain("Fits");
    }
  });

  it("an installed file says Installed, whatever was read", async () => {
    await open({ ...NOTHING_READ, variants: [{ ...variant("Q4_K_M", null), installed: true }] });
    const row = rowOf("Q4_K_M");
    expect(row.textContent).toContain("Installed");
    expect(within(row).queryByText("Not checked yet")).toBeNull();
    expect(row.textContent).toContain("Fits");
  });
});

/** A promise the test settles. */
function later<T>() {
  let settle: (value: T) => void = () => undefined;
  let fail: (err: unknown) => void = () => undefined;
  const promise = new Promise<T>((resolve, reject) => {
    settle = resolve;
    fail = reject;
  });
  return { promise, settle, fail };
}

async function settled() {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 5));
  });
}

// Fix round 1: the page waited for every file's first bytes (up to four seconds on a slow
// connection). It shows at once with what is known, and the other rows fill in when the checks
// of its files answer (`hub_file_checks`), asked once after it shows.
describe("the rows of a page fill in after it shows", () => {
  const row = (label: string, check: FileCheck | null) => ({
    label,
    files: [{ path: `alpha-${label}.gguf`, size: 1e9, sha256: "0".repeat(64) }],
    totalSize: 1e9,
    bits: null,
    fit,
    installed: false,
    hasChecksum: true,
    check,
  });
  const PAGE: RepoView = {
    ...VIEW,
    projector: null,
    variants: [row("Q8_0", "opens"), row("Q4_K_M", null), row("Q5_K_M", null), row("Q6_K", null)],
  };
  const rowOf = (label: string) => screen.getByText(label).closest("li") as HTMLElement;

  it("says Checking… on a row not known yet, then what the check found", async () => {
    const checks = later<Record<string, FileCheck | null>>();
    ipcMock.hubFileChecks.mockReturnValue(checks.promise);
    await open(PAGE);
    expect(ipcMock.hubFileChecks).toHaveBeenCalledTimes(1);
    expect(ipcMock.hubFileChecks).toHaveBeenCalledWith("someone/alpha-GGUF", "a".repeat(40));
    for (const label of ["Q4_K_M", "Q5_K_M", "Q6_K"]) {
      const r = rowOf(label);
      const words = within(r).getByText("Checking…");
      // Quiet, where "Not checked yet" would be: no positive word, no verdict, no fill.
      expect(words.className).toContain("text-fg-muted");
      expect(within(r).queryByText("Not checked yet")).toBeNull();
      expect(r.textContent).not.toContain("Fits");
      const button = within(r).getByRole("button", { name: "Download" });
      expect(button.className).not.toContain("btn-primary");
      expect(button.getAttribute("aria-describedby")).toBe(words.id);
    }
    // The row known when the page was made keeps its word.
    expect(within(rowOf("Q8_0")).getByRole("button", { name: "Download" }).getAttribute("aria-describedby")).toBeNull();

    await act(async () => checks.settle({ "alpha-Q4_K_M.gguf": "layout", "alpha-Q5_K_M.gguf": "opens", "alpha-Q6_K.gguf": null }));
    expect(screen.queryByText("Checking…")).toBeNull();
    expect(within(rowOf("Q4_K_M")).getByText("Can't be read")).toBeTruthy();
    expect(within(rowOf("Q4_K_M")).queryByRole("button", { name: "Download" })).toBeNull();
    expect(within(rowOf("Q5_K_M")).getByRole("button", { name: "Download" }).getAttribute("aria-describedby")).toBeNull();
    expect(rowOf("Q5_K_M").textContent).toContain("Fits");
    // No verdict in the answer: "Not checked yet", and the click reads the file first.
    expect(within(rowOf("Q6_K")).getByText("Not checked yet")).toBeTruthy();
    expect(rowOf("Q6_K").textContent).not.toContain("Fits");
    expect(ipcMock.hubFileChecks).toHaveBeenCalledTimes(1);
  });

  // Task M1 (Task F7's minor): a row that said "Not checked yet" or "Can't be read" kept an empty
  // line under its name, for a verdict that never comes, and stood 56 pixels high.
  /** The lines of words a row shows on its left: its name, then a verdict (or the line kept for
   *  it while the check of its file runs), then any note. */
  // [0.4.0] Not counting the plain-words line about the file's quality (`data-quant`).
  const kids = (label: string) => [...(rowOf(label).firstElementChild as HTMLElement).children].filter((c) => !c.hasAttribute("data-quant"));
  const lines = (label: string) => kids(label).length;

  it("keeps a line under a row's name only while its check runs, or for its verdict or its reason", async () => {
    const checks = later<Record<string, FileCheck | null>>();
    ipcMock.hubFileChecks.mockReturnValue(checks.promise);
    await open({ ...PAGE, variants: [...PAGE.variants, { ...row("Q2_K", null), hasChecksum: false }] });
    // Checking: the line the verdict may take, so the row keeps its height when it comes.
    for (const label of ["Q4_K_M", "Q5_K_M", "Q6_K"]) expect(lines(label), label).toBe(2);
    expect(lines("Q8_0")).toBe(2);
    expect(lines("Q2_K")).toBe(3);

    await act(async () =>
      checks.settle({ "alpha-Q4_K_M.gguf": "layout", "alpha-Q5_K_M.gguf": "opens", "alpha-Q6_K.gguf": null, "alpha-Q2_K.gguf": null }),
    );
    // Can't be read: no verdict will come, and its reason takes the line (R3-33), so the row
    // keeps its height. Not checked yet: no line.
    expect(within(rowOf("Q4_K_M")).getByText("Can't be read")).toBeTruthy();
    expect(lines("Q4_K_M")).toBe(2);
    expect(kids("Q4_K_M")[1]?.textContent).toBe("This file is in an early layout.");
    expect(within(rowOf("Q6_K")).getByText("Not checked yet")).toBeTruthy();
    expect(lines("Q6_K")).toBe(1);
    // A file that opens has its verdict on that line.
    expect(rowOf("Q5_K_M").textContent).toContain("Fits");
    expect(lines("Q5_K_M")).toBe(2);
    // A note stays, right under the name.
    expect(lines("Q2_K")).toBe(2);
    expect(kids("Q2_K")[1]?.textContent).toBe("No checksum is published for this file.");
  });

  it("keeps no line under a row's name once the checks fail", async () => {
    ipcMock.hubFileChecks.mockRejectedValue({ code: "network", message: "Hugging Face could not be reached.", nextStep: "", details: "" });
    await open(PAGE);
    for (const label of ["Q4_K_M", "Q5_K_M", "Q6_K"]) {
      expect(within(rowOf(label)).getByText("Not checked yet")).toBeTruthy();
      expect(lines(label), label).toBe(1);
    }
    expect(lines("Q8_0")).toBe(2);
  });

  it("lets Download on a row that is being checked read the file itself, as before", async () => {
    const checks = later<Record<string, FileCheck | null>>();
    ipcMock.hubFileChecks.mockReturnValue(checks.promise);
    ipcMock.startDownload.mockResolvedValue("group-1");
    await open(PAGE);
    expect(within(rowOf("Q4_K_M")).getByText("Checking…")).toBeTruthy();
    await act(async () => fireEvent.click(within(rowOf("Q4_K_M")).getByRole("button", { name: "Download" })));
    expect(ipcMock.startDownload).toHaveBeenCalledWith("someone/alpha-GGUF", "a".repeat(40), "Q4_K_M", false);
    await act(async () => checks.settle({}));
  });

  it("says Not checked yet on every such row when the checks fail", async () => {
    ipcMock.hubFileChecks.mockRejectedValue({ code: "network", message: "Hugging Face could not be reached.", nextStep: "", details: "" });
    await open(PAGE);
    expect(screen.getAllByText("Not checked yet")).toHaveLength(3);
    expect(screen.queryByText("Checking…")).toBeNull();
    // No banner: the page itself was read.
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks nothing when every row is known, or when the page says the model can't open", async () => {
    await open(VIEW);
    cleanup();
    await open({ ...PAGE, architecture: "futurearch", architectureSupported: false });
    cleanup();
    // An installed file says Installed whatever its check.
    await open({ ...PAGE, variants: [row("Q8_0", "opens"), { ...row("Q4_K_M", null), installed: true }] });
    expect(ipcMock.hubFileChecks).not.toHaveBeenCalled();
    expect(screen.queryByText("Checking…")).toBeNull();
  });

  it("drops a late answer for a page the person has left", async () => {
    const first = later<Record<string, FileCheck | null>>();
    const second = later<Record<string, FileCheck | null>>();
    ipcMock.hubFileChecks.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    ipcMock.hubRepo.mockResolvedValueOnce(PAGE).mockResolvedValueOnce({ ...PAGE, id: "someone/beta-GGUF" });
    const view = render(<RepoDetail repoId="someone/alpha-GGUF" onBack={() => undefined} onStarted={() => undefined} />);
    await settled();
    view.rerender(<RepoDetail repoId="someone/beta-GGUF" onBack={() => undefined} onStarted={() => undefined} />);
    await settled();
    expect(ipcMock.hubFileChecks).toHaveBeenLastCalledWith("someone/beta-GGUF", "a".repeat(40));
    // The first page's answer comes after the person moved on: nothing changes.
    await act(async () => first.settle({ "alpha-Q4_K_M.gguf": "speech" }));
    expect(screen.queryByText("Not for chat")).toBeNull();
    expect(screen.getAllByText("Checking…")).toHaveLength(3);
    await act(async () => second.settle({ "alpha-Q4_K_M.gguf": "picture" }));
    within(rowOf("Q4_K_M")).getByText("Not for chat");
    within(rowOf("Q4_K_M")).getByText("This is a picture or video model.");
    expect(screen.queryByText("This is a speech or sound model.")).toBeNull();
  });
});

describe("the page of a model this version can't open yet", () => {
  it("says it once, in plain words, and whose fault it is not", async () => {
    await open(CANT_OPEN_VIEW);
    const box = screen.getByRole("status", { name: "This version can't open this model yet" });
    expect(within(box).getByText("This version can't open this model yet")).toBeTruthy();
    expect(box.textContent).toContain("It is a “futurearch” model.");
    expect(box.textContent).toContain("Nothing is wrong with your computer.");
    expect(box.textContent).toContain("the model may work then. Download is switched off until then.");
    // The words the owner met: the library's name and "architecture".
    expect(document.body.textContent).not.toMatch(/llama\.cpp|architecture|Pick a different model/i);
    // Said once: no second box and no alert.
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getAllByText("This version can't open this model yet")).toHaveLength(1);
  });

  it("gives no memory verdict, which would say the opposite", async () => {
    await open(CANT_OPEN_VIEW);
    expect(screen.queryByText(/Fits|Too large/)).toBeNull();
    expect(screen.queryByText(/Memory estimates assume/)).toBeNull();
    expect(screen.getByText("Memory use is worked out once this version can open the model.")).toBeTruthy();
    // What lets a person judge whether it is worth waiting for stays: the sizes.
    const rows = screen.getAllByRole("listitem");
    expect(rows).toHaveLength(4);
    expect(within(rows[0]!).getByText("27.8 GB")).toBeTruthy();
    expect(within(rows[2]!).getByText("19.9 GB")).toBeTruthy();
  });

  it("offers no image file, since nothing is downloaded", async () => {
    await open(CANT_OPEN_VIEW);
    expect(screen.queryByRole("switch")).toBeNull();
    expect(screen.queryByText(/image file/i)).toBeNull();
  });

  it("puts words where Download would be, and no dimmed button", async () => {
    await open(CANT_OPEN_VIEW);
    const rows = screen.getAllByRole("listitem");
    for (const row of rows) {
      expect(within(row).queryByRole("button", { name: "Download" })).toBeNull();
      expect(within(row).getByText("Can't open yet")).toBeTruthy();
      // Every button left is enabled: Add to comparison still works.
      for (const b of within(row).queryAllByRole("button")) expect((b as HTMLButtonElement).disabled).toBe(false);
      expect(within(row).getByRole("button", { name: /Add to comparison/ })).toBeTruthy();
    }
    expect(ipcMock.startDownload).not.toHaveBeenCalled();
  });

  it("keeps saying a file has no published checksum, since that stays true", async () => {
    await open({
      ...CANT_OPEN_VIEW,
      variants: CANT_OPEN_VIEW.variants.map((v, i) => (i === 1 ? { ...v, hasChecksum: false } : v)),
    });
    expect(screen.getAllByText("No checksum is published for this file.")).toHaveLength(1);
  });

  it("marks the kind in the header as the problem, not just another label", async () => {
    await open(CANT_OPEN_VIEW);
    const badges = document.querySelectorAll('[data-tone="danger"]');
    expect(badges).toHaveLength(1);
    expect(badges[0]!.textContent).toBe("futurearch");
    // The other badges are facts and keep their look.
    expect(screen.getByText("26B params").closest("[data-tone]")).toBeNull();
  });

  it("shows the kind's own text with its invisible characters made visible", async () => {
    await open({ ...CANT_OPEN_VIEW, architecture: "fu\u202Eture" });
    const box = screen.getByRole("status", { name: "This version can't open this model yet" });
    expect(box.textContent).toContain("It is a “fu[U+202E]ture” model.");
  });

  it("says \"an\" before a kind that starts with a vowel sound", async () => {
    await open({ ...CANT_OPEN_VIEW, architecture: "inkling3_loop" });
    const box = screen.getByRole("status", { name: "This version can't open this model yet" });
    expect(box.textContent).toContain("It is an “inkling3_loop” model.");
  });

  it("says plainly when the file names no kind, and offers no update for that", async () => {
    await open({ ...CANT_OPEN_VIEW, architecture: null });
    const box = screen.getByRole("status", { name: "This version can't open this model yet" });
    expect(box.textContent).toContain("This file does not say what kind of model it is, so this version can't open it.");
    expect(box.textContent).not.toContain("a newer model runner");
    expect(within(box).queryByRole("button", { name: "Check for updates" })).toBeNull();
  });

  it("answers Check for updates on the page, and says when nothing newer exists", async () => {
    ipcMock.checkForUpdate.mockResolvedValue(null);
    ipcMock.updateStatus.mockResolvedValue(STATUS);
    await open(CANT_OPEN_VIEW);
    const button = screen.getByRole("button", { name: "Check for updates" });
    await act(async () => fireEvent.click(button));
    expect(ipcMock.checkForUpdate).toHaveBeenCalledTimes(1);
    expect(
      screen.getByText("You have the latest version (0.2.1). It can't open this model yet, so check again later."),
    ).toBeTruthy();
    expect((screen.getByRole("button", { name: "Check for updates" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("says when a newer version was found and is being downloaded", async () => {
    ipcMock.checkForUpdate.mockResolvedValue({ version: "0.3.0", date: null, notes: null });
    ipcMock.updateStatus.mockResolvedValue({
      ...STATUS,
      downloading: "0.3.0",
      available: { version: "0.3.0", date: null, notes: null },
    });
    await open(CANT_OPEN_VIEW);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Check for updates" })));
    expect(screen.getByText("Downloading version 0.3.0…")).toBeTruthy();
  });

  it("says why a check did not work, once, and lets the person try again", async () => {
    ipcMock.checkForUpdate.mockRejectedValue({
      code: "update_check",
      message: "The update check failed.",
      nextStep: "",
      details: "",
    });
    ipcMock.updateStatus.mockResolvedValue({ ...STATUS, checked: false, error: "Could not reach github.com." });
    await open(CANT_OPEN_VIEW);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Check for updates" })));
    expect(screen.getByText(/Could not reach github\.com\./)).toBeTruthy();
    expect(screen.getAllByText(/Could not reach github\.com\./)).toHaveLength(1);
    expect((screen.getByRole("button", { name: "Check for updates" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("says when this copy cannot update itself", async () => {
    ipcMock.updateStatus.mockResolvedValue({ ...STATUS, configured: false, checked: false });
    await open(CANT_OPEN_VIEW);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Check for updates" })));
    // Nothing to ask: the check is not started on a copy that has no updater.
    expect(ipcMock.checkForUpdate).not.toHaveBeenCalled();
    expect(
      screen.getByText("This copy can't update itself. New versions are on the project's GitHub releases page."),
    ).toBeTruthy();
  });
});

describe("a long repository name", () => {
  /** The owner's own photo cut it off ("...Brilliance-50X-V2-AGI...") with no way to read it. */
  it("can be read in full: the heading carries it as its tooltip", async () => {
    await open(CANT_OPEN_VIEW);
    const heading = screen.getByRole("heading", { name: "someone/inkling-next-GGUF" });
    expect(heading.getAttribute("title")).toBe("someone/inkling-next-GGUF");
  });
});

/** 0.3.0 Voice (design 6.3): a speech model of a family Voice runs (Kokoro) is not for chat,
 *  and Voice gets it: the box says so and opens Voice's *Get models*. */
describe("the page of a voice model", () => {
  const VOICE: RepoView = { ...CANT_OPEN_VIEW, architecture: "kokoro", cantOpenWhy: "voice", projector: null };

  it("says it is a voice model and opens Voice", async () => {
    await open(VOICE);
    const box = screen.getByRole("status", { name: "This is a voice model" });
    expect(box.textContent).toContain("Get it in Voice.");
    expect(box.textContent).not.toMatch(/newer|update|runner|yet|Studio|nothing in this app/i);
    expect(screen.queryByRole("button", { name: "Check for updates" })).toBeNull();
    const asked = vi.fn();
    window.addEventListener("app:open-voice", asked);
    fireEvent.click(within(box).getByRole("button", { name: "Open Voice" }));
    window.removeEventListener("app:open-voice", asked);
    expect(asked).toHaveBeenCalledTimes(1);
    expect((asked.mock.calls[0]![0] as CustomEvent).detail).toBe("models");
  });

  it("puts 'Not for chat' where Download would be", async () => {
    await open(VOICE);
    for (const row of screen.getAllByRole("listitem")) {
      expect(within(row).getByText("Not for chat")).toBeTruthy();
      expect(within(row).queryByRole("button", { name: "Download" })).toBeNull();
    }
    expect(screen.queryByText(/Fits|Too large|Can't open yet/)).toBeNull();
  });
});

describe("the page of a picture or video model", () => {
  const PICTURE: RepoView = { ...CANT_OPEN_VIEW, architecture: "flux", cantOpenWhy: "picture", projector: null };

  it("says what it is, not that an update may open it", async () => {
    await open(PICTURE);
    const box = screen.getByRole("status", { name: "This is a picture or video model" });
    expect(box.textContent).toContain("It can't chat. Add it in Studio → Get models.");
    expect(box.textContent).not.toMatch(/newer|update|runner|yet/i);
    expect(within(box).queryByRole("button")).toBeNull();
    expect(screen.queryByText("This version can't open this model yet")).toBeNull();
  });

  it("puts 'Not for chat' where Download would be, with no memory verdict", async () => {
    await open(PICTURE);
    const rows = screen.getAllByRole("listitem");
    for (const row of rows) {
      expect(within(row).getByText("Not for chat")).toBeTruthy();
      expect(within(row).queryByRole("button", { name: "Download" })).toBeNull();
    }
    expect(screen.queryByText(/Fits|Too large|Can't open yet/)).toBeNull();
    expect(screen.queryByRole("switch")).toBeNull();
    // "Worked out once this version can open the model" would promise what is not true.
    expect(screen.queryByText(/Memory/)).toBeNull();
  });
});

/**
 * A speech or sound model: the engine may know its kind (text-to-speech Kokoro) or not (whisper's),
 * and either way it can't chat and no newer version changes that. Fourteen of the 48 repositories
 * a default search would still have red-boxed were speech models, under "a newer version may open
 * it".
 */
describe("the page of a speech or sound model", () => {
  const SPEECH: RepoView = { ...CANT_OPEN_VIEW, architecture: "whisper", cantOpenWhy: "speech", projector: null };

  it("says what it is, not that an update may open it", async () => {
    await open(SPEECH);
    const box = screen.getByRole("status", { name: "This is a speech or sound model" });
    expect(box.textContent).toContain("It can't chat, and nothing in this app uses it.");
    expect(box.textContent).not.toMatch(/newer|update|runner|yet|Studio/i);
    expect(within(box).queryByRole("button")).toBeNull();
    expect(screen.queryByRole("button", { name: "Check for updates" })).toBeNull();
    expect(screen.queryByText("This version can't open this model yet")).toBeNull();
  });

  it("puts 'Not for chat' where Download would be, with no verdict, no memory line, no image box", async () => {
    await open(SPEECH);
    for (const row of screen.getAllByRole("listitem")) {
      expect(within(row).getByText("Not for chat")).toBeTruthy();
      expect(within(row).queryByRole("button", { name: "Download" })).toBeNull();
    }
    expect(screen.queryByText(/Fits|Too large|Can't open yet|Memory/)).toBeNull();
    expect(screen.queryByRole("switch")).toBeNull();
  });
});

/**
 * An early upload of a kind the engine knows (Inkling 2's, before llama.cpp settled the format):
 * the name is known, the file still fails to load, and no update changes what the file holds.
 * After the bump these repositories lost their red box and were offered as 9 to 17 GB downloads
 * that failed afterwards.
 */
describe("the page of a file in an early layout", () => {
  const EARLY: RepoView = { ...CANT_OPEN_VIEW, architecture: "inkling2", cantOpenWhy: "layout" };

  it("says why, and that an update will not change it, with no update button", async () => {
    await open(EARLY);
    const box = screen.getByRole("status", { name: "This file is in an early layout" });
    expect(box.textContent).toContain("before the format was final");
    expect(box.textContent).toContain("won't change that");
    expect(box.textContent).toContain("newer upload of the same model");
    expect(box.textContent).not.toMatch(/may work|newer version/i);
    expect(within(box).queryByRole("button")).toBeNull();
    expect(screen.queryByRole("button", { name: "Check for updates" })).toBeNull();
  });

  it("puts 'Can't be read' where Download would be, with no verdict and no memory line", async () => {
    await open(EARLY);
    for (const row of screen.getAllByRole("listitem")) {
      expect(within(row).getByText("Can't be read")).toBeTruthy();
      expect(within(row).queryByRole("button", { name: "Download" })).toBeNull();
    }
    expect(screen.queryByText(/Fits|Too large|Memory/)).toBeNull();
    expect(screen.queryByRole("switch")).toBeNull();
  });
});

describe("the page of a model this version can open", () => {
  it("is as it was: image file offered, fit shown, Download on", async () => {
    await open({ ...VIEW, variants: VIEW.variants.map((v) => ({ ...v, fit: yellow })) });
    expect(screen.queryByRole("status", { name: "This version can't open this model yet" })).toBeNull();
    expect(screen.getByRole("switch")).toBeTruthy();
    expect(screen.getByText(/Memory estimates assume the model remembers 8,192 tokens/)).toBeTruthy();
    expect(screen.getAllByText("Fits with limits.", { exact: false }).length).toBeGreaterThan(0);
    for (const b of screen.getAllByRole("button", { name: "Download" })) expect((b as HTMLButtonElement).disabled).toBe(false);
    expect(screen.queryByText("Can't open yet")).toBeNull();
    expect(screen.getByText("sample").closest("[data-tone]")).toBeNull();
  });

  it("is as it was when nobody knows (null), too", async () => {
    await open({ ...VIEW, architectureSupported: null });
    expect(screen.queryByRole("status", { name: "This version can't open this model yet" })).toBeNull();
    expect(screen.getAllByRole("button", { name: "Download" })).toHaveLength(2);
  });
});

// [0.4.0 B5] The one file marked "Best for this computer", and every file in plain words.
describe("the file marked best for this computer", () => {
  type Row = { label: string; bits: number | null; verdict?: "green" | "yellow" | "red"; check?: FileCheck | null; installed?: boolean };
  async function showRows(rows: Row[]) {
    const view: RepoView = {
      ...VIEW,
      variants: rows.map((r) => ({
        label: r.label,
        files: [{ path: `alpha-${r.label}.gguf`, size: 1e9, sha256: "0".repeat(64) }],
        totalSize: 1e9,
        bits: r.bits,
        fit: { ...fit, verdict: r.verdict ?? "green" },
        installed: r.installed ?? false,
        hasChecksum: true,
        check: r.check === undefined ? ("opens" as const) : r.check,
      })),
    };
    ipcMock.hubRepo.mockResolvedValue(view);
    render(<RepoDetail repoId="someone/alpha-GGUF" onBack={() => undefined} onStarted={() => undefined} />);
    await act(async () => {
      await new Promise((r) => setTimeout(r, 5));
    });
  }
  const marked = () => screen.queryAllByText("Best for this computer").map((b) => b.closest("li")?.textContent ?? "");

  it("marks the largest green file that is not full size", async () => {
    await showRows([
      { label: "Q4_K_M", bits: 4.85 },
      { label: "Q8_0", bits: 8.5 },
      { label: "F16", bits: 16 },
    ]);
    const rows = marked();
    expect(rows).toHaveLength(1);
    expect(rows[0]).toContain("Q8_0");
  });

  it("marks nothing when no file is green", async () => {
    await showRows([{ label: "Q4_K_M", bits: 4.85, verdict: "yellow" }, { label: "Q2_K", bits: 2.9, verdict: "red" }]);
    expect(marked()).toEqual([]);
  });

  it("does not mark a file whose check is not \"opens\"", async () => {
    await showRows([
      { label: "Q8_0", bits: 8.5, check: null },
      { label: "Q4_K_M", bits: 4.85 },
    ]);
    const rows = marked();
    expect(rows).toHaveLength(1);
    expect(rows[0]).toContain("Q4_K_M");
  });

  it("an installed green file can be the marked one", async () => {
    await showRows([{ label: "Q5_K_M", bits: 5.7, installed: true, check: null }]);
    expect(marked()[0]).toContain("Q5_K_M");
  });

  it("describes each file in plain words and says nothing for an unknown label", async () => {
    await showRows([
      { label: "Q4_K_M", bits: 4.85 },
      { label: "weird-upload", bits: null },
    ]);
    const items = screen.getAllByRole("listitem");
    expect(items[0]!.textContent).toContain("Smaller file, good quality");
    expect(items[1]!.textContent).not.toMatch(/file, |quality/);
  });
});
