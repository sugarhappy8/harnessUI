// [1.1.0 V3] Settings -> Diagnostics: what the models have written, and how fast.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ChatModelUsage, ChatUsageStats, ModelOption } from "../../lib/types";
import { USAGE_WORDS } from "../../lib/words";
import { useApp } from "../../store/app";
import { UsageStats } from "./UsageStats";

const chatUsageStats = vi.hoisted(() => vi.fn<(sinceDays: number | null) => Promise<ChatUsageStats>>());
vi.mock("../../lib/ipc", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../lib/ipc")>()),
  chatUsageStats,
}));

function row(modelRef: string | null, rest: Partial<ChatModelUsage> = {}): ChatModelUsage {
  return { modelRef, replies: 1, promptTokens: 10, completionTokens: 5, thinkingMs: 0, lastUsedAt: 1, tokensPerSecond: 20, ...rest };
}
/** The totals are the sums of the rows, as the app's are. */
function stats(...models: ChatModelUsage[]): ChatUsageStats {
  const sum = (key: "replies" | "promptTokens" | "completionTokens" | "thinkingMs") => models.reduce((n, m) => n + m[key], 0);
  return {
    replies: sum("replies"),
    promptTokens: sum("promptTokens"),
    completionTokens: sum("completionTokens"),
    thinkingMs: sum("thinkingMs"),
    models,
  };
}
const option = (ref: string, extra: Partial<ModelOption> = {}): ModelOption => ({
  ref,
  label: ref.split("/").pop()!,
  source: "local",
  contextLength: null,
  ...extra,
});

/** Draws the card and lets the answers that are there come in. */
async function show() {
  await act(async () => {
    render(<UsageStats />);
  });
  return screen.getByRole("region", { name: "Usage and speed" });
}
const press = (name: string) => act(async () => void fireEvent.click(screen.getByRole("button", { name })));
/** What a total says, by its name. */
const total = (name: string) => screen.getByText(name, { selector: "dt" }).nextElementSibling?.textContent;
/** The rows of the table, cell by cell. */
const rows = () =>
  within(screen.getByRole("table"))
    .getAllByRole("row")
    .slice(1)
    .map((r) => [...r.children].map((c) => c.textContent));
const names = () => within(screen.getByRole("table")).getAllByRole("rowheader").map((c) => c.textContent);

beforeEach(() => {
  chatUsageStats.mockReset();
  useApp.setState({ modelOptions: [] });
});
afterEach(cleanup);

describe("Usage and speed", () => {
  it("shows the totals and a row for each model", async () => {
    useApp.setState({ modelOptions: [option("local:/m/Qwen3-8B-Q4_K_M.gguf", { friendlyName: "Qwen3 8B" })] });
    chatUsageStats.mockResolvedValue(
      stats(
        row("local:/m/Qwen3-8B-Q4_K_M.gguf", { replies: 1214, promptTokens: 612_480, completionTokens: 98_310, thinkingMs: 7_500_000, tokensPerSecond: 41.68 }),
        row("remote:3:llama3.2", { replies: 2, promptTokens: 100, completionTokens: 40, tokensPerSecond: 12 }),
      ),
    );
    const card = await show();
    expect(chatUsageStats.mock.calls).toEqual([[30]]);
    expect(card.textContent).toContain(USAGE_WORDS.intro);
    expect(total("Replies")).toBe("1,216");
    expect(total("Tokens read")).toBe("612,580");
    expect(total("Tokens written")).toBe("98,350");
    expect(total("Thinking time")).toBe("2 h 5 min");
    expect(rows()).toEqual([
      ["Qwen3 8B", "1,214", "612,480", "98,310", "41.7"],
      ["llama3.2", "2", "100", "40", "12.0"],
    ]);
  });

  it("is a table with a caption and headers, in a box the keyboard can scroll", async () => {
    chatUsageStats.mockResolvedValue(stats(row("remote:3:a")));
    await show();
    const table = screen.getByRole("table", { name: USAGE_WORDS.table.month });
    expect(within(table).getAllByRole("columnheader").map((h) => h.textContent)).toEqual([
      "Model",
      "Replies",
      "Tokens read",
      "Tokens written",
      "Tokens per second",
    ]);
    const box = screen.getByRole("region", { name: USAGE_WORDS.table.month });
    expect(box.contains(table)).toBe(true);
    expect(box.tabIndex).toBe(0);
    expect(box.className).toMatch(/(^| )overflow-auto( |$)/);
    expect(box.className).toMatch(/(^| )max-h-/);
  });

  // A reply that used tools is a message for each step, and each has its own numbers.
  it("says what counts as a reply, also to who hears the table", async () => {
    chatUsageStats.mockResolvedValue(stats(row("remote:3:a")));
    await show();
    const note = screen.getByText(USAGE_WORDS.counts);
    expect(note.textContent).toContain("one for each step");
    expect(screen.getByRole("table").getAttribute("aria-describedby")).toBe(note.id);
  });

  it("asks for the time that is chosen", async () => {
    chatUsageStats.mockImplementation(async (days) => stats(row("remote:3:a", { replies: days ?? 999 })));
    await show();
    const group = screen.getByRole("group", { name: "Time" });
    const pressed = () => within(group).getAllByRole("button").filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent);
    expect(within(group).getAllByRole("button").map((b) => b.textContent)).toEqual(["7 days", "30 days", "All time"]);
    expect(pressed()).toEqual(["30 days"]);
    expect(total("Replies")).toBe("30");
    await press("7 days");
    expect(pressed()).toEqual(["7 days"]);
    expect(total("Replies")).toBe("7");
    expect(screen.getByRole("status").textContent).toBe("Last 7 days: 7 replies");
    await press("All time");
    expect(total("Replies")).toBe("999");
    expect(chatUsageStats.mock.calls).toEqual([[30], [7], [null]]);
  });

  it("drops a late answer for a time that is not chosen any more", async () => {
    const answers = new Map<number | null, (s: ChatUsageStats) => void>();
    const failures = new Map<number | null, (e: unknown) => void>();
    chatUsageStats.mockImplementation(
      (days) =>
        new Promise((resolve, reject) => {
          answers.set(days, resolve);
          failures.set(days, reject);
        }),
    );
    await show();
    await press("7 days");
    await act(async () => answers.get(7)!(stats(row("remote:3:a", { replies: 7 }))));
    expect(total("Replies")).toBe("7");
    await act(async () => answers.get(30)!(stats(row("remote:3:a", { replies: 30 }))));
    expect(total("Replies")).toBe("7");
    // Nor does a late failure say anything.
    await press("All time");
    await press("7 days");
    await act(async () => failures.get(null)!({ code: "db", message: "No.", nextStep: "", details: "" }));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(total("Replies")).toBe("7");
  });

  it("says that it is counting, and never that there is nothing, until the answer is there", async () => {
    let answer: (s: ChatUsageStats) => void = () => undefined;
    chatUsageStats.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const card = await show();
    expect(screen.getByRole("status").textContent).toBe("Counting…");
    expect(card.querySelector("[aria-busy='true'] .skeleton")).not.toBeNull();
    expect(screen.queryByRole("table")).toBeNull();
    expect(card.textContent).not.toContain("No replies");
    await act(async () => answer(stats(row("remote:3:a"))));
    expect(card.querySelector("[aria-busy='true']")).toBeNull();
    expect(card.querySelector(".skeleton, .opacity-50")).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("Last 30 days: 1 reply");
    // The next time counts too: the numbers on screen are the last one's until then. They fade,
    // and the table keeps the name of the time they are for.
    await press("7 days");
    expect(screen.getByRole("status").textContent).toBe("Counting…");
    const table = screen.getByRole("table", { name: USAGE_WORDS.table.month });
    expect(card.querySelector("[aria-busy='true'].opacity-50")!.contains(table)).toBe(true);
    await act(async () => answer(stats(row("remote:3:a"))));
    expect(screen.getByRole("table", { name: USAGE_WORDS.table.week })).toBeTruthy();
    expect(card.querySelector(".opacity-50")).toBeNull();
  });

  it("does not say that there is nothing for a time that is still being counted", async () => {
    let answer: (s: ChatUsageStats) => void = () => undefined;
    chatUsageStats.mockResolvedValueOnce(stats());
    await show();
    chatUsageStats.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await press("7 days");
    expect(screen.queryByText(USAGE_WORDS.empty.week)).toBeNull();
    expect(screen.getByText(USAGE_WORDS.empty.month)).toBeTruthy();
    await act(async () => answer(stats()));
    expect(screen.getByText(USAGE_WORDS.empty.week)).toBeTruthy();
    expect(screen.queryByText(USAGE_WORDS.empty.month)).toBeNull();
  });

  it("says so when nothing is recorded, for the time chosen", async () => {
    chatUsageStats.mockResolvedValue(stats());
    await show();
    expect(screen.getByText(USAGE_WORDS.empty.month)).toBeTruthy();
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByText("Tokens read")).toBeNull();
    await press("7 days");
    expect(screen.getByText(USAGE_WORDS.empty.week)).toBeTruthy();
    await press("All time");
    expect(screen.getByText(USAGE_WORDS.empty.all)).toBeTruthy();
  });

  it("says when the numbers could not be read, and tries again", async () => {
    chatUsageStats.mockRejectedValueOnce({ code: "db", message: "The chats could not be read.", nextStep: "Try again.", details: "" });
    const card = await show();
    expect(within(screen.getByRole("alert")).getByText("The chats could not be read.")).toBeTruthy();
    expect(card.textContent).not.toContain("No replies");
    expect(card.querySelector(".skeleton")).toBeNull();
    chatUsageStats.mockResolvedValue(stats(row("remote:3:a", { replies: 3 })));
    const again = screen.getByRole("button", { name: "Try again" });
    again.focus();
    await press("Try again");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(total("Replies")).toBe("3");
    // The button is gone: the focus stays in the card.
    expect(card.contains(document.activeElement)).toBe(true);
    expect(chatUsageStats.mock.calls).toEqual([[30], [30]]);
  });

  it("leaves an error behind with its time", async () => {
    chatUsageStats.mockRejectedValueOnce({ code: "db", message: "No.", nextStep: "", details: "" });
    const card = await show();
    expect(screen.getByRole("alert")).toBeTruthy();
    let answer: (s: ChatUsageStats) => void = () => undefined;
    chatUsageStats.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await press("7 days");
    // It goes as soon as another time is chosen, not when that one's numbers are there.
    expect(screen.queryByRole("alert")).toBeNull();
    expect(card.querySelector("[aria-busy='true'] .skeleton")).not.toBeNull();
    await act(async () => answer(stats(row("remote:3:a", { replies: 3 }))));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(total("Replies")).toBe("3");
  });

  it("says what was not recorded instead of a nought", async () => {
    chatUsageStats.mockResolvedValue(
      stats(
        row("remote:3:slow", { tokensPerSecond: 0.02 }),
        row("remote:3:stopped", { completionTokens: 0, tokensPerSecond: null }),
        row("remote:3:silent", { promptTokens: 0, completionTokens: 0, tokensPerSecond: null }),
      ),
    );
    await show();
    expect(rows()).toEqual([
      ["slow", "1", "10", "5", "Under 0.1"],
      ["stopped", "1", "10", "0", "Not recorded"],
      ["silent", "1", "Not recorded", "Not recorded", "Not recorded"],
    ]);
    expect(total("Thinking time")).toBe("None recorded");
  });

  it("names each model as a person knows it, never by its path or reference", async () => {
    useApp.setState({
      modelOptions: [
        option("remote:9:harnessui-local", { source: "computer", label: "Gemma 4 — on Desk PC", computerName: "Desk PC" }),
        option("remote:2:openai/gpt-5.1", { source: "provider", label: "GPT-5.1 · OpenRouter" }),
      ],
    });
    chatUsageStats.mockResolvedValue(
      stats(
        row("local:/home/me/models/Gone-7B.gguf"),
        row("local:C:\\Users\\me\\models\\Also-gone.gguf"),
        row("local:/m/X-\u202Efuug.gguf"),
        row("remote:2:openai/gpt-5.1"),
        row("remote:4:qwen3:8b"),
        // Its replies only say which computer wrote them, not what was loaded there then.
        row("remote:9:harnessui-local"),
        row("remote:8:harnessui-local"),
        row("not a reference"),
        row(null),
      ),
    );
    const card = await show();
    expect(names()).toEqual([
      "Gone-7B.gguf",
      "Also-gone.gguf",
      "X-\\u{202E}fuug.gguf",
      "GPT-5.1 · OpenRouter",
      "qwen3:8b",
      "Models on Desk PC",
      "Models on another computer",
      "Model not recorded",
      "Model not recorded",
    ]);
    expect(card.textContent).not.toMatch(/local:|remote:|\/home\/|C:\\|harnessui-local|not a reference/);
    expect(card.querySelector("[title]")).toBeNull();
  });

  // Two copies of a model have a row each.
  it("tells two files of one name apart by their folder", async () => {
    useApp.setState({ modelOptions: [option("local:/disk/b/m.gguf")] });
    chatUsageStats.mockResolvedValue(
      stats(row("local:/disk/a/m.gguf"), row("local:/disk/b/m.gguf"), row("local:/disk/a/other.gguf")),
    );
    await show();
    expect(names()).toEqual(["m.gguf · a", "m.gguf · b", "other.gguf"]);
  });

  // A download is in <models>/<owner>/<repo>, so its last folders are the same wherever the
  // models folder is.
  it("tells the two places of a model apart after the models folder moved", async () => {
    const file = "bartowski/Llama-3.1-8B-GGUF/Llama-3.1-8B-Q4_K_M.gguf";
    chatUsageStats.mockResolvedValue(
      stats(
        row(`local:/home/me/.local/share/harnessui/models/${file}`),
        row(`local:/mnt/big/models/${file}`),
        row("local:C:\\Users\\me\\models\\m.gguf"),
        row("local:D:\\models\\m.gguf"),
        row("local:/root.gguf"),
        row("local:/srv/root.gguf"),
      ),
    );
    await show();
    expect(names()).toEqual([
      "Llama-3.1-8B-Q4_K_M.gguf · harnessui/models/bartowski/Llama-3.1-8B-GGUF",
      "Llama-3.1-8B-Q4_K_M.gguf · big/models/bartowski/Llama-3.1-8B-GGUF",
      "m.gguf · me\\models",
      "m.gguf · D:\\models",
      "root.gguf · /",
      "root.gguf · srv",
    ]);
  });

  // An endpoint that was removed and added again is a new one, and a model it does not list any
  // more has only its id. The number is the endpoint's own, so it is the same for every time.
  it("tells the same model on two endpoints apart, and two computers of one name", async () => {
    const computer = { source: "computer", label: "Gemma 4 — on Desk PC", computerName: "Desk PC" } as const;
    useApp.setState({
      modelOptions: [
        option("remote:5:llama3.2", { source: "provider", label: "llama3.2 · Ollama" }),
        option("remote:9:harnessui-local", computer),
        option("remote:10:harnessui-local", computer),
      ],
    });
    chatUsageStats.mockImplementation(async (days) =>
      days === 7
        ? stats(row("remote:4:llama3.2"))
        : stats(
            row("remote:5:llama3.2"),
            row("remote:4:llama3.2"),
            row("remote:3:llama3.2"),
            row("remote:3:qwen3:8b"),
            row("remote:8:harnessui-local"),
            row("remote:7:harnessui-local"),
            row("remote:9:harnessui-local"),
            row("remote:10:harnessui-local"),
          ),
    );
    await show();
    expect(names()).toEqual([
      "llama3.2 · Ollama",
      "llama3.2 · endpoint 4",
      "llama3.2 · endpoint 3",
      "qwen3:8b",
      "Models on another computer · no. 8",
      "Models on another computer · no. 7",
      "Models on Desk PC · no. 9",
      "Models on Desk PC · no. 10",
    ]);
    await press("7 days");
    expect(names()).toEqual(["llama3.2"]);
  });
});

describe("USAGE_WORDS.time", () => {
  it.each([
    [400, "Under 1 s"],
    [1000, "1 s"],
    [59_400, "59 s"],
    [59_600, "1 min"],
    [1_284_000, "21 min 24 s"],
    [3_599_600, "1 h"],
    [7_500_000, "2 h 5 min"],
  ])("%d ms is %s", (ms, words) => {
    expect(USAGE_WORDS.time(ms)).toBe(words);
  });
});
