import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EXPORT_WORDS } from "../lib/words";
import { useApp } from "../store/app";
import { ExportChatDialog } from "./ExportChatDialog";

const saveMock = vi.fn();
const openMock = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: (...args: unknown[]) => saveMock(...args),
  open: (...args: unknown[]) => openMock(...args),
}));

const exportChatMock = vi.fn();
const exportChatHtmlMock = vi.fn();
const openExportInBrowserMock = vi.fn();
vi.mock("../lib/ipc", async (actual) => {
  const real = await actual<typeof import("../lib/ipc")>();
  return {
    ...real,
    exportChat: (...args: unknown[]) => exportChatMock(...args),
    exportChatHtml: (...args: unknown[]) => exportChatHtmlMock(...args),
    openExportInBrowser: (...args: unknown[]) => openExportInBrowserMock(...args),
  };
});

const printHtmlMock = vi.fn();
vi.mock("../lib/printPage", () => ({
  printHtml: (...args: unknown[]) => printHtmlMock(...args),
}));

const originalPlatform = Object.getOwnPropertyDescriptor(Navigator.prototype, "platform");

function setPlatform(value: string) {
  Object.defineProperty(Navigator.prototype, "platform", {
    configurable: true,
    get: () => value,
  });
}

describe("[0.5.0 C2.2] ExportChatDialog", () => {
  beforeEach(() => {
    saveMock.mockReset();
    openMock.mockReset();
    exportChatMock.mockReset();
    exportChatHtmlMock.mockReset();
    openExportInBrowserMock.mockReset();
    printHtmlMock.mockReset();
    setPlatform("Win32");
  });

  afterEach(() => {
    cleanup();
    if (originalPlatform) {
      Object.defineProperty(Navigator.prototype, "platform", originalPlatform);
    }
  });

  it("offers the three formats and the three choices with their defaults", () => {
    render(
      <ExportChatDialog
        mode="single"
        open
        onOpenChange={() => {}}
        chatId={1}
        chatTitle="Trip plans"
      />,
    );
    expect(screen.getByRole("heading", { name: EXPORT_WORDS.title })).toBeTruthy();
    expect(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.markdown) }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.webPage) }).getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.pdf) }).getAttribute("aria-checked")).toBe("false");

    const att = screen.getByRole("checkbox", { name: EXPORT_WORDS.attachments });
    expect(att.tagName).not.toBe("INPUT");
    expect(att.getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("checkbox", { name: EXPORT_WORDS.reasoning }).getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("checkbox", { name: new RegExp(EXPORT_WORDS.tools) }).getAttribute("aria-checked")).toBe("false");
  });

  it("saves Markdown with the chat title as the file name", async () => {
    saveMock.mockResolvedValue("/home/me/Documents/Trip plans.md");
    exportChatMock.mockResolvedValue("/home/me/Documents/Trip plans.md");

    render(
      <ExportChatDialog
        mode="single"
        open
        onOpenChange={() => {}}
        chatId={7}
        chatTitle="Trip plans"
      />,
    );

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export }));
    });

    expect(saveMock).toHaveBeenCalledWith({
      defaultPath: "Trip plans.md",
      filters: [{ name: EXPORT_WORDS.markdown, extensions: ["md"] }],
    });
    expect(exportChatMock).toHaveBeenCalledWith(
      7,
      "markdown",
      { attachments: true, reasoning: false, tools: false },
      expect.objectContaining({
        you: EXPORT_WORDS.file.you,
        assistant: EXPORT_WORDS.file.assistant,
        untitled: EXPORT_WORDS.file.untitled,
      }),
      "/home/me/Documents/Trip plans.md",
    );
    expect((await screen.findByRole("status")).textContent).toContain(
      EXPORT_WORDS.saved("/home/me/Documents/Trip plans.md"),
    );
    expect(screen.getByText(EXPORT_WORDS.close)).toBeTruthy();
  });

  it("prints the web page for PDF", async () => {
    const onOpenChange = vi.fn();
    exportChatHtmlMock.mockResolvedValue("<!doctype html><html><body>page</body></html>");
    printHtmlMock.mockResolvedValue("printed");

    render(
      <ExportChatDialog
        mode="single"
        open
        onOpenChange={onOpenChange}
        chatId={5}
        chatTitle="Trip plans"
      />,
    );

    fireEvent.click(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.pdf) }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export }));
    });

    await waitFor(() => {
      expect(exportChatHtmlMock).toHaveBeenCalledWith(
        5,
        { attachments: true, reasoning: false, tools: false },
        expect.objectContaining({ you: EXPORT_WORDS.file.you }),
      );
      expect(printHtmlMock).toHaveBeenCalledWith("<!doctype html><html><body>page</body></html>");
      expect(onOpenChange).toHaveBeenCalledWith(false);
    });
    expect(openExportInBrowserMock).not.toHaveBeenCalled();
  });

  it("opens the browser when printing is not supported", async () => {
    exportChatHtmlMock.mockResolvedValue("<!doctype html><html><body>page</body></html>");
    printHtmlMock.mockResolvedValue("unsupported");
    openExportInBrowserMock.mockResolvedValue(undefined);

    render(
      <ExportChatDialog
        mode="single"
        open
        onOpenChange={() => {}}
        chatId={5}
        chatTitle="Trip plans"
      />,
    );

    fireEvent.click(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.pdf) }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export }));
    });

    expect((await screen.findByRole("status")).textContent).toContain(EXPORT_WORDS.browserOpened);
    expect(openExportInBrowserMock).toHaveBeenCalledOnce();
  });

  it("opens the browser at once on the Mac", async () => {
    setPlatform("MacIntel");
    openExportInBrowserMock.mockResolvedValue(undefined);

    render(
      <ExportChatDialog
        mode="single"
        open
        onOpenChange={() => {}}
        chatId={5}
        chatTitle="Trip plans"
      />,
    );

    fireEvent.click(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.pdf) }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export }));
    });

    expect((await screen.findByRole("status")).textContent).toContain(EXPORT_WORDS.browserOpened);
    expect(printHtmlMock).not.toHaveBeenCalled();
    expect(exportChatHtmlMock).not.toHaveBeenCalled();
    expect(openExportInBrowserMock).toHaveBeenCalledOnce();
  });

  it("offers Markdown and Web page only when exporting all chats", () => {
    render(
      <ExportChatDialog
        mode="all"
        open
        onOpenChange={() => {}}
        onStartAll={() => {}}
      />,
    );
    expect(screen.getByRole("heading", { name: EXPORT_WORDS.titleAll })).toBeTruthy();
    expect(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.markdown) }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("radio", { name: new RegExp(EXPORT_WORDS.webPage) }).getAttribute("aria-checked")).toBe("false");
    expect(screen.queryByRole("radio", { name: new RegExp(EXPORT_WORDS.pdf) })).toBeNull();
    expect(screen.getByRole("button", { name: EXPORT_WORDS.chooseFolder })).toBeTruthy();
  });

  it("changes nothing when the save dialog is cancelled", async () => {
    saveMock.mockResolvedValue(null);

    render(
      <ExportChatDialog
        mode="single"
        open
        onOpenChange={() => {}}
        chatId={7}
        chatTitle="Trip plans"
      />,
    );

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export }));
    });

    expect(exportChatMock).not.toHaveBeenCalled();
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByRole("button", { name: EXPORT_WORDS.cancel })).toBeTruthy();
    expect(screen.getByRole("button", { name: EXPORT_WORDS.export })).toBeTruthy();
  });

  it("shows an error from the export in the dialog", async () => {
    const onOpenChange = vi.fn();
    saveMock.mockResolvedValue("/home/me/Documents/Trip plans.md");
    exportChatMock.mockRejectedValue({
      code: "export_failed",
      message: "A file attached to this chat could not be read: photo.png.",
      nextStep: "Turn off Include attached files and artifacts, then export again.",
    });

    render(
      <ExportChatDialog
        mode="single"
        open
        onOpenChange={onOpenChange}
        chatId={7}
        chatTitle="Trip plans"
      />,
    );

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export }));
    });

    expect(
      await screen.findByText("A file attached to this chat could not be read: photo.png."),
    ).toBeTruthy();
    expect(
      screen.getByText("Turn off Include attached files and artifacts, then export again."),
    ).toBeTruthy();
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
  });

  it("a double click opens one save dialog", async () => {
    saveMock.mockReturnValue(new Promise(() => undefined));
    render(<ExportChatDialog mode="single" open onOpenChange={() => {}} chatId={1} chatTitle="T" />);
    const button = screen.getByRole("button", { name: EXPORT_WORDS.export }) as HTMLButtonElement;
    act(() => {
      button.click();
      button.click();
    });
    expect(saveMock).toHaveBeenCalledTimes(1);
    expect(button.disabled).toBe(true);
  });

  it("an export that ends after the dialog was closed says nothing in the dialog opened next", async () => {
    let choose: (path: string) => void = () => undefined;
    saveMock.mockReturnValueOnce(new Promise((resolve) => (choose = resolve)));
    const why = { code: "io", message: "The disk is full.", nextStep: "", details: "" };
    exportChatMock.mockRejectedValue(why);
    const ui = (open: boolean) => (
      <ExportChatDialog mode="single" open={open} onOpenChange={() => {}} chatId={1} chatTitle="T" />
    );
    const view = render(ui(true));
    fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export }));
    view.rerender(ui(false));
    view.rerender(ui(true));
    await act(async () => choose("/x/T.md"));
    // The save the person confirmed is still made; why it failed is the app's to say.
    expect(exportChatMock).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("The disk is full.")).toBeNull();
    expect(useApp.getState().error).toMatchObject(why);
    useApp.setState({ error: null });
    // The dialog shown now works on its own.
    saveMock.mockResolvedValue(null);
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: EXPORT_WORDS.export })));
    expect(saveMock).toHaveBeenCalledTimes(2);
  });
});
