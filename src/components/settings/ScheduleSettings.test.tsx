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
        prompt: "Summarize news",
        modelRef: "local:/m.gguf",
        rule: { kind: "daily", hour: 9, minute: 0, weekday: null },
        paused: false,
        nextRunAt: Date.now() + 60_000,
        lastRun: {
          id: 10,
          scheduleId: 1,
          chatId: 42,
          state: "done",
          dueAt: "2026-12-25T09:00",
          startedAt: "2026-12-25T09:00",
          finishedAt: "2026-12-25T09:01",
          error: null,
        },
      } as never,
    ]);
  });

  afterEach(() => {
    cleanup();
  });

  it("dispatches app:open-chat when Open chat succeeds and displays ErrorBanner on failure", async () => {
    const openChatSpy = vi.spyOn(useApp.getState(), "openChat").mockResolvedValueOnce(undefined);
    const showChatSpy = vi.spyOn(useStudio.getState(), "showChat").mockImplementation(() => undefined);
    const eventListener = vi.fn();
    window.addEventListener("app:open-chat", eventListener);

    try {
      render(<ScheduleSettings />);
      const btn = await screen.findByRole("button", { name: /Open chat/i });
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
