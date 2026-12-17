import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

const ipcMock = vi.hoisted(() => ({
  getSetting: vi.fn<(key: string) => Promise<unknown>>(),
  setSetting: vi.fn<(key: string, value: unknown) => Promise<void>>(),
}));
vi.mock("../../lib/ipc", () => ipcMock);
vi.mock("../../store/app", () => ({
  toErrorInfo: (e: unknown) => ({ code: "bad_request", message: String(e), nextStep: "", details: null }),
}));

const { Notifications } = await import("./Notifications");

async function show() {
  await act(async () => {
    render(<Notifications />);
  });
}

function box(): HTMLElement {
  return screen.getByRole("switch", { name: /Tell me when something finishes/ });
}

describe("Notifications", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.getSetting.mockResolvedValue(null);
    ipcMock.setSetting.mockResolvedValue(undefined);
  });
  afterEach(cleanup);

  it("is_on_when_nothing_is_saved", async () => {
    await show();
    expect(box().getAttribute("aria-checked")).toBe("true");
    expect(ipcMock.getSetting).toHaveBeenCalledWith("notifications");
  });

  it("is_off_when_saved_false", async () => {
    ipcMock.getSetting.mockResolvedValue(false);
    await show();
    expect(box().getAttribute("aria-checked")).toBe("false");
  });

  it("turning_it_off_saves_false", async () => {
    await show();
    await act(async () => {
      fireEvent.click(box());
    });
    expect(ipcMock.setSetting).toHaveBeenCalledWith("notifications", false);
    expect(box().getAttribute("aria-checked")).toBe("false");
  });

  it("a_failed_save_puts_the_box_back_and_shows_the_error", async () => {
    ipcMock.setSetting.mockRejectedValue(new Error("The settings could not be saved."));
    await show();
    await act(async () => {
      fireEvent.click(box());
    });
    expect(box().getAttribute("aria-checked")).toBe("true");
    expect(screen.getByText(/The settings could not be saved\./)).toBeTruthy();
  });

  it("a_failed_read_shows_the_error", async () => {
    ipcMock.getSetting.mockRejectedValue(new Error("The settings could not be read."));
    await show();
    expect(screen.getByText(/The settings could not be read\./)).toBeTruthy();
  });
});
