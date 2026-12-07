import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ToolCallView } from "./ToolCallCard";

const ipc = vi.hoisted(() => ({
  killCommand: vi.fn<(chatId: number, callId: string) => Promise<boolean>>(async () => true),
  getToolOutput: vi.fn(),
  toolOutputForCall: vi.fn(async () => null),
  isTauri: () => false,
  minimizeMainWindow: vi.fn(),
}));
vi.mock("../lib/ipc", () => ipc);
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ writeText: vi.fn() }));

const { ToolCallCard } = await import("./ToolCallCard");
const { useApp } = await import("../store/app");

function call(over: Partial<ToolCallView>): ToolCallView {
  return {
    callId: "c9",
    name: "run_command",
    arguments: { command: "ping -n 60 127.0.0.1" },
    recovered: false,
    status: "running",
    text: "",
    ...over,
  };
}

describe("the button that ends one command", () => {
  beforeEach(() => {
    ipc.killCommand.mockReset();
    ipc.killCommand.mockResolvedValue(true);
    useApp.setState({ activeChatId: 5 });
  });
  afterEach(() => {
    cleanup();
    useApp.setState({ activeChatId: null });
  });

  it("shows the button only while a command runs", () => {
    render(<ToolCallCard call={call({ status: "running" })} />);
    expect(screen.getByRole("button", { name: "Stop this command" })).toBeTruthy();
    cleanup();
    for (const status of ["waiting", "ok", "error", "denied"]) {
      render(<ToolCallCard call={call({ status, text: "Exit code 0" })} />);
      expect(screen.queryByRole("button", { name: "Stop this command" }), status).toBeNull();
      cleanup();
    }
    render(<ToolCallCard call={call({ name: "read_file", arguments: { path: "/a" } })} />);
    expect(screen.queryByRole("button", { name: "Stop this command" })).toBeNull();
  });

  it("asks the app to end that one call", async () => {
    ipc.killCommand.mockReturnValue(new Promise(() => undefined));
    render(<ToolCallCard call={call({})} />);
    fireEvent.click(screen.getByRole("button", { name: "Stop this command" }));
    expect(ipc.killCommand).toHaveBeenCalledWith(5, "c9");
    const button = await screen.findByRole("button", { name: "Stopping…" });
    expect((button as HTMLButtonElement).disabled).toBe(true);
  });

  it("is available again when nothing was running to end", async () => {
    ipc.killCommand.mockResolvedValue(false);
    render(<ToolCallCard call={call({})} />);
    fireEvent.click(screen.getByRole("button", { name: "Stop this command" }));
    await waitFor(() => {
      const button = screen.getByRole("button", { name: "Stop this command" }) as HTMLButtonElement;
      expect(button.disabled).toBe(false);
    });
  });

  it("is available again when the app cannot be reached", async () => {
    ipc.killCommand.mockRejectedValue(new Error("no"));
    render(<ToolCallCard call={call({})} />);
    fireEvent.click(screen.getByRole("button", { name: "Stop this command" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Stop this command" })).toBeTruthy());
  });

  it("reads Stopped by you for an ended command, not Failed", () => {
    render(<ToolCallCard call={call({ status: "error", text: "Stopped by the user\nSome output" })} />);
    expect(screen.getByText("Stopped by you")).toBeTruthy();
    expect(screen.queryByText("Failed")).toBeNull();
    // No red reason line under a closed card that was stopped, only the header says so.
    expect(screen.queryByText(/Stopped by the user/)).toBeNull();
  });

  it("still reads Failed for a command that failed, and Cancelled for a Stop", () => {
    render(<ToolCallCard call={call({ status: "error", text: "Exit code 1\nboom" })} />);
    expect(screen.getByText("Failed")).toBeTruthy();
    cleanup();
    render(<ToolCallCard call={call({ status: "cancelled", text: "" })} />);
    expect(screen.getByText("Cancelled")).toBeTruthy();
  });

  it("reads Stopped by you for a command run through call_tool too", () => {
    const wrapped = call({
      name: "call_tool",
      arguments: { name: "run_command", arguments: { command: "ping -n 60 127.0.0.1" } },
      status: "error",
      text: "Stopped by the user\nSome output",
    });
    render(<ToolCallCard call={wrapped} />);
    expect(screen.getByText("Stopped by you")).toBeTruthy();
    expect(screen.queryByText("Failed")).toBeNull();
    expect(screen.queryByText(/Stopped by the user/)).toBeNull();
  });

  it("does not read another tool's result as a stopped command", () => {
    render(<ToolCallCard call={call({ name: "fetch", status: "error", text: "Stopped by the user" })} />);
    expect(screen.getByText("Failed")).toBeTruthy();
  });
});
