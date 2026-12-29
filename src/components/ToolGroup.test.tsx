import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("../lib/ipc", () => ({
  isTauri: () => false,
  toolOutputForCall: vi.fn(async () => null),
  getToolOutput: vi.fn(),
  minimizeMainWindow: vi.fn(async () => undefined),
}));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn(async () => undefined) }));

const { ToolGroup, resetToolGroupChoices } = await import("./ToolGroup");
type View = import("./ToolCallCard").ToolCallView;

function view(id: string, over: Partial<View> = {}): View {
  return {
    callId: id,
    name: "read_file",
    arguments: { path: `${id}.ts` },
    recovered: false,
    status: "ok",
    text: "ok",
    ...over,
  };
}

describe("ToolGroup (0.6.5 B7)", () => {
  afterEach(() => {
    cleanup();
    resetToolGroupChoices();
  });

  it("says Using 3 tools… while one runs and is open", () => {
    const calls = [
      view("c1", { status: "ok" }),
      view("c2", { name: "search_files", arguments: { query: "foo" }, status: "ok" }),
      view("c3", { name: "run_command", arguments: { command: "npm test" }, status: "running" }),
    ];
    render(<ToolGroup calls={calls} running waitingIds={new Set()} />);
    const toggle = screen.getByRole("button", { name: "Using 3 tools…" });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    // All three inner cards show while open.
    expect(screen.getByText("Read a file")).toBeTruthy();
    expect(screen.getByText("Search in files")).toBeTruthy();
    expect(screen.getByText("Run a command")).toBeTruthy();
  });

  it("folds when the turn ends and says Used 3 tools · 1 failed", () => {
    const runningCalls = [
      view("c1", { status: "ok" }),
      view("c2", { status: "error", text: "boom" }),
      view("c3", { status: "running" }),
    ];
    const { rerender } = render(<ToolGroup calls={runningCalls} running waitingIds={new Set()} />);
    expect(screen.getByRole("button", { name: /Using 3 tools…/ }).getAttribute("aria-expanded")).toBe("true");

    const doneCalls = [
      view("c1", { status: "ok" }),
      view("c2", { status: "error", text: "boom" }),
      view("c3", { status: "ok" }),
    ];
    rerender(<ToolGroup calls={doneCalls} running={false} waitingIds={new Set()} />);
    const toggle = screen.getByRole("button", { name: "Used 3 tools, 1 failed" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(toggle.textContent).toContain("Used 3 tools");
    expect(toggle.textContent).toContain("1 failed");
    expect(screen.queryByText("Read a file")).toBeNull();
  });

  it("keeps the person's open or closed choice when the turn ends", () => {
    const calls = [
      view("c1", { status: "ok" }),
      view("c2", { status: "running" }),
    ];
    const { rerender } = render(<ToolGroup calls={calls} running waitingIds={new Set()} />);
    // Close while running: stays closed even while still running.
    fireEvent.click(screen.getByRole("button", { name: "Using 2 tools…" }));
    expect(screen.getByRole("button", { name: "Using 2 tools…" }).getAttribute("aria-expanded")).toBe("false");
    // Open explicitly before the turn ends: stays open after the turn finishes.
    fireEvent.click(screen.getByRole("button", { name: "Using 2 tools…" }));
    expect(screen.getByRole("button", { name: "Using 2 tools…" }).getAttribute("aria-expanded")).toBe("true");

    const doneCalls = [view("c1", { status: "ok" }), view("c2", { status: "ok" })];
    rerender(<ToolGroup calls={doneCalls} running={false} waitingIds={new Set()} />);
    expect(screen.getByRole("button", { name: "Used 2 tools" }).getAttribute("aria-expanded")).toBe("true");
  });

  it("is a button with aria-expanded named with its counts", () => {
    const calls = [
      view("c1", { status: "ok" }),
      view("c2", { status: "error", text: "failed" }),
      view("c3", { status: "running" }),
    ];
    render(<ToolGroup calls={calls} running waitingIds={new Set(["c3"])} />);
    const toggle = screen.getByRole("button", {
      name: "Using 3 tools…, 1 failed, 1 waiting for you",
    });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    // Failed count is danger, waiting count is warning.
    expect(screen.getByText(/1 failed/).className).toContain("text-danger");
    expect(screen.getByText(/1 waiting for you/).className).toContain("text-warning");
  });

  it("draws its tick when the last tool ends well, and has none when one failed", () => {
    const group = (last: Partial<View>, running: boolean) => (
      <ToolGroup calls={[view("c1"), view("c2", last)]} running={running} waitingIds={new Set()} />
    );
    const tick = () => screen.getByRole("button", { name: /2 tools/ }).querySelector('[data-mark="done"]');
    const { rerender } = render(group({ status: "running" }, true));
    expect(tick()).toBeNull();
    rerender(group({}, false));
    expect(tick()!.classList.contains("mark-draw")).toBe(true);
    rerender(group({ status: "error", text: "boom" }, false));
    expect(tick()).toBeNull();
  });
});
