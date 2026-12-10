// [0.4.0 B1] The row under a reply that changed files, and the list its question shows.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ChangedFile, ReplyChanges, UndoReport } from "../lib/types";
import { UNDO } from "../lib/words";

const ipcMock = vi.hoisted(() => ({
  undoReplyChanges: vi.fn<(chatId: number, firstMessageId: number) => Promise<UndoReport>>(),
  getChat: vi.fn(async () => null),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { useApp } = await import("../store/app");
const { AgainDialog, ReplyChangesRow } = await import("./ReplyChanges");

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

function row(over: { changes?: ReplyChanges; ranCommands?: boolean; busy?: boolean } = {}) {
  return render(
    <ReplyChangesRow
      chatId={4}
      firstMessageId={12}
      changes={over.changes ?? changes([file("/w/a.txt"), file("/w/b.txt", { change: "created" })])}
      ranCommands={over.ranCommands ?? false}
      busy={over.busy ?? false}
    />,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useApp.setState({ openChat, showError } as never);
});
afterEach(cleanup);

describe("the row under a reply that changed files", () => {
  it("says how many files and offers Undo file changes", () => {
    row();
    expect(screen.getByText("This reply changed 2 files")).toBeTruthy();
    expect(screen.getByRole("button", { name: UNDO.button })).toBeTruthy();
  });

  it("shows folder deletes and moves with no Undo button when no file changed", () => {
    row({
      changes: {
        files: [],
        others: [{ kind: "folderDeleted", path: "/w/old", to: null }],
        undone: false,
      },
    });
    expect(screen.getByText(UNDO.othersOnly(1))).toBeTruthy();
    expect(screen.getByText("/w/old")).toBeTruthy();
    expect(screen.queryByRole("button", { name: UNDO.button })).toBeNull();
  });

  it("is disabled while a reply is being written", () => {
    row({ busy: true });
    expect((screen.getByRole("button", { name: UNDO.button }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("only says the changes are undone when they are", () => {
    row({ changes: changes([file("/w/a.txt", { undone: true })], true) });
    expect(screen.getByText(UNDO.undone)).toBeTruthy();
    expect(screen.queryByRole("button", { name: UNDO.button })).toBeNull();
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
// Regenerate or Edit and resend runs over changed files). The list had a cap of its own (15rem)
// but the box did not: at 150% in the smallest window (320 px high) ten files made it 420 px, and
// Undo changes was below the window's edge. The box is as tall as the window leaves it, a column:
// the title and the two buttons keep their height and what is between them (the words and the
// list) gives way, so the list is what scrolls.
describe("the question with a list, in a window shorter than it", () => {
  const classes = (el: Element) => el.className.split(/\s+/);
  const many = Array.from({ length: 12 }, (_, i) => file(`/w/docs/notes-${i + 1}.md`));

  function checkBox(dialog: HTMLElement) {
    expect(classes(dialog)).toEqual(expect.arrayContaining(["flex", "flex-col", "max-h-[calc(100vh-2rem)]"]));
    const buttons = within(dialog).getAllByRole("button").at(-1)!.parentElement!;
    expect(classes(buttons)).toContain("shrink-0");
    const title = dialog.querySelector("h2")!;
    expect(classes(title)).toContain("shrink-0");
    // What is between them is a column that may be shorter than its words, with a floor of nothing.
    const between = dialog.querySelector("[data-changes-list]")!.parentElement!;
    expect(classes(between)).toEqual(expect.arrayContaining(["min-h-0", "overflow-y-auto"]));
    // The list keeps its own cap where the window is tall, and may shrink under it.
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
