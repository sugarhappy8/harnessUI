import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useApp } from "../../store/app";
import { useStudio } from "../../store/studio";
import * as ipc from "../../lib/ipc";
import type { ScheduleRun } from "../../lib/types";
import { SCHEDULES } from "../../lib/words";
import { ScheduleSettings } from "./ScheduleSettings";

vi.mock("../../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../../lib/ipc")>("../../lib/ipc");
  return {
    ...actual,
    schedulesList: vi.fn(),
    scheduleRuns: vi.fn(),
    scheduleRunNow: vi.fn(),
    isTauri: vi.fn(() => true),
    onSchedulesChanged: vi.fn(() => Promise.resolve(() => undefined)),
  };
});

describe("ScheduleSettings (FE-H16)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(ipc.schedulesList).mockResolvedValue([
      {
        id: 1,
        name: "Daily summary",
        sourceChatId: 7,
        prompt: "Summarize news",
        modelRef: "local:/m.gguf",
        workingFolder: null,
        rule: { kind: "daily", time: "09:00", weekday: null },
        paused: false,
        lastRunAt: "2026-12-25T09:00",
        createdAt: 1000,
        lastRun: {
          id: 10,
          scheduleId: 1,
          kind: "scheduled",
          chatId: 42,
          state: "done",
          dueAt: "2026-12-25T09:00",
          reason: null,
          unloadedOther: false,
          createdAt: 1000,
        },
        missedRun: null,
      },
    ]);
    vi.mocked(ipc.scheduleRuns).mockResolvedValue([
      {
        id: 11,
        scheduleId: 1,
        kind: "manual",
        dueAt: "2026-12-26T09:00",
        chatId: null,
        state: "started",
        reason: null,
        unloadedOther: false,
        createdAt: 2000,
      },
    ]);
  });

  afterEach(() => {
    cleanup();
  });

  it("renders HH:MM rule time, expands run history with started state, and opens chat", async () => {
    const openChatSpy = vi.spyOn(useApp.getState(), "openChat").mockResolvedValueOnce(undefined);
    const showChatSpy = vi.spyOn(useStudio.getState(), "showChat").mockImplementation(() => undefined);
    const eventListener = vi.fn();
    window.addEventListener("app:open-chat", eventListener);

    try {
      render(<ScheduleSettings />);
      expect(await screen.findByText("Every day at 09:00")).toBeTruthy();

      fireEvent.click(screen.getByRole("button", { name: /Recent runs/i }));
      await waitFor(() => expect(ipc.scheduleRuns).toHaveBeenCalledWith(1, 20));
      expect(await screen.findByText(/2026-12-26 09:00 · Running/)).toBeTruthy();

      const btn = screen.getByRole("button", { name: /Open chat/i });
      fireEvent.click(btn);
      await waitFor(() => expect(openChatSpy).toHaveBeenCalledWith(42));
      await waitFor(() => expect(eventListener).toHaveBeenCalledTimes(1));

      openChatSpy.mockRejectedValueOnce({
        code: "not_found",
        message: "Chat missing",
        nextStep: "",
        details: "",
      });
      fireEvent.click(btn);
      expect(await screen.findByText("Chat missing")).toBeTruthy();
    } finally {
      window.removeEventListener("app:open-chat", eventListener);
      openChatSpy.mockRestore();
      showChatSpy.mockRestore();
    }
  });

  /** Renders the page and returns what the backend's `schedules-changed` event does. */
  async function renderAndListen(): Promise<() => void> {
    render(<ScheduleSettings />);
    await screen.findByText("Every day at 09:00");
    await waitFor(() => expect(ipc.onSchedulesChanged).toHaveBeenCalled());
    return vi.mocked(ipc.onSchedulesChanged).mock.calls[0]![0] as () => void;
  }

  it("keeps the reason Run now failed when the changed list is read again", async () => {
    const changed = await renderAndListen();
    vi.mocked(ipc.scheduleRunNow).mockRejectedValueOnce({
      code: "bad_request",
      message: "The model file for this scheduled task is missing.",
      nextStep: "",
      details: "",
    });
    fireEvent.click(screen.getByRole("button", { name: SCHEDULES.runNow }));
    await screen.findByText("The model file for this scheduled task is missing.");
    await act(async () => changed());
    expect(ipc.schedulesList).toHaveBeenCalledTimes(2);
    expect(screen.getByText("The model file for this scheduled task is missing.")).toBeTruthy();
  });

  it("clears a failure to read the list once it can be read", async () => {
    vi.mocked(ipc.schedulesList).mockRejectedValueOnce({ code: "db", message: "Could not read", nextStep: "", details: "" });
    render(<ScheduleSettings />);
    await screen.findByText("Could not read");
    await waitFor(() => expect(ipc.onSchedulesChanged).toHaveBeenCalled());
    await act(async () => (vi.mocked(ipc.onSchedulesChanged).mock.calls[0]![0] as () => void)());
    expect(screen.queryByText("Could not read")).toBeNull();
  });

  it("reads an open history again when a run changes, and says it is empty only once it knows", async () => {
    let answer: (runs: ScheduleRun[]) => void = () => undefined;
    vi.mocked(ipc.scheduleRuns).mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const changed = await renderAndListen();
    fireEvent.click(screen.getByRole("button", { name: SCHEDULES.historyTitle }));
    expect(screen.queryByText(SCHEDULES.noRuns)).toBeNull();
    await act(async () => answer([]));
    expect(screen.getByText(SCHEDULES.noRuns)).toBeTruthy();

    await act(async () => changed());
    expect(await screen.findByText(/2026-12-26 09:00 · Running/)).toBeTruthy();

    // Closed again: nothing is read for it any more.
    fireEvent.click(screen.getByRole("button", { name: SCHEDULES.historyTitle }));
    await act(async () => changed());
    expect(ipc.scheduleRuns).toHaveBeenCalledTimes(2);
  });

  it("says in words how a run ended and why, on the card and in the history", async () => {
    const run = (id: number, state: ScheduleRun["state"], reason: string | null): ScheduleRun => ({
      id, scheduleId: 1, kind: "scheduled", dueAt: "2026-12-26T09:00", chatId: null, state, reason, unloadedOther: false, createdAt: id,
    });
    const [task] = await ipc.schedulesList();
    vi.mocked(ipc.schedulesList).mockResolvedValue([{ ...task!, lastRun: run(1, "done", "interrupted") }]);
    vi.mocked(ipc.scheduleRuns).mockResolvedValue([
      run(1, "done", "interrupted"),
      run(2, "done", "stopped"),
      run(3, "done", "provider_error"),
      run(4, "done", null),
      run(5, "missed", "closed"),
      run(6, "skipped", "model_missing"),
      run(7, "skipped", "load_failed"),
    ]);
    render(<ScheduleSettings />);
    expect(await screen.findByText("Last run: Interrupted (2026-12-26 09:00)")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: SCHEDULES.historyTitle }));
    await screen.findByText("2026-12-26 09:00 · Interrupted");
    expect(screen.getAllByRole("listitem").slice(1).map((li) => li.textContent?.replace("2026-12-26 09:00 · ", ""))).toEqual([
      "Interrupted",
      "Stopped",
      "Failed",
      "Finished",
      "Missed (harnessUI was closed or the computer was asleep)",
      "Skipped (the model file is missing)",
      "Skipped (it could not start)",
    ]);
  });
});
