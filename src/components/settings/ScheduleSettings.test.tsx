import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useApp } from "../../store/app";
import { useStudio } from "../../store/studio";
import * as ipc from "../../lib/ipc";
import { ScheduleSettings } from "./ScheduleSettings";

vi.mock("../../lib/ipc", async () => {
  const actual = await vi.importActual<typeof import("../../lib/ipc")>("../../lib/ipc");
  return {
    ...actual,
    schedulesList: vi.fn(),
    scheduleRuns: vi.fn(),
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
});
