// [0.4.0 B1 / 0.6.5 B8] The card under a reply that changed files, Redo for 30s, and View changes diff.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ChangedFile, ReplyChanges, UndoReport } from "../lib/types";
import { UNDO } from "../lib/words";

const ipcMock = vi.hoisted(() => ({
  undoReplyChanges: vi.fn<(chatId: number, firstMessageId: number) => Promise<UndoReport>>(),
  redoReplyChanges: vi.fn<(chatId: number, firstMessageId: number) => Promise<UndoReport>>(),
  replyChangeDiff: vi.fn<(chatId: number, firstMessageId: number, path: string) => Promise<string>>(),
  getChat: vi.fn(async () => null),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { useApp } = await import("../store/app");
const { AgainDialog, ReplyChangesRow, _resetRedoDeadlinesForTest } = await import("./ReplyChanges");

const file = (path: string, over: Partial<ChangedFile> = {}): ChangedFile => ({
  path,
  name: path.split("/").pop() ?? path,
  change: "edited",
  copy: true,
  trashed: false,
  undone: false,
  ...over,
});
const changes = (files: ChangedFile[], undone = false): ReplyChanges => ({ files, others: [], undone });

const openChat = vi.fn(async () => undefined);
const showError = vi.fn();

function row(over: { changes?: ReplyChanges; ranCommands?: boolean; busy?: boolean; firstMessageId?: number } = {}) {
  return render(
    <ReplyChangesRow
      chatId={4}
      firstMessageId={over.firstMessageId ?? 12}
      changes={over.changes ?? changes([file("/w/a.txt"), file("/w/b.txt", { change: "created" })])}
      ranCommands={over.ranCommands ?? false}
      busy={over.busy ?? false}
    />,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  _resetRedoDeadlinesForTest();
  useApp.setState({ openChat, showError, activeChatId: 4 } as never);
});
afterEach(() => {
  vi.useRealTimers();
  cleanup();
});

describe("the card under a reply that changed files (B1 + B8)", () => {
  it("B8: shows a card with 2 files changed, the names on one line, and Undo", () => {
    const { container } = row();
    expect(container.querySelector("[data-reply-changes-card]")).toBeTruthy();
    expect(screen.getByText("2 files changed")).toBeTruthy();
    const names = container.querySelector("[data-reply-changes-names]") as HTMLElement;
    expect(names.textContent).toBe("a.txt, b.txt");
    expect(names.className).toContain("truncate");
    expect(names.getAttribute("title")).toBe("/w/a.txt\n/w/b.txt");
    expect(screen.getByRole("button", { name: UNDO.button })).toBeTruthy();
  });

  it("B8: a long list of names is cut short with every path in the tooltip", () => {
    const many = Array.from({ length: 8 }, (_, i) => file(`/w/deep/folder/notes-${i + 1}.md`));
    const { container } = row({ changes: changes(many) });
    const names = container.querySelector("[data-reply-changes-names]") as HTMLElement;
    expect(names.className).toContain("min-w-0");
    expect(names.className).toContain("truncate");
    expect(names.getAttribute("title")).toBe(many.map((f) => f.path).join("\n"));
  });

  it("B8: a reply that only removed folders keeps the plain line", () => {
    const { container } = row({
      changes: {
        files: [],
        others: [{ kind: "folderDeleted", path: "/w/old", to: null }],
        undone: false,
      },
    });
    expect(container.querySelector("[data-reply-changes-card]")).toBeNull();
    expect(screen.getByText(UNDO.othersOnly(1))).toBeTruthy();
    expect(screen.getByText("/w/old")).toBeTruthy();
    expect(screen.queryByRole("button", { name: UNDO.button })).toBeNull();
  });

  it("is disabled while a reply is being written", () => {
    row({ busy: true });
    expect((screen.getByRole("button", { name: UNDO.button }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("B8: a reply undone before the row appeared has no Redo", () => {
    row({ changes: changes([file("/w/a.txt", { undone: true })], true) });
    expect(screen.getByText(UNDO.undoneShort)).toBeTruthy();
    expect(screen.queryByRole("button", { name: UNDO.button })).toBeNull();
    expect(screen.queryByRole("button", { name: UNDO.redo })).toBeNull();
  });

  it("lists each file with what undoing does to it, and the commands line only when commands ran", () => {
    const list = changes([
      file("/w/a.txt"),
      file("/w/b.txt", { change: "created" }),
      file("/w/c.txt", { change: "deleted" }),
      file("/w/d.txt", { copy: false }),
    ]);
    const { unmount } = row({ changes: list });
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    const dialog = screen.getByRole("alertdialog");
    for (const name of ["a.txt", "b.txt", "c.txt", "d.txt"]) expect(dialog.textContent).toContain(name);
    for (const words of [UNDO.edited, UNDO.created, UNDO.deleted, UNDO.noCopy]) {
      expect(dialog.textContent).toContain(words);
    }
    expect(dialog.textContent).not.toContain(UNDO.commands);
    unmount();
    cleanup();
    row({ changes: list, ranCommands: true });
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    expect(screen.getByRole("alertdialog").textContent).toContain(UNDO.commands);
  });

  it("calls nothing on Keep changes", () => {
    row();
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    fireEvent.click(screen.getByRole("button", { name: UNDO.keep }));
    expect(ipcMock.undoReplyChanges).not.toHaveBeenCalled();
  });

  it("undoes once on Undo changes, then reloads the chat and says what was done", async () => {
    ipcMock.undoReplyChanges.mockResolvedValue({
      restored: ["/w/a.txt"],
      removed: ["/w/b.txt"],
      skipped: [],
    });
    row();
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
    });
    await waitFor(() => expect(ipcMock.undoReplyChanges).toHaveBeenCalledTimes(1));
    expect(ipcMock.undoReplyChanges).toHaveBeenCalledWith(4, 12);
    await waitFor(() => expect(openChat).toHaveBeenCalledWith(4));
    expect(screen.getByRole("status").textContent).toBe("Put back 1 file. Moved 1 to the Trash.");
  });

  it("B8: after Undo shows Undone and Redo for 30 seconds", async () => {
    vi.useFakeTimers();
    ipcMock.undoReplyChanges.mockResolvedValue({
      restored: ["/w/a.txt"],
      removed: [],
      skipped: [],
    });
    const baseFiles = [file("/w/a.txt")];
    const { rerender } = render(
      <ReplyChangesRow chatId={4} firstMessageId={12} changes={changes(baseFiles, false)} ranCommands={false} busy={false} />,
    );
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
      await Promise.resolve();
    });

    // Simulate openChat reloading with undone = true.
    rerender(
      <ReplyChangesRow
        chatId={4}
        firstMessageId={12}
        changes={changes([file("/w/a.txt", { undone: true })], true)}
        ranCommands={false}
        busy={false}
      />,
    );
    expect(screen.getByText(UNDO.undoneShort)).toBeTruthy();
    expect(screen.getByRole("button", { name: UNDO.redo })).toBeTruthy();

    // After 30 seconds, Redo disappears.
    await act(async () => {
      vi.advanceTimersByTime(30_001);
    });
    expect(screen.queryByRole("button", { name: UNDO.redo })).toBeNull();
  });

  it("B8: Redo is still offered when the chat is drawn again", async () => {
    vi.useFakeTimers();
    ipcMock.undoReplyChanges.mockResolvedValue({ restored: ["/w/a.txt"], removed: [], skipped: [] });
    const { unmount } = render(
      <ReplyChangesRow chatId={4} firstMessageId={12} changes={changes([file("/w/a.txt")], false)} ranCommands={false} busy={false} />,
    );
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
      await Promise.resolve();
    });
    unmount();

    // Fresh mount (as if chat view remounted) still sees the 30s deadline.
    render(
      <ReplyChangesRow
        chatId={4}
        firstMessageId={12}
        changes={changes([file("/w/a.txt", { undone: true })], true)}
        ranCommands={false}
        busy={false}
      />,
    );
    expect(screen.getByRole("button", { name: UNDO.redo })).toBeTruthy();
  });

  it("offers Redo beside Undo when the Undo left a changed file alone", async () => {
    ipcMock.undoReplyChanges.mockResolvedValue({
      restored: ["/w/a.txt"],
      removed: [],
      skipped: [{ path: "/w/b.txt", why: "changedSince", detail: null }],
    });
    const list = (undone: boolean) => changes([file("/w/a.txt", { undone }), file("/w/b.txt")]);
    const props = { chatId: 4, firstMessageId: 12, ranCommands: false, busy: false };
    const { rerender } = render(<ReplyChangesRow {...props} changes={list(false)} />);
    expect(screen.queryByRole("button", { name: UNDO.redo })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
    });
    rerender(<ReplyChangesRow {...props} changes={list(true)} />);
    expect(screen.getByRole("button", { name: UNDO.redo })).toBeTruthy();
    expect(screen.getByRole("button", { name: UNDO.button })).toBeTruthy();
  });

  it("stays in the chat opened while Undo or Redo worked", async () => {
    let undone!: (r: UndoReport) => void;
    let redone!: (r: UndoReport) => void;
    ipcMock.undoReplyChanges.mockImplementation(() => new Promise((resolve) => (undone = resolve)));
    ipcMock.redoReplyChanges.mockImplementation(() => new Promise((resolve) => (redone = resolve)));
    const report: UndoReport = { restored: ["/w/a.txt"], removed: [], skipped: [] };
    const props = { chatId: 4, firstMessageId: 12, ranCommands: false, busy: false };
    const { rerender } = render(<ReplyChangesRow {...props} changes={changes([file("/w/a.txt")])} />);
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
    useApp.setState({ activeChatId: 5 });
    await act(async () => undone(report));
    expect(openChat).not.toHaveBeenCalled();

    rerender(<ReplyChangesRow {...props} changes={changes([file("/w/a.txt", { undone: true })], true)} />);
    fireEvent.click(screen.getByRole("button", { name: UNDO.redo }));
    await act(async () => redone(report));
    expect(openChat).not.toHaveBeenCalled();
  });

  it("B8: Redo calls redoReplyChanges and shows its report", async () => {
    ipcMock.undoReplyChanges.mockResolvedValue({ restored: ["/w/a.txt"], removed: [], skipped: [] });
    ipcMock.redoReplyChanges.mockResolvedValue({
      restored: ["/w/a.txt"],
      removed: [],
      skipped: [],
    });
    const { rerender } = render(
      <ReplyChangesRow chatId={4} firstMessageId={12} changes={changes([file("/w/a.txt")], false)} ranCommands={false} busy={false} />,
    );
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
    });
    rerender(
      <ReplyChangesRow
        chatId={4}
        firstMessageId={12}
        changes={changes([file("/w/a.txt", { undone: true })], true)}
        ranCommands={false}
        busy={false}
      />,
    );
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.redo }));
    });
    await waitFor(() => expect(ipcMock.redoReplyChanges).toHaveBeenCalledWith(4, 12));
    expect(screen.getByRole("status").textContent).toBe("Put back 1 file.");
  });

  it("B8: a file changed after the undo is named in the line", async () => {
    ipcMock.undoReplyChanges.mockResolvedValue({ restored: ["/w/a.txt"], removed: [], skipped: [] });
    ipcMock.redoReplyChanges.mockResolvedValue({
      restored: [],
      removed: [],
      skipped: [{ path: "/w/a.txt", why: "changedSince", detail: null }],
    });
    const { rerender } = render(
      <ReplyChangesRow chatId={4} firstMessageId={12} changes={changes([file("/w/a.txt")], false)} ranCommands={false} busy={false} />,
    );
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
    });
    rerender(
      <ReplyChangesRow
        chatId={4}
        firstMessageId={12}
        changes={changes([file("/w/a.txt", { undone: true })], true)}
        ranCommands={false}
        busy={false}
      />,
    );
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.redo }));
    });
    const status = await screen.findByRole("status");
    expect(status.textContent).toContain("a.txt");
    expect(status.textContent).toContain(UNDO.changedSinceUndo);
  });

  it("B8: View changes shows the diff read-only", async () => {
    ipcMock.replyChangeDiff.mockImplementation(async (_chat, _msg, path) => {
      if (path.endsWith("a.txt")) return "--- a.txt\n+++ a.txt\n-old\n+new\n";
      throw { code: "diff_not_text", message: "not text", nextStep: "", details: "" };
    });
    row();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.viewChanges }));
    });
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(dialog.querySelector("pre")?.textContent).toContain("+new"));
    expect(dialog.textContent).toContain(UNDO.notText);
    expect(ipcMock.replyChangeDiff).toHaveBeenCalledWith(4, 12, "/w/a.txt");
    expect(ipcMock.replyChangeDiff).toHaveBeenCalledWith(4, 12, "/w/b.txt");
  });

  it("shows an error from the app instead of failing silently", async () => {
    const err = { code: "x", message: "No.", nextStep: "", details: "" };
    ipcMock.undoReplyChanges.mockRejectedValue(err);
    row();
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: UNDO.confirm }));
    });
    await waitFor(() => expect(showError).toHaveBeenCalledTimes(1));
    expect(openChat).not.toHaveBeenCalled();
  });
});

// [0.5.0 E1.1] A question with a list of files in it (Undo file changes, and the one before
// Regenerate or Edit and resend runs over changed files).
describe("the question with a list, in a window shorter than it", () => {
  const classes = (el: Element) => el.className.split(/\s+/);
  const many = Array.from({ length: 12 }, (_, i) => file(`/w/docs/notes-${i + 1}.md`));

  function checkBox(dialog: HTMLElement) {
    expect(classes(dialog)).toEqual(expect.arrayContaining(["flex", "flex-col", "max-h-[calc(100vh-2rem)]"]));
    const buttons = within(dialog).getAllByRole("button").at(-1)!.parentElement!;
    expect(classes(buttons)).toContain("shrink-0");
    const title = dialog.querySelector("h2")!;
    expect(classes(title)).toContain("shrink-0");
    const between = dialog.querySelector("[data-changes-list]")!.parentElement!;
    expect(classes(between)).toEqual(expect.arrayContaining(["min-h-0", "overflow-y-auto"]));
    const list = dialog.querySelector("[data-changes-list]")!;
    expect(classes(list)).toEqual(expect.arrayContaining(["max-h-60", "overflow-auto"]));
    expect(classes(list)).not.toContain("shrink-0");
  }

  it("keeps Undo changes inside the window: the box is window-sized and the list shrinks", () => {
    row({ changes: changes(many) });
    fireEvent.click(screen.getByRole("button", { name: UNDO.button }));
    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getAllByRole("listitem").length).toBeGreaterThanOrEqual(12);
    checkBox(dialog);
  });

  it("does the same for the question before Regenerate or Edit runs over changed files", () => {
    render(<AgainDialog kind="regenerate" files={many} others={[]} commands={1} onAnswer={() => undefined} />);
    checkBox(screen.getByRole("alertdialog"));
  });
});
