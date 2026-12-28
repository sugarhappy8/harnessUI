import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ModelOption } from "../../lib/types";
import type { BenchRun, BenchSummary, EvalProgress, ModelProfile, ProfileView } from "./types";

const ipcMock = vi.hoisted(() => ({
  listModelOptions: vi.fn<() => Promise<ModelOption[]>>(),
  listProviders: vi.fn(async () => [
    { id: 1, name: "Fake", kind: "generic", baseUrl: "http://models.example.com:8080/v1", hasApiKey: false, enabled: true },
  ]),
  getModelProfile: vi.fn<(ref: string) => Promise<ProfileView>>(),
  forgetModelProfile: vi.fn<(key: string) => Promise<boolean>>(),
  startCapabilityCheck: vi.fn<(ref: string) => Promise<ModelProfile>>(),
  cancelEval: vi.fn<() => Promise<boolean>>(),
  onEvalProgress: vi.fn<(h: (p: EvalProgress) => void) => Promise<() => void>>(async () => () => undefined),
  listBenchTasks: vi.fn(async () => [
    { name: "a", title: "A", kind: "python", needs: "Python", runnable: false },
    { name: "b", title: "B", kind: "docs", needs: null, runnable: true },
  ]),
  listBenchRuns: vi.fn<() => Promise<BenchSummary[]>>(async () => []),
  getBenchRun: vi.fn<(id: string) => Promise<BenchRun>>(),
  startBenchmark: vi.fn<(ref: string) => Promise<BenchRun>>(),
}));
vi.mock("../../lib/ipc", () => ipcMock);

const { ModelCheck, chosenWords } = await import("./ModelCheck");
const { Benchmarks, RunTable, CompareTable } = await import("./Benchmarks");
const { benchConfirm, checkConfirm, CONFIRM_INPUT_DELAY_MS } = await import("./shared");
const { useApp } = await import("../../store/app");

const MODEL: ModelOption = { ref: "remote:1:fake-model", label: "fake-model", source: "provider", contextLength: null };

function profile(over: Partial<ModelProfile> = {}): ModelProfile {
  const probe = (name: "toolCalling" | "editing" | "errorRecovery", passed: boolean) => ({
    probe: name,
    passed,
    arrival: "native" as const,
    toolFailures: 0,
    failedEdits: 0,
    blocked: 0,
    steps: 2,
    tokens: 100,
    timeMs: 1000,
    status: "completed",
    note: "",
  });
  return {
    version: 1,
    label: "fake-model",
    checkedAt: Date.UTC(2026, 10, 12),
    chosen: "Temperature 0.2",
    defaults: { temperature: 0.2 },
    results: [
      {
        label: "Default",
        settings: { thinkingOff: false, temperature: null },
        passed: 1,
        toolFailures: 2,
        probes: [probe("toolCalling", true), probe("editing", false), probe("errorRecovery", false)],
      },
      {
        label: "Temperature 0.2",
        settings: { thinkingOff: false, temperature: 0.2 },
        passed: 3,
        toolFailures: 0,
        probes: [probe("toolCalling", true), probe("editing", true), probe("errorRecovery", true)],
      },
    ],
    ...over,
  };
}

const FORBIDDEN_LABELS = ["Allow once", "Deny", "Save", "Use", "Continue", "Send", "Stop"];

function buttonLabels(): string[] {
  return screen.queryAllByRole("button").map((b) => b.textContent ?? "");
}

describe("model check", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listModelOptions.mockResolvedValue([MODEL]);
    ipcMock.getModelProfile.mockResolvedValue({ available: true, reason: null, label: "fake-model", key: "modelProfile:0123456789abcdef", profile: null });
  });
  afterEach(cleanup);

  it("starts nothing until the user confirms, and says what a check does first", async () => {
    await act(async () => {
      render(<ModelCheck />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Check this model" }));
    });
    const dialog = screen.getByRole("alertdialog");
    for (const line of checkConfirm("models.example.com")) expect(dialog.textContent).toContain(line);
    expect(dialog.textContent).toContain("go to models.example.com.");
    expect(dialog.textContent).not.toContain("Nothing leaves this computer");
    // The start button ignores a click that comes right away.
    fireEvent.click(screen.getByRole("button", { name: "Start the check" }));
    expect(ipcMock.startCapabilityCheck).not.toHaveBeenCalled();
    for (const label of buttonLabels()) {
      for (const bad of FORBIDDEN_LABELS) expect(label).not.toContain(bad);
    }
    ipcMock.startCapabilityCheck.mockResolvedValue(profile());
    await act(async () => {
      await new Promise((r) => setTimeout(r, CONFIRM_INPUT_DELAY_MS + 50));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Start the check" }));
    });
    expect(ipcMock.startCapabilityCheck).toHaveBeenCalledWith("remote:1:fake-model");
  });

  it("shows the results table, the date and what was chosen, and forgets them", async () => {
    ipcMock.getModelProfile.mockResolvedValue({ available: true, reason: null, label: "fake-model", key: "modelProfile:0123456789abcdef", profile: profile() });
    await act(async () => {
      render(<ModelCheck />);
    });
    const table = screen.getByRole("table", { name: "Check results" });
    expect(table.textContent).toContain("Temperature 0.2 (chosen)");
    expect(table.textContent).toContain("native");
    expect(screen.getByLabelText("Chosen settings").textContent).toContain("temperature 0.2");
    expect(screen.getByText(/Checked /)).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Forget these settings" }));
    });
    expect(ipcMock.forgetModelProfile).toHaveBeenCalledWith("modelProfile:0123456789abcdef");
  });

  it("explains why a model cannot be checked", async () => {
    ipcMock.getModelProfile.mockResolvedValue({ available: false, reason: "Load this model to check it.", label: null, key: null, profile: null });
    await act(async () => {
      render(<ModelCheck />);
    });
    expect(screen.getByText("Load this model to check it.")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Check this model" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("words what a profile changes", () => {
    expect(chosenWords(profile())).toContain("temperature 0.2");
    expect(chosenWords(profile({ chosen: null, defaults: null }))).toContain("nothing changes");
    expect(chosenWords(profile({ chosen: "Default", defaults: {} }))).toContain("own settings");
    expect(chosenWords(profile({ chosen: "Thinking off", defaults: { thinking: false } }))).toContain("thinking off");
  });
});

function run(id: string, statuses: ("passed" | "failed" | "skipped")[]): BenchRun {
  const tasks = statuses.map((status, i) => ({
    name: `t${i}`,
    title: `Task ${i}`,
    kind: "python",
    status,
    note: "",
    checks: [],
    failedEdits: 0,
    unparsable: [],
    brokenEdits: status === "failed" ? 1 : 0,
    toolFailures: 0,
    failedCommands: status === "failed" ? 2 : 0,
    blocked: 0,
    steps: 3,
    promptTokens: 100,
    completionTokens: 10,
    timeMs: 2000,
    arrival: "native" as const,
    runStatus: "completed",
  }));
  return {
    id,
    startedAt: Date.UTC(2026, 10, 12),
    finishedAt: Date.UTC(2026, 10, 12),
    model: "fake-model",
    modelRef: MODEL.ref,
    settings: { thinkingOff: false, temperature: null },
    toolchains: ["Python"],
    cancelled: false,
    tasks,
    totals: {
      tasks: tasks.length,
      ran: tasks.filter((t) => t.status !== "skipped").length,
      completed: tasks.filter((t) => t.status === "passed").length,
      skipped: tasks.filter((t) => t.status === "skipped").length,
      brokenEdits: tasks.filter((t) => t.status === "failed").length,
      toolFailures: 0,
      failedCommands: 2 * tasks.filter((t) => t.status === "failed").length,
      blocked: 0,
      steps: 3 * tasks.length,
      tokens: 110 * tasks.length,
      timeMs: 2000 * tasks.length,
    },
  };
}

describe("benchmarks", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listModelOptions.mockResolvedValue([MODEL]);
  });
  afterEach(cleanup);

  it("says which tasks will be skipped and confirms before a run", async () => {
    await act(async () => {
      render(<Benchmarks />);
    });
    expect(screen.getByText(/Python not found: 1 tasks will be skipped/)).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Run the benchmark" }));
    });
    const dialog = screen.getByRole("alertdialog");
    for (const line of benchConfirm("models.example.com")) expect(dialog.textContent).toContain(line);
    expect(dialog.textContent).toContain("with your rights");
    expect(dialog.textContent).toContain("Run the benchmark only with a model you trust.");
    expect(ipcMock.startBenchmark).not.toHaveBeenCalled();
    for (const label of buttonLabels()) {
      for (const bad of FORBIDDEN_LABELS) expect(label).not.toContain(bad);
    }
  });

  it("shows a run with its totals, and two runs side by side", () => {
    const a = run("20261112-100000-aaaa", ["passed", "failed", "skipped"]);
    const b = run("20261112-110000-bbbb", ["passed", "passed", "skipped"]);
    const { unmount } = render(<RunTable run={a} />);
    const table = screen.getByRole("table", { name: "Benchmark results" });
    expect(table.textContent).toContain("1 of 2 completed, 1 skipped");
    expect(table.textContent).toContain("Task 1");
    unmount();
    render(<CompareTable a={a} b={b} />);
    const compare = screen.getByRole("table", { name: "Benchmark comparison" });
    expect(compare.textContent).toContain("1 of 2 completed");
    expect(compare.textContent).toContain("2 of 2 completed");
  });
});

describe("what the user is told before a run", () => {
  afterEach(() => {
    cleanup();
    useApp.setState({ runtime: null });
  });

  it("says exactly this before a check, for a local model and for an endpoint", () => {
    expect(checkConfirm(null)).toEqual([
      "The app gives the model three short tasks and tries each with a few settings.",
      "The model gets only tools to read and change files, and only in a temporary folder made for the check. It cannot run commands, and the app runs nothing the model writes. The folder is removed afterwards.",
      "Nothing is asked while it runs: anything that would need your approval is refused.",
      "The settings that work best are saved for this model and used in your chats, unless you chose a setting yourself.",
      "It can take a few minutes. Nothing leaves this computer.",
    ]);
    expect(checkConfirm("models.example.com").at(-1)).toBe(
      "It can take a few minutes. The tasks and the model's replies go to models.example.com.",
    );
  });

  it("says exactly this before a benchmark, and promises no confinement", () => {
    const local = benchConfirm(null);
    expect(local).toEqual([
      "The app gives the model a fixed set of small coding tasks, one at a time, each in a temporary folder that is removed afterwards.",
      "The model writes code, and the app runs it on this computer with your rights: the task's tests, the model's scripts, and the app's own checks of the result.",
      "The app lets the model run only the task's tests and scripts and commands that look at files, and refuses everything else. Nothing is asked while it runs.",
      "The app cannot see inside code the model writes. Such code could read or change files elsewhere on this computer, or go online.",
      "Run the benchmark only with a model you trust.",
      "Tasks that need Python or Node.js are skipped when they are not installed.",
      "It can take a long time. The results stay on this computer.",
    ]);
    expect(benchConfirm("models.example.com").at(-1)).toBe(
      "It can take a long time. The tasks and the model's replies go to models.example.com. The results stay on this computer.",
    );
    for (const line of local) {
      expect(line).not.toMatch(/nowhere else|cannot leave|refused: commands that/);
    }
  });

  it("shows the local wording for the loaded local model", async () => {
    vi.clearAllMocks();
    ipcMock.listModelOptions.mockResolvedValue([]);
    ipcMock.getModelProfile.mockResolvedValue({ available: true, reason: null, label: "m.gguf (cpu)", key: "modelProfile:0123456789abcdef", profile: null });
    useApp.setState({ runtime: { state: "ready", modelPath: "/models/m.gguf", modelName: "m.gguf" } as never });
    await act(async () => {
      render(<ModelCheck />);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Check this model" }));
    });
    const dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain("Nothing leaves this computer.");
    expect(ipcMock.listProviders).not.toHaveBeenCalled();
  });
});

describe("failed commands", () => {
  afterEach(cleanup);

  it("has its own column in a run and in the comparison", () => {
    const a = run("20261112-100000-aaaa", ["passed", "failed", "failed"]);
    const b = run("20261112-110000-bbbb", ["passed", "passed", "failed"]);
    const { unmount } = render(<RunTable run={a} />);
    const table = screen.getByRole("table", { name: "Benchmark results" });
    const headers = [...table.querySelectorAll("th")].map((th) => th.textContent);
    const at = headers.indexOf("Failed commands");
    expect(at).toBeGreaterThan(headers.indexOf("Tool failures"));
    const cell = (row: number) => table.querySelectorAll("tbody tr")[row]!.querySelectorAll("td")[at]!.textContent;
    expect([cell(0), cell(1), cell(2), cell(3)]).toEqual(["0", "2", "2", "4"]);
    unmount();
    render(<CompareTable a={a} b={b} />);
    const compare = screen.getByRole("table", { name: "Benchmark comparison" });
    const compareHeaders = [...compare.querySelectorAll("th")].map((th) => th.textContent);
    expect(compareHeaders).toContain("Failed commands, first");
    expect(compareHeaders).toContain("Failed commands, second");
    const total = [...compare.querySelectorAll("tbody tr")].at(-1)!;
    const totals = [...total.querySelectorAll("td")].map((td) => td.textContent);
    expect(totals[compareHeaders.indexOf("Failed commands, first")]).toBe("4");
    expect(totals[compareHeaders.indexOf("Failed commands, second")]).toBe("2");
  });
});

// A GGUF named with a right-to-left override reads reversed unless the name is escaped, as
// the header's model menu does it.
describe("model names with hidden and right-to-left characters", () => {
  const ODD = "X-\u202Efuug.Q4_K_M.gguf\u200B";
  const SHOWN = "X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B}";
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listModelOptions.mockResolvedValue([]);
    useApp.setState({ runtime: { state: "ready", modelPath: `/models/${ODD}`, modelName: ODD } as never });
  });
  afterEach(() => {
    cleanup();
    useApp.setState({ runtime: null });
  });

  it("shows them as codes in the model list, the confirmation and the saved check", async () => {
    ipcMock.getModelProfile.mockResolvedValue({
      available: true,
      reason: null,
      label: `${ODD} (cpu)`,
      key: "modelProfile:0123456789abcdef",
      profile: profile({ label: `${ODD} (cpu)` }),
    });
    await act(async () => {
      render(<ModelCheck />);
    });
    const select = screen.getByRole("combobox");
    expect(select.textContent).toBe(`${SHOWN} (loaded)`);
    expect(screen.getByText(`${SHOWN} (cpu)`).tagName).toBe("BDI");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Check this model" }));
    });
    const dialog = screen.getByRole("alertdialog");
    expect(dialog.textContent).toContain(`Model: ${SHOWN}`);
    const name = dialog.querySelector('bdi[dir="ltr"]');
    expect(name?.textContent).toBe(SHOWN);
    // Only the option's value (the model's reference, never shown) keeps the name as it is.
    expect(document.body.textContent).not.toMatch(/[\u202E\u200B]/);
  });

  it("shows them as codes in the list of saved benchmark runs", async () => {
    const saved = run("20261112-100000-aaaa", ["passed"]);
    ipcMock.listBenchRuns.mockResolvedValue([
      { id: saved.id, startedAt: saved.startedAt, model: `${ODD} (cpu)`, cancelled: false, totals: saved.totals },
    ] as never);
    await act(async () => {
      render(<Benchmarks />);
    });
    const runs = screen.getByRole("combobox", { name: "Run" });
    fireEvent.pointerDown(runs, { button: 0, ctrlKey: false, pointerType: "mouse" });
    expect(screen.getAllByRole("option").map((o) => o.textContent).join("\n")).toContain(`${SHOWN} (cpu)`);
    fireEvent.keyDown(runs, { key: "Escape" });
    const model = document.getElementById("bench-model")!;
    expect(model.textContent).toBe(`${SHOWN} (loaded)`);
    // Only the option's value (the model's reference, never shown) keeps the name as it is.
    expect(document.body.textContent).not.toMatch(/[\u202E\u200B]/);
  });
});

describe("a run that outlives its Settings page", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listModelOptions.mockResolvedValue([MODEL]);
    ipcMock.listBenchRuns.mockResolvedValue([]);
    ipcMock.getModelProfile.mockResolvedValue({ available: true, reason: null, label: "fake-model", key: "modelProfile:0123456789abcdef", profile: null });
    ipcMock.cancelEval.mockResolvedValue(true);
  });
  afterEach(cleanup);
  const open = (page: React.ReactElement) =>
    act(async () => {
      render(page);
    });
  async function begin(ask: string, start: string) {
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: ask }));
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, CONFIRM_INPUT_DELAY_MS + 50));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: start }));
    });
  }

  it("a benchmark still shows its progress and End, and then its result, when the page is opened again", async () => {
    let tell: (p: EvalProgress) => void = () => undefined;
    const stop = vi.fn();
    ipcMock.onEvalProgress.mockImplementationOnce(async (h) => {
      tell = h;
      return stop;
    });
    let end: (r: BenchRun) => void = () => undefined;
    ipcMock.startBenchmark.mockImplementationOnce(() => new Promise((resolve) => (end = resolve)));
    await open(<Benchmarks />);
    await begin("Run the benchmark", "Start the benchmark");
    cleanup();
    act(() => tell({ kind: "bench", done: 2, total: 11, current: "Fix the parser" }));
    await open(<Benchmarks />);
    expect(screen.getByRole("status").textContent).toBe("Fix the parser (3 of 11)");
    expect(screen.queryByRole("button", { name: "Run the benchmark" })).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "End the benchmark" }));
    });
    expect(ipcMock.cancelEval).toHaveBeenCalledTimes(1);
    // It ends while the page is closed: its result is there when the page is opened, once.
    cleanup();
    await act(async () => end(run("20261112-100000-aaaa", ["passed"])));
    expect(stop).toHaveBeenCalled();
    await open(<Benchmarks />);
    expect(screen.getByRole("table", { name: "Benchmark results" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Run the benchmark" })).toBeTruthy();
    cleanup();
    await open(<Benchmarks />);
    expect(screen.queryByRole("table", { name: "Benchmark results" })).toBeNull();
  });

  it("says when the results of a benchmark could not be saved, and still shows them", async () => {
    const ended = { ...run("20261112-100000-bbbb", ["passed"]), notSaved: true };
    ipcMock.startBenchmark.mockResolvedValueOnce(ended);
    await open(<Benchmarks />);
    await begin("Run the benchmark", "Start the benchmark");
    expect(screen.getByRole("alert").textContent).toContain("These results could not be saved on this computer.");
    expect(screen.getByRole("table", { name: "Benchmark results" })).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    });
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("does not say it any more once those results are gone", async () => {
    ipcMock.startBenchmark.mockResolvedValueOnce({ ...run("20261112-100000-cccc", ["passed"]), notSaved: true });
    await open(<Benchmarks />);
    await begin("Run the benchmark", "Start the benchmark");
    expect(screen.getByRole("alert")).toBeTruthy();
    cleanup();
    await open(<Benchmarks />);
    expect(screen.queryByRole("table", { name: "Benchmark results" })).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("a model check can still be ended, and says why it failed", async () => {
    let fail: (e: unknown) => void = () => undefined;
    ipcMock.startCapabilityCheck.mockImplementationOnce(() => new Promise((_, reject) => (fail = reject)));
    await open(<ModelCheck />);
    await begin("Check this model", "Start the check");
    cleanup();
    await open(<ModelCheck />);
    expect(screen.getByRole("button", { name: "End the check" })).toBeTruthy();
    const reads = ipcMock.getModelProfile.mock.calls.length;
    await act(async () => fail({ code: "eval_stopped", message: "The check was stopped.", nextStep: "", details: "" }));
    expect(screen.getByRole("alert").textContent).toContain("The check was stopped.");
    expect(screen.getByRole("button", { name: "Check this model" })).toBeTruthy();
    // What is saved is read again.
    expect(ipcMock.getModelProfile.mock.calls.length).toBe(reads + 1);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    });
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("the local model while it loads", () => {
  afterEach(() => {
    cleanup();
    act(() => useApp.setState({ runtime: null }));
  });

  it("cannot be checked until it is ready, and can be then", async () => {
    vi.clearAllMocks();
    ipcMock.listModelOptions.mockResolvedValue([]);
    ipcMock.getModelProfile.mockResolvedValue({ available: true, reason: null, label: "m.gguf (cpu)", key: "modelProfile:0123456789abcdef", profile: null });
    const at = (state: string) =>
      act(async () => useApp.setState({ runtime: { state, backend: "cpu", modelPath: "/models/m.gguf", modelName: "m.gguf" } as never }));
    await at("starting");
    await act(async () => {
      render(<ModelCheck />);
    });
    const check = () => screen.getByRole("button", { name: "Check this model" }) as HTMLButtonElement;
    expect(check().disabled).toBe(true);
    expect(ipcMock.getModelProfile).not.toHaveBeenCalled();
    await at("ready");
    expect(ipcMock.getModelProfile).toHaveBeenCalledWith("local:/models/m.gguf");
    expect(check().disabled).toBe(false);
    // One that failed to load is not listed as loaded.
    await at("failed");
    expect(document.body.textContent).not.toContain("(loaded)");
    expect(check().disabled).toBe(true);
  });
});

describe("comparing two runs", () => {
  afterEach(cleanup);

  it("never compares a run with itself", async () => {
    vi.clearAllMocks();
    const a = run("20261112-100000-aaaa", ["passed"]);
    const b = run("20261112-110000-bbbb", ["failed"]);
    ipcMock.listModelOptions.mockResolvedValue([MODEL]);
    ipcMock.listBenchRuns.mockResolvedValue([a, b].map((r) => ({ id: r.id, startedAt: r.startedAt, model: r.model, cancelled: false, totals: r.totals })));
    ipcMock.getBenchRun.mockImplementation(async (id) => (id === a.id ? a : b));
    await act(async () => {
      render(<Benchmarks />);
    });
    const choose = async (field: string, id: string) => {
      fireEvent.pointerDown(screen.getByRole("combobox", { name: field }), { button: 0, ctrlKey: false, pointerType: "mouse" });
      await act(async () => {
        fireEvent.click(document.querySelector(`[role="option"][data-value="${id}"]`)!);
      });
    };
    await choose("Run", a.id);
    await choose("Compare with", b.id);
    expect(screen.getByRole("table", { name: "Benchmark comparison" })).toBeTruthy();
    await choose("Run", b.id);
    expect(screen.queryByRole("table", { name: "Benchmark comparison" })).toBeNull();
    expect(screen.getByRole("table", { name: "Benchmark results" })).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "Compare with" }).getAttribute("data-value")).toBe("__none__");
  });
});
