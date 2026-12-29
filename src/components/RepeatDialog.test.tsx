import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as ipc from "../lib/ipc";
import type { ScheduleSummary } from "../lib/types";
import { RepeatDialog } from "./RepeatDialog";

vi.mock("../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../lib/ipc")>("../lib/ipc");
  return {
    ...actual,
    scheduleSave: vi.fn(),
  };
});

function sampleSchedule(): ScheduleSummary {
  return {
    id: 5,
    name: "Existing check",
    sourceChatId: 1,
    prompt: "Check repo status",
    modelRef: "local:/m.gguf",
    workingFolder: null,
    rule: { kind: "daily", weekday: null, time: "14:45" },
    paused: false,
    lastRunAt: null,
    createdAt: 1000,
    lastRun: null,
    missedRun: null,
  };
}

describe("RepeatDialog", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("sends rule.time as HH:MM and preserves edits when defaultName changes", async () => {
    vi.mocked(ipc.scheduleSave).mockResolvedValueOnce(sampleSchedule());
    const onOpenChange = vi.fn();
    const { rerender } = render(
      <RepeatDialog
        open
        onOpenChange={onOpenChange}
        sourceChatId={9}
        defaultName="Initial title"
        defaultPrompt="Morning check"
      />,
    );

    const nameInput = screen.getByLabelText("Task name") as HTMLInputElement;
    const timeInput = screen.getByLabelText("Time") as HTMLInputElement;
    fireEvent.change(nameInput, { target: { value: "Custom task" } });
    fireEvent.change(timeInput, { target: { value: "09:30" } });

    // Async title update must not reset the user's edits.
    rerender(
      <RepeatDialog
        open
        onOpenChange={onOpenChange}
        sourceChatId={9}
        defaultName="Renamed title"
        defaultPrompt="Morning check"
      />,
    );
    expect((screen.getByLabelText("Task name") as HTMLInputElement).value).toBe("Custom task");

    fireEvent.click(screen.getByRole("button", { name: "Save schedule" }));
    await waitFor(() =>
      expect(ipc.scheduleSave).toHaveBeenCalledWith({
        id: null,
        sourceChatId: 9,
        name: "Custom task",
        prompt: "Morning check",
        rule: { kind: "daily", weekday: null, time: "09:30" },
      }),
    );
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
  });

  it("loads existing rule.time and blocks closing while save is pending", async () => {
    let resolveSave!: (value: ScheduleSummary) => void;
    vi.mocked(ipc.scheduleSave).mockReturnValueOnce(
      new Promise<ScheduleSummary>((resolve) => {
        resolveSave = resolve;
      }),
    );
    const onOpenChange = vi.fn();
    const existing = sampleSchedule();
    render(<RepeatDialog open onOpenChange={onOpenChange} existing={existing} />);

    expect((screen.getByLabelText("Time") as HTMLInputElement).value).toBe("14:45");

    fireEvent.click(screen.getByRole("button", { name: "Save schedule" }));
    const cancelBtn = screen.getByRole("button", { name: "Cancel" }) as HTMLButtonElement;
    const closeBtn = screen.getByRole("button", { name: "Close" }) as HTMLButtonElement;
    expect(cancelBtn.disabled).toBe(true);
    expect(closeBtn.disabled).toBe(true);
    fireEvent.click(cancelBtn);
    expect(onOpenChange).not.toHaveBeenCalled();

    resolveSave(existing);
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
  });
});
