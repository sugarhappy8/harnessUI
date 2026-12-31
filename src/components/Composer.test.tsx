import { useEffect, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Popover } from "radix-ui";
import { render } from "../lib/testing/renderWithUi";
import { COMPOSE_IMAGES_EVENT } from "../lib/composeImages";
import type { McpResourceInfo, MentionCheck, MentionHit, MentionInput, MentionSearch } from "../lib/types";
import { RUN } from "./studio/fixtures/models";

const ipcMock = vi.hoisted(() => ({
  searchMentions: vi.fn<(chatId: number | null, query: string, limit?: number) => Promise<MentionSearch>>(),
  resolveMentions: vi.fn<(chatId: number, mentions: MentionInput[]) => Promise<MentionCheck[]>>(),
  listSkills: vi.fn(async () => ({ skills: [], folder: "", warnings: [] })),
  listChatTools: vi.fn(async () => []),
  listPromptTools: vi.fn(async () => []),
  listSavedPrompts: vi.fn(async () => []),
  listMcpPrompts: vi.fn(async () => []),
  listMcpResources: vi.fn<(query?: string) => Promise<McpResourceInfo[]>>(async () => []),
  previewMcpPrompt: vi.fn(),
  previewMcpResource: vi.fn(),
  startChatWithPrompt: vi.fn(),
  listModelOptions: vi.fn(async () => []),
  approveFolder: vi.fn(async () => null),
}));
vi.mock("../lib/ipc", () => ipcMock);
vi.mock("./AllowAllButton", () => ({ ApprovalHint: () => null }));
// Studio's backend, for its *Send to chat*.
vi.mock("./studio/api");

const { Composer } = await import("./Composer");
const { SystemPromptDialog } = await import("./SystemPromptDialog");
const { PERSONA_WORDS } = await import("../lib/words");
const studioApi = await import("./studio/api");
const { useStudio } = await import("../store/studio");
const { useApp } = await import("../store/app");
const { useDrafts, editDraft } = await import("../store/drafts");
const { startPersona } = await import("../store/startPersona");
const INITIAL_STUDIO = useStudio.getState();
const INITIAL_APP = useApp.getState();
const { mentionQueryAt, tokenIndex, removeToken, insertMention, chipsInText } = await import("./MentionPicker");

const ADD: MentionHit = { kind: "function", label: "calc.py#add", path: "/w/calc.py", symbol: "add", line: 4, endLine: 5 };
const NOTES: MentionHit = { kind: "file", label: "notes.txt", path: "/w/notes.txt" };

const ok = (label: string): MentionCheck => ({
  label,
  kind: "file",
  startLine: 1,
  endLine: 2,
  totalLines: 2,
  truncated: false,
});

// What is written in the box is kept for its chat while the app runs: each test starts with
// nothing written anywhere.
afterEach(() => useDrafts.setState({ byChat: {} }));

/** `onSend` answers whether the app took the message: yes, unless a test says otherwise. */
function setup(chatId: number | null = 3) {
  const onSend = vi.fn().mockResolvedValue(true);
  render(<Composer busy={false} disabledReason={null} chatId={chatId} onSend={onSend} onStop={() => undefined} />);
  const box = screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
  return { onSend, box };
}

/** Types `value` with the caret at its end. */
function type(box: HTMLTextAreaElement, value: string) {
  fireEvent.change(box, { target: { value } });
  box.setSelectionRange(value.length, value.length);
}

describe("Composer mentions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.searchMentions.mockImplementation(async (_chat, query) => ({
      hits: [ADD, NOTES].filter((h) => h.label.includes(query)),
      indexing: false,
      files: 2,
      folders: 1,
    }));
    ipcMock.resolveMentions.mockImplementation(async (_chat, mentions) => mentions.map((m) => ok(m.path)));
  });
  afterEach(cleanup);

  it("typing @ opens a listbox above the box with the matches, as a combobox", async () => {
    const { box } = setup();
    type(box, "explain @ad");
    const list = await screen.findByRole("listbox", { name: "Files and definitions" });
    const options = within(list).getAllByRole("option");
    expect(options).toHaveLength(1);
    expect(options[0]?.textContent).toContain("add");
    expect(options[0]?.textContent).toContain("calc.py:4");
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");
    expect(box.getAttribute("aria-expanded")).toBe("true");
    expect(box.getAttribute("aria-controls")).toBe(list.id);
    expect(box.getAttribute("aria-activedescendant")).toBe(options[0]?.id);
    expect(ipcMock.searchMentions).toHaveBeenLastCalledWith(3, "ad", 20);
  });

  it("arrow keys and Enter choose; the mention goes into the text and a chip appears", async () => {
    const { box, onSend } = setup();
    type(box, "see @");
    const list = await screen.findByRole("listbox");
    expect(within(list).getAllByRole("option")).toHaveLength(2);
    fireEvent.keyDown(box, { key: "ArrowDown" });
    expect(within(list).getAllByRole("option")[1]?.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(box, { key: "ArrowUp" });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(box.value).toBe("see @calc.py#add ");
    expect(screen.queryByRole("listbox")).toBeNull();
    const chips = screen.getByRole("list", { name: "Mentions" });
    expect(chips.textContent).toContain("calc.py#add");
    // Enter chose; it did not send.
    expect(onSend).not.toHaveBeenCalled();
  });

  it("Escape closes the picker and a mouse click chooses", async () => {
    const { box } = setup();
    type(box, "@not");
    await screen.findByRole("listbox");
    fireEvent.keyDown(box, { key: "Escape" });
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(box.value).toBe("@not");
    type(box, "@note");
    const option = await screen.findByRole("option");
    fireEvent.click(option);
    expect(box.value).toBe("@notes.txt ");
  });

  it("a chip can be removed before sending, and its text goes with it", async () => {
    const { box, onSend } = setup();
    type(box, "look at @ad");
    fireEvent.click(await screen.findByRole("option"));
    expect(box.value).toBe("look at @calc.py#add ");
    fireEvent.click(screen.getByRole("button", { name: "Remove mention calc.py#add" }));
    expect(screen.queryByRole("list", { name: "Mentions" })).toBeNull();
    expect(box.value).toBe("look at ");
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(onSend).toHaveBeenCalled());
    expect(onSend.mock.calls[0]?.[3]).toEqual([]);
    expect(ipcMock.resolveMentions).not.toHaveBeenCalled();
  });

  it("sends only chips whose mention is still in the text; typed @names are plain text", async () => {
    const { box, onSend } = setup();
    type(box, "@ad");
    fireEvent.click(await screen.findByRole("option"));
    type(box, `${box.value}and @notes.txt typed by hand`);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send" }));
    });
    await waitFor(() => expect(onSend).toHaveBeenCalled());
    const [text, , , mentions] = onSend.mock.calls[0] ?? [];
    expect(text).toBe("@calc.py#add and @notes.txt typed by hand");
    expect(mentions).toEqual([{ path: "/w/calc.py", symbol: "add", kind: "function", line: 4 }]);
    expect(ipcMock.resolveMentions).toHaveBeenCalledWith(3, mentions);
    expect(box.value).toBe("");
    expect(screen.queryByRole("list", { name: "Mentions" })).toBeNull();
  });

  it("deleting a mention's text drops its chip", async () => {
    const { box, onSend } = setup();
    type(box, "@ad");
    fireEvent.click(await screen.findByRole("option"));
    type(box, "no mention now");
    expect(screen.queryByRole("list", { name: "Mentions" })).toBeNull();
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(onSend).toHaveBeenCalled());
    expect(onSend.mock.calls[0]?.[3]).toEqual([]);
  });

  it("a mention that cannot be read keeps the text and says why", async () => {
    ipcMock.resolveMentions.mockResolvedValue([
      { ...ok(""), error: "calc.py cannot be mentioned: the path is outside the approved folders." },
    ]);
    const { box, onSend } = setup();
    type(box, "@ad");
    fireEvent.click(await screen.findByRole("option"));
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(await screen.findByText(/outside the approved folders/)).toBeTruthy();
    expect(onSend).not.toHaveBeenCalled();
    expect(box.value).toBe("@calc.py#add ");
  });

  it("an @ inside a word (an e-mail address) opens nothing", async () => {
    const { box } = setup();
    type(box, "mail me at a@b");
    await new Promise((r) => setTimeout(r, 150));
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(ipcMock.searchMentions).not.toHaveBeenCalled();
  });
});

// [0.1.0 B11] Studio's *Send to chat* puts a picture in the message box with the window event
// `app:compose-images`: the box takes it as an attached picture, up to its 8, and says so when
// some were left out, as for a drop or a paste.
describe("app:compose-images", () => {
  afterEach(() => {
    cleanup();
    useStudio.setState(INITIAL_STUDIO, true);
    useApp.setState(INITIAL_APP, true);
  });

  const picture = (n: number) => ({ mime: "image/png", fileName: `lighthouse-${n}.png`, data: `iVBORw0KGgo${n}` });
  const compose = (detail: unknown) =>
    act(() => {
      window.dispatchEvent(new CustomEvent(COMPOSE_IMAGES_EVENT, { detail }));
    });
  const attached = () => within(screen.getByRole("group", { name: "Attachments" })).queryAllByRole("img");
  const NOTICE = "8 pictures at most in one message. The rest were not added.";

  it("app:compose-images adds pictures up to 8", () => {
    setup();
    compose([1, 2, 3, 4, 5, 6].map(picture));
    expect(attached()).toHaveLength(6);
    expect(screen.queryByText(/8 pictures at most/)).toBeNull();
    compose([7, 8, 9].map(picture));
    const shown = attached();
    expect(shown).toHaveLength(8);
    expect(shown.map((img) => img.getAttribute("alt"))).toEqual(
      [1, 2, 3, 4, 5, 6, 7, 8].map((n) => `lighthouse-${n}.png`),
    );
    expect(shown[0]?.getAttribute("src")).toBe("data:image/png;base64,iVBORw0KGgo1");
    screen.getByText("8 pictures at most in one message. The rest were not added.");
  });

  it("the pictures it adds are sent with the message, and the notice goes with them", async () => {
    const { box, onSend } = setup();
    compose([1, 2, 3, 4, 5, 6, 7, 8, 9].map(picture));
    type(box, "What do you see?");
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(onSend).toHaveBeenCalled());
    expect(onSend.mock.calls[0]?.[1]).toEqual([1, 2, 3, 4, 5, 6, 7, 8].map(picture));
    expect(screen.queryByText(/8 pictures at most/)).toBeNull();
  });

  it("a detail that is not a list of pictures is ignored", () => {
    setup();
    compose("not pictures");
    compose([{ mime: "image/svg+xml", fileName: "x.svg", data: "PHN2Zz4=" }, { fileName: "no-data.png" }]);
    expect(screen.queryByRole("group", { name: "Attachments" })).toBeNull();
  });

  it("removing an attached picture takes the notice away", () => {
    setup();
    compose([1, 2, 3, 4, 5, 6, 7, 8, 9].map(picture));
    screen.getByText(NOTICE);
    fireEvent.click(screen.getByRole("button", { name: "Remove lighthouse-3.png" }));
    expect(attached().map((img) => img.getAttribute("alt"))).toEqual(
      [1, 2, 4, 5, 6, 7, 8].map((n) => `lighthouse-${n}.png`),
    );
    expect(screen.queryByText(NOTICE)).toBeNull();
  });

  it("pasting 9 pictures attaches 8 and says the rest were not added", async () => {
    const { box } = setup();
    const files = [1, 2, 3, 4, 5, 6, 7, 8, 9].map(
      (n) => new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, n])], `pasted-${n}.png`, { type: "image/png" }),
    );
    fireEvent.paste(box, { clipboardData: { files } });
    await screen.findByText(NOTICE);
    expect(attached().map((img) => img.getAttribute("alt"))).toEqual(
      [1, 2, 3, 4, 5, 6, 7, 8].map((n) => `pasted-${n}.png`),
    );
  });

  // Both halves together: the store's *Send to chat* sends the event the box listens for.
  it("Studio's Send to chat attaches the picture in the box", async () => {
    const sent = { mime: "image/png", fileName: "lighthouse-1.png", data: "iVBORw0KGgoStudio" };
    vi.mocked(studioApi.studioOutputForChat).mockResolvedValue(sent);
    useApp.setState({ activeChatId: 3 });
    setup();
    await act(() => useStudio.getState().sendToChat(RUN.outputs[0]!));
    expect(studioApi.studioOutputForChat).toHaveBeenCalledWith(RUN.outputs[0]!.id);
    const shown = attached();
    expect(shown.map((img) => img.getAttribute("alt"))).toEqual(["lighthouse-1.png"]);
    expect(shown[0]?.getAttribute("src")).toBe("data:image/png;base64,iVBORw0KGgoStudio");
    expect(useStudio.getState().view).toBe("chat");
  });
});

// [0.3.0 F3] The box was emptied the moment Enter was pressed. When the app then refused the
// message (a different model loaded, a model that reads no pictures, a document too big), the
// text and everything attached were gone. The box now empties only once the app has taken the
// message.
describe("a send the app refuses (0.3.0 F3)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.searchMentions.mockImplementation(async (_chat, query) => ({
      hits: [ADD, NOTES].filter((h) => h.label.includes(query)),
      indexing: false,
      files: 2,
      folders: 1,
    }));
    ipcMock.resolveMentions.mockImplementation(async (_chat, mentions) => mentions.map((m) => ok(m.path)));
  });
  afterEach(cleanup);

  const picture = { mime: "image/png", fileName: "screenshot.png", data: "iVBORw0KGgoShot" };
  const attachments = () => screen.getByRole("group", { name: "Attachments" });

  /** A message with text, a mention, a picture and a file, ready to send. */
  async function write(box: HTMLTextAreaElement) {
    type(box, "explain @ad");
    fireEvent.click(await screen.findByRole("option"));
    type(box, `${box.value}and this picture`);
    act(() => {
      window.dispatchEvent(new CustomEvent(COMPOSE_IMAGES_EVENT, { detail: [picture] }));
    });
    fireEvent.paste(box, {
      clipboardData: { files: [new File(["some notes"], "notes.md", { type: "text/markdown" })] },
    });
    await within(attachments()).findByText("notes.md");
  }

  it("keeps the text, the picture, the file and the mention", async () => {
    const { box, onSend } = setup();
    onSend.mockResolvedValue(false);
    await write(box);
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
    expect(box.value).toBe("explain @calc.py#add and this picture");
    expect(within(attachments()).getByRole("img").getAttribute("alt")).toBe("screenshot.png");
    expect(within(attachments()).getByText("notes.md")).toBeTruthy();
    expect(screen.getByRole("list", { name: "Mentions" }).textContent).toContain("calc.py#add");
    // It can be sent again as it is once the reason is dealt with.
    onSend.mockResolvedValue(true);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send" }));
    });
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(2));
    expect(onSend.mock.calls[1]).toEqual(onSend.mock.calls[0]);
    expect(box.value).toBe("");
    expect(screen.queryByRole("group", { name: "Attachments" })).toBeNull();
    expect(screen.queryByRole("list", { name: "Mentions" })).toBeNull();
  });

  it("empties the box only once the app has taken the message", async () => {
    const { box, onSend } = setup();
    let answer: (taken: boolean) => void = () => undefined;
    onSend.mockImplementation(() => new Promise<boolean>((resolve) => (answer = resolve)));
    await write(box);
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
    // The app is still checking the message: nothing has left the box.
    expect(box.value).toBe("explain @calc.py#add and this picture");
    expect(within(attachments()).getByRole("img")).toBeTruthy();
    // Enter again, or Send, sends nothing more meanwhile.
    fireEvent.keyDown(box, { key: "Enter" });
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
    await act(async () => {
      answer(true);
    });
    expect(onSend).toHaveBeenCalledTimes(1);
    expect(box.value).toBe("");
    expect(screen.queryByRole("group", { name: "Attachments" })).toBeNull();
    expect(screen.queryByRole("list", { name: "Mentions" })).toBeNull();
    // Nothing is kept for a chat whose box is empty.
    expect(useDrafts.getState().byChat).toEqual({});
  });

  it("leaves in the box what was typed and attached after Enter, before the app answered", async () => {
    const { box, onSend } = setup();
    let answer: (taken: boolean) => void = () => undefined;
    onSend.mockImplementation(() => new Promise<boolean>((resolve) => (answer = resolve)));
    type(box, "First question");
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
    // The next message is started while the first is still on its way.
    type(box, "First questionAnd a second one");
    act(() => {
      window.dispatchEvent(new CustomEvent(COMPOSE_IMAGES_EVENT, { detail: [picture] }));
    });
    await act(async () => {
      answer(true);
    });
    expect(box.value).toBe("And a second one");
    expect(within(attachments()).getByRole("img").getAttribute("alt")).toBe("screenshot.png");
  });
});

// [0.3.0 F3] Files other than pictures: more than 8 in one drop were cut to 8 without a word
// (pictures had a notice), and one file that could not be read threw away every other file
// of the same drop or paste.
describe("files dropped or pasted (0.3.0 F3)", () => {
  afterEach(cleanup);

  const text = (n: number) => new File([`notes ${n}`], `notes-${n}.txt`, { type: "text/plain" });
  const png = (name: string) => new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], name, { type: "image/png" });
  const attachments = () => screen.getByRole("group", { name: "Attachments" });
  const fileNames = () =>
    within(attachments())
      .getAllByRole("button", { name: /^Remove notes-/ })
      .map((b) => b.getAttribute("aria-label")?.replace("Remove ", ""));
  const FILES_NOTICE = "8 files at most in one message. The rest were not added.";

  it("pasting 9 files attaches 8 and says the rest were not added", async () => {
    const { box } = setup();
    fireEvent.paste(box, { clipboardData: { files: [1, 2, 3, 4, 5, 6, 7, 8, 9].map(text) } });
    await screen.findByText(FILES_NOTICE);
    expect(fileNames()).toEqual([1, 2, 3, 4, 5, 6, 7, 8].map((n) => `notes-${n}.txt`));
    // Pictures have their own limit and their own notice.
    expect(screen.queryByText(/8 pictures at most/)).toBeNull();
  });

  it("removing an attached file takes the notice away, and 8 files are not too many", async () => {
    const { box } = setup();
    fireEvent.paste(box, { clipboardData: { files: [1, 2, 3, 4, 5, 6, 7, 8].map(text) } });
    await screen.findByText("notes-8.txt");
    expect(screen.queryByText(FILES_NOTICE)).toBeNull();
    fireEvent.paste(box, { clipboardData: { files: [text(9)] } });
    await screen.findByText(FILES_NOTICE);
    fireEvent.click(screen.getByRole("button", { name: "Remove notes-3.txt" }));
    expect(screen.queryByText(FILES_NOTICE)).toBeNull();
    expect(fileNames()).toEqual([1, 2, 4, 5, 6, 7, 8].map((n) => `notes-${n}.txt`));
  });

  it("one file that cannot be read does not throw away the others", async () => {
    const { box } = setup();
    // A Windows bitmap is a picture the box does not take.
    const bitmap = new File([new Uint8Array([0x42, 0x4d])], "old-scan.bmp", { type: "image/bmp" });
    fireEvent.paste(box, { clipboardData: { files: [png("photo.png"), bitmap, text(1)] } });
    await screen.findByText("old-scan.bmp is not a PNG, JPEG, GIF or WebP image.");
    expect(within(attachments()).getByRole("img").getAttribute("alt")).toBe("photo.png");
    expect(fileNames()).toEqual(["notes-1.txt"]);
  });

  it("says why for each file that cannot be read", async () => {
    const { box } = setup();
    const bitmap = new File([new Uint8Array([0x42, 0x4d])], "old-scan.bmp", { type: "image/bmp" });
    const tiff = new File([new Uint8Array([0x49, 0x49])], "fax.tiff", { type: "image/tiff" });
    fireEvent.paste(box, { clipboardData: { files: [bitmap, text(1), tiff] } });
    await screen.findByText(
      "old-scan.bmp is not a PNG, JPEG, GIF or WebP image. fax.tiff is not a PNG, JPEG, GIF or WebP image.",
    );
    expect(fileNames()).toEqual(["notes-1.txt"]);
  });
});

// [0.3.0 F3] A local model loaded without its picture file reads no pictures. The box took
// them all the same, and the app refused the message after Send. The chat now tells the box
// (`picturesReason`): it says so under the pictures and Send is off while one is attached.
describe("a model that can't read pictures (0.3.0 F3)", () => {
  afterEach(cleanup);

  const REASON = "This model can't read pictures";
  const picture = { mime: "image/png", fileName: "screenshot.png", data: "iVBORw0KGgoShot" };
  const attach = () =>
    act(() => {
      window.dispatchEvent(new CustomEvent(COMPOSE_IMAGES_EVENT, { detail: [picture] }));
    });
  const sendButton = () => screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;

  function show(disabledReason: string | null = null) {
    const onSend = vi.fn().mockResolvedValue(true);
    render(
      <Composer
        busy={false}
        disabledReason={disabledReason}
        picturesReason={REASON}
        chatId={3}
        onSend={onSend}
        onStop={() => undefined}
      />,
    );
    return { onSend, box: screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement };
  }

  it("says so under the attached pictures and turns Send off, until they are removed", async () => {
    const { box, onSend } = show();
    type(box, "What is in this picture?");
    // Nothing to say while no picture is attached.
    expect(screen.queryByText(REASON)).toBeNull();
    expect(sendButton().disabled).toBe(false);
    attach();
    // [WW2 R2-22] In the box's live region of notices, under the pictures.
    const line = within(document.querySelector<HTMLElement>("[data-composer-notices]")!).getByText(REASON);
    expect(sendButton().disabled).toBe(true);
    // Send names the line as the reason it is off.
    expect(sendButton().getAttribute("aria-describedby")).toBe(line.id);
    expect(line.id).not.toBe("");
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(onSend).not.toHaveBeenCalled();
    // The text can still be changed, and the picture taken away.
    type(box, "Never mind the picture.");
    expect(box.value).toBe("Never mind the picture.");
    fireEvent.click(screen.getByRole("button", { name: "Remove screenshot.png" }));
    expect(screen.queryByText(REASON)).toBeNull();
    expect(sendButton().disabled).toBe(false);
    expect(sendButton().getAttribute("aria-describedby")).toBeNull();
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(onSend).toHaveBeenCalledWith("Never mind the picture.", [], [], []);
  });

  it("leaves files that are not pictures alone", async () => {
    const { box, onSend } = show();
    fireEvent.paste(box, { clipboardData: { files: [new File(["notes"], "notes.txt", { type: "text/plain" })] } });
    await screen.findByText("notes.txt");
    expect(screen.queryByText(REASON)).toBeNull();
    expect(sendButton().disabled).toBe(false);
    await act(async () => {
      fireEvent.click(sendButton());
    });
    expect(onSend).toHaveBeenCalledTimes(1);
    expect(onSend.mock.calls[0]?.[2]).toHaveLength(1);
  });

  it("gives way to the reason the whole box is off: one reason shows at a time", () => {
    const { box } = show("The model is still loading…");
    attach();
    expect(screen.queryByText(REASON)).toBeNull();
    expect(box.placeholder).toBe("The model is still loading…");
    expect(sendButton().disabled).toBe(true);
  });
});

// [0.3.0 F3] The box held one draft for the whole app: half a message, its pictures and its
// `@` mentions followed into whichever chat was opened next (where a mention of the first
// chat's folders "cannot be read"). Each chat now has its own, and the first screen has one
// for the chat that is made next.
describe("what is written belongs to its chat (0.3.0 F3)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.searchMentions.mockImplementation(async (_chat, query) => ({
      hits: [ADD, NOTES].filter((h) => h.label.includes(query)),
      indexing: false,
      files: 2,
      folders: 1,
    }));
    ipcMock.resolveMentions.mockImplementation(async (_chat, mentions) => mentions.map((m) => ok(m.path)));
  });
  afterEach(cleanup);

  const picture = { mime: "image/png", fileName: "screenshot.png", data: "iVBORw0KGgoShot" };
  const png = (name: string) => new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], name, { type: "image/png" });
  const attachments = () => screen.queryByRole("group", { name: "Attachments" });
  const mentions = () => screen.queryByRole("list", { name: "Mentions" });

  /** The chat's view with its message box, which stays as chats are opened. */
  function open(chatId: number | null) {
    const onSend = vi.fn().mockResolvedValue(true);
    const box = (id: number | null) => (
      <Composer busy={false} disabledReason={null} chatId={id} onSend={onSend} onStop={() => undefined} />
    );
    const view = render(box(chatId));
    return {
      onSend,
      box: screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement,
      go: (id: number | null) => act(() => view.rerender(box(id))),
    };
  }

  it("is not shown in another chat, and comes back with its chat", async () => {
    const { box, go } = open(3);
    type(box, "explain @ad");
    fireEvent.click(await screen.findByRole("option"));
    type(box, `${box.value}and this picture`);
    act(() => {
      window.dispatchEvent(new CustomEvent(COMPOSE_IMAGES_EVENT, { detail: [picture] }));
    });
    fireEvent.paste(box, { clipboardData: { files: [new File(["notes"], "notes.md", { type: "text/markdown" })] } });
    await screen.findByText("notes.md");

    // Another chat is opened: its box is empty.
    go(4);
    expect(box.value).toBe("");
    expect(attachments()).toBeNull();
    expect(mentions()).toBeNull();
    type(box, "Something else, for chat 4");

    // Back in the first chat, everything is as it was left.
    go(3);
    expect(box.value).toBe("explain @calc.py#add and this picture");
    expect(within(attachments()!).getByRole("img").getAttribute("alt")).toBe("screenshot.png");
    expect(within(attachments()!).getByText("notes.md")).toBeTruthy();
    expect(mentions()?.textContent).toContain("calc.py#add");

    go(4);
    expect(box.value).toBe("Something else, for chat 4");
    expect(attachments()).toBeNull();
    // The first screen (no chat open) has its own too.
    go(null);
    expect(box.value).toBe("");
  });

  it("sends each chat's own message, and emptying one box leaves the other", async () => {
    const { box, go, onSend } = open(3);
    type(box, "For chat 3");
    go(4);
    type(box, "For chat 4");
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(onSend).toHaveBeenCalledTimes(1);
    expect(onSend.mock.calls[0]?.[0]).toBe("For chat 4");
    expect(box.value).toBe("");
    go(3);
    expect(box.value).toBe("For chat 3");
  });

  it("a picture still being read when another chat is opened goes to the chat it was dropped on", async () => {
    const { box, go } = open(3);
    fireEvent.paste(box, { clipboardData: { files: [png("slow.png")] } });
    // The other chat is opened before the picture is read.
    go(4);
    await act(async () => {
      await new Promise((r) => setTimeout(r, 80));
    });
    expect(attachments()).toBeNull();
    go(3);
    expect(within(attachments()!).getByRole("img").getAttribute("alt")).toBe("slow.png");
  });

  it("a picture still being read when the message is sent stays in the box for the next one", async () => {
    const { box, onSend } = open(3);
    type(box, "First question");
    fireEvent.paste(box, { clipboardData: { files: [png("late.png")] } });
    // Enter before the picture is read: the message goes without it, and the box empties.
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(onSend).toHaveBeenCalledWith("First question", [], [], []);
    expect(box.value).toBe("");
    // The picture arrives in the emptied box, for the next message.
    expect((await screen.findByRole("img")).getAttribute("alt")).toBe("late.png");
    expect(box.value).toBe("");
  });

  it("a note about a file that was not taken stays with its chat", async () => {
    const { box, go } = open(3);
    const bitmap = new File([new Uint8Array([0x42, 0x4d])], "old-scan.bmp", { type: "image/bmp" });
    fireEvent.paste(box, { clipboardData: { files: [bitmap] } });
    await screen.findByText("old-scan.bmp is not a PNG, JPEG, GIF or WebP image.");
    go(4);
    expect(screen.queryByText(/old-scan\.bmp/)).toBeNull();
    go(3);
    expect(screen.getByText("old-scan.bmp is not a PNG, JPEG, GIF or WebP image.")).toBeTruthy();
  });

  it("the list of files to mention closes when another chat is opened", async () => {
    const { box, go } = open(3);
    type(box, "see @");
    await screen.findByRole("listbox");
    go(4);
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(box.getAttribute("aria-expanded")).toBe("false");
  });

  it("a message the app takes after another chat was opened leaves that chat's box alone", async () => {
    const { box, go, onSend } = open(3);
    let answer: (taken: boolean) => void = () => undefined;
    onSend.mockImplementation(() => new Promise<boolean>((resolve) => (answer = resolve)));
    type(box, "Sent from chat 3");
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    go(4);
    type(box, "Being written in chat 4");
    await act(async () => {
      answer(true);
    });
    expect(box.value).toBe("Being written in chat 4");
    go(3);
    expect(box.value).toBe("");
  });

  it("a message the app refuses after another chat was opened is still in its own chat's box", async () => {
    const { box, go, onSend } = open(3);
    let answer: (taken: boolean) => void = () => undefined;
    onSend.mockImplementation(() => new Promise<boolean>((resolve) => (answer = resolve)));
    type(box, "Sent from chat 3");
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    go(4);
    await act(async () => {
      answer(false);
    });
    expect(box.value).toBe("");
    go(3);
    expect(box.value).toBe("Sent from chat 3");
  });

  it("a message whose mentions are still being checked when another chat is opened is not sent there", async () => {
    const { box, go, onSend } = open(3);
    let checked: (checks: MentionCheck[]) => void = () => undefined;
    ipcMock.resolveMentions.mockImplementation(() => new Promise<MentionCheck[]>((resolve) => (checked = resolve)));
    type(box, "explain @ad");
    fireEvent.click(await screen.findByRole("option"));
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(ipcMock.resolveMentions).toHaveBeenCalledTimes(1);
    // Chat 4 is opened before the app has checked the mention: the message is chat 3's.
    go(4);
    await act(async () => {
      checked([ok("/w/calc.py")]);
    });
    expect(onSend).not.toHaveBeenCalled();
    expect(box.value).toBe("");
    go(3);
    expect(box.value).toBe("explain @calc.py#add ");
    // Sent from its own chat, it goes.
    ipcMock.resolveMentions.mockImplementation(async (_chat, mentions) => mentions.map((m) => ok(m.path)));
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
    expect(box.value).toBe("");
  });

  it("a suggestion and a picture from Studio go into the chat that is shown", () => {
    const { box, go } = open(3);
    go(4);
    act(() => {
      window.dispatchEvent(new CustomEvent("app:compose", { detail: "Summarise the document I attach." }));
      window.dispatchEvent(new CustomEvent(COMPOSE_IMAGES_EVENT, { detail: [picture] }));
    });
    expect(box.value).toBe("Summarise the document I attach.");
    expect(within(attachments()!).getByRole("img")).toBeTruthy();
    go(3);
    expect(box.value).toBe("");
    expect(attachments()).toBeNull();
  });
});

// [0.3.0 C3] Between Enter and the message in the chat (its mentions are checked, or the app has
// not said yet whether it takes it), Send waits: it is off and says it is busy, with no new words.
describe("Send while a message is on its way (0.3.0 C3)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.searchMentions.mockImplementation(async (_chat, query) => ({
      hits: [ADD, NOTES].filter((h) => h.label.includes(query)),
      indexing: false,
      files: 2,
      folders: 1,
    }));
  });
  afterEach(cleanup);

  const sendButton = () => screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;

  it("waits, busy and off, until the app takes the message, then is ready again", async () => {
    const { box, onSend } = setup();
    let answer: (taken: boolean) => void = () => undefined;
    onSend.mockImplementation(() => new Promise<boolean>((resolve) => (answer = resolve)));
    type(box, "How long does the dough rest?");
    expect(sendButton().getAttribute("aria-busy")).toBeNull();
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(sendButton().getAttribute("aria-busy")).toBe("true");
    expect(sendButton().disabled).toBe(true);
    await act(async () => {
      answer(true);
    });
    expect(sendButton().getAttribute("aria-busy")).toBeNull();
    expect(box.value).toBe("");
  });

  it("waits while the mentions are checked, and stops waiting when the app refuses the message", async () => {
    const { box, onSend } = setup();
    let checked: (checks: MentionCheck[]) => void = () => undefined;
    ipcMock.resolveMentions.mockImplementation(() => new Promise<MentionCheck[]>((resolve) => (checked = resolve)));
    onSend.mockResolvedValue(false);
    type(box, "explain @ad");
    fireEvent.click(await screen.findByRole("option"));
    await act(async () => {
      fireEvent.keyDown(box, { key: "Enter" });
    });
    expect(sendButton().getAttribute("aria-busy")).toBe("true");
    expect(sendButton().disabled).toBe(true);
    await act(async () => {
      checked([ok("/w/calc.py")]);
    });
    expect(onSend).toHaveBeenCalledTimes(1);
    // Refused: the message stays in the box, and Send can be pressed again.
    expect(sendButton().getAttribute("aria-busy")).toBeNull();
    expect(sendButton().disabled).toBe(false);
    expect(box.value).toBe("explain @calc.py#add ");
  });
});

// [0.3.0 C3] The box is one card in two rows, as Studio's: what is attached and the text, then
// Attach files at the left and Send at the right. It reads (and tabs) in the order it is seen.
describe("the message box's order (0.3.0 C3)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.searchMentions.mockImplementation(async (_chat, query) => ({
      hits: [ADD, NOTES].filter((h) => h.label.includes(query)),
      indexing: false,
      files: 2,
      folders: 1,
    }));
  });
  afterEach(cleanup);

  it("reads what is attached and mentioned, then the text, then Attach files, then Send", async () => {
    const { box } = setup();
    type(box, "explain @ad");
    fireEvent.click(await screen.findByRole("option"));
    fireEvent.paste(box, { clipboardData: { files: [new File(["notes"], "notes.md", { type: "text/markdown" })] } });
    await screen.findByText("notes.md");
    const order = [
      screen.getByRole("group", { name: "Attachments" }),
      screen.getByRole("list", { name: "Mentions" }),
      box,
      screen.getByRole("button", { name: "Add to this message" }),
      screen.getByRole("button", { name: "Dictate: speak instead of typing" }),
      screen.getByRole("button", { name: "Talk with the model" }),
      screen.getByRole("button", { name: "Send" }),
    ];
    for (let i = 1; i < order.length; i++) {
      const before = order[i - 1]!;
      const after = order[i]!;
      expect(
        before.compareDocumentPosition(after) & Node.DOCUMENT_POSITION_FOLLOWING,
        `${before.getAttribute("aria-label") ?? before.tagName} before ${after.getAttribute("aria-label") ?? after.tagName}`,
      ).toBeTruthy();
    }
  });
});

describe("mention text", () => {
  it("finds the @query before the caret", () => {
    expect(mentionQueryAt("see @src/li", 11)).toEqual({ start: 4, query: "src/li" });
    expect(mentionQueryAt("@", 1)).toEqual({ start: 0, query: "" });
    expect(mentionQueryAt("a@b", 3)).toBeNull();
    expect(mentionQueryAt("@done here", 10)).toBeNull();
  });

  it("inserts, finds and removes whole tokens only", () => {
    expect(insertMention("see @ca and more", 4, 7, "calc.py")).toEqual({ text: "see @calc.py and more", caret: 13 });
    expect(tokenIndex("x @calc.py#add y", "calc.py")).toBe(-1);
    expect(tokenIndex("x @calc.py#add y", "calc.py#add")).toBe(2);
    expect(tokenIndex("read @notes.txt.", "notes.txt")).toBe(5);
    expect(tokenIndex("read @notes.txt.bak", "notes.txt")).toBe(-1);
    expect(tokenIndex("mail@notes.txt", "notes.txt")).toBe(-1);
    expect(removeToken("a @calc.py b", "calc.py")).toBe("a b");
    const chips = [
      { label: "calc.py", kind: "file", input: { path: "/w/calc.py" } },
      { label: "calc.py#add", kind: "function", input: { path: "/w/calc.py", symbol: "add" } },
    ];
    expect(chipsInText(chips, "only @calc.py#add").map((c) => c.label)).toEqual(["calc.py#add"]);
  });
});

describe("the message box's buttons (0.5.0 B4, B12, 0.6.5 B14)", () => {
  afterEach(cleanup);

  it("B4.1: the box is a container named box and uses CHAT_COLUMN", () => {
    setup();
    const outer = document.querySelector<HTMLElement>("[data-composer] > div");
    expect(outer).toBeTruthy();
    const tokens = outer!.className.split(/\s+/);
    expect(tokens).toContain("@container/box");
    expect(tokens).toContain("relative");
    expect(tokens).toContain("mx-auto");
    expect(tokens).toContain("w-full");
    expect(tokens).toContain("max-w-[45rem]");
  });

  it("B4.1/B14: Add, Dictate and Talk each have a word, drawn from 44rem, and keep their names", () => {
    setup();
    for (const [name, word] of [
      ["Add to this message", "Add"],
      ["Dictate: speak instead of typing", "Dictate"],
      ["Talk with the model", "Talk"],
    ] as const) {
      const btn = screen.getByRole("button", { name });
      const tokens = btn.className.split(/\s+/);
      expect(tokens).toContain("w-8");
      expect(tokens).toContain("justify-center");
      expect(tokens).toContain("@min-[44rem]/box:w-auto");
      const last = btn.lastElementChild;
      expect(last?.tagName).toBe("SPAN");
      expect(last?.textContent).toBe(word);
      expect(last?.className.split(/\s+/)).toEqual(["hidden", "@min-[44rem]/box:inline"]);
      expect(name).toContain(word);
    }
  });
});

describe("the hint under the box (0.5.0 B4.3)", () => {
  afterEach(cleanup);

  it("B4.3: is one line from 36rem of box and wraps below it, as in 0.3.0 P1", () => {
    setup();
    const hint = document.querySelector<HTMLElement>("[data-composer-hint]");
    expect(hint).toBeTruthy();
    const tokens = hint!.className.split(/\s+/);
    expect(tokens).toContain("text-center");
    expect(tokens).toContain("text-balance");
    expect(tokens).toContain("@min-[36rem]/box:flex");
    expect(tokens).toContain("@min-[36rem]/box:justify-center");
    expect(tokens).toContain("@min-[36rem]/box:whitespace-nowrap");
    for (const cut of ["whitespace-nowrap", "truncate", "overflow-hidden", "text-ellipsis", "line-clamp-1"]) {
      expect(tokens.includes(cut), cut).toBe(false);
    }
  });

  it("B4.3: the Enter part is cut with an ellipsis and whole in its tooltip", () => {
    setup();
    const part = screen.getByText("Enter to send · Shift+Enter for a new line");
    const tokens = part.className.split(/\s+/);
    expect(tokens).toContain("min-w-0");
    expect(tokens).toContain("@min-[36rem]/box:truncate");
    expect(part.getAttribute("title")).toBe("Enter to send · Shift+Enter for a new line");
  });

  it("B4.3: the approval part is never cut", () => {
    setup();
    const part = document.querySelector<HTMLElement>("[data-approval-hint]");
    expect(part).toBeTruthy();
    const tokens = part!.className.split(/\s+/);
    expect(tokens).toContain("@min-[36rem]/box:shrink-0");
    for (const cut of ["truncate", "overflow-hidden", "text-ellipsis", "line-clamp-1"]) {
      expect(tokens.includes(cut), cut).toBe(false);
    }
  });

  it("B4.3: reads as before", () => {
    setup();
    const hint = document.querySelector<HTMLElement>("[data-composer-hint]");
    expect(hint?.textContent).toBe("Enter to send · Shift+Enter for a new line · ");
  });
});

// [0.5.0 E1.1] At 150% in the smallest window the page is 320 px high: the header, the "not
// loaded" buttons and the box fill it, and the hint under the box was cut at the window's edge.
// While a reason blocks sending (the box says it, Enter does nothing) a short window leaves the
// hint out; where sending works it stays.
describe("the hint under a box that cannot send, in a short window (0.5.0 E1.1)", () => {
  afterEach(cleanup);

  it("is left out of a short window while a reason blocks sending", () => {
    render(
      <Composer
        busy={false}
        disabledReason="gemma-4-12b-it-Q4_K_M.gguf is not loaded. Use a button above."
        chatId={3}
        onSend={vi.fn()}
        onStop={() => undefined}
      />,
    );
    const hint = document.querySelector<HTMLElement>("[data-composer-hint]");
    expect(hint).toBeTruthy();
    expect(hint!.className).toContain("[@media(max-height:28rem)]:hidden");
  });

  it("stays in a short window where sending works", () => {
    setup();
    const hint = document.querySelector<HTMLElement>("[data-composer-hint]");
    expect(hint).toBeTruthy();
    expect(hint!.className).not.toContain("max-height");
  });
});

// WW2 R2-22: a picture too large, a file that cannot be read, the ninth picture or file, and
// the model that reads no pictures were each said in plain words that no screen reader heard,
// so an attach seemed to do nothing. They are said in a polite live region that is always
// there (one that appears with its words is often not read), under what is attached.
describe("what the box says about attachments (WW2 R2-22)", () => {
  afterEach(cleanup);
  const notices = () => document.querySelector<HTMLElement>("[data-composer-notices]");
  const text = (n: number) => new File([`notes ${n}`], `notes-${n}.txt`, { type: "text/plain" });
  const bitmap = () => new File([new Uint8Array([0x42, 0x4d])], "old-scan.bmp", { type: "image/bmp" });

  it("is said in a polite live region that is there before anything is attached", async () => {
    const { box } = setup();
    expect(notices()).not.toBeNull();
    expect(notices()!.getAttribute("aria-live")).toBe("polite");
    expect(notices()!.textContent).toBe("");
    // A file that cannot be read, alone: nothing is attached, and the reason is said.
    fireEvent.paste(box, { clipboardData: { files: [bitmap()] } });
    await waitFor(() =>
      expect(notices()!.textContent).toBe("old-scan.bmp is not a PNG, JPEG, GIF or WebP image."),
    );
    expect(screen.queryByRole("group", { name: "Attachments" })).toBeNull();
    // Nine files: the limit is said there too, and goes when one is removed.
    fireEvent.paste(box, { clipboardData: { files: [1, 2, 3, 4, 5, 6, 7, 8, 9].map(text) } });
    await waitFor(() => expect(notices()!.textContent).toContain("8 files at most in one message."));
    fireEvent.click(screen.getByRole("button", { name: "Remove notes-3.txt" }));
    expect(notices()!.textContent).not.toContain("8 files at most");
    // Still there, outside what is attached, so the next notice is heard too.
    expect(notices()!.closest("[role='group']")).toBeNull();
  });

  it("says the model reads no pictures there, and Send still names it as its reason", () => {
    render(
      <Composer
        busy={false}
        disabledReason={null}
        picturesReason="This model can't read pictures"
        chatId={3}
        onSend={vi.fn()}
        onStop={() => undefined}
      />,
    );
    act(() => {
      window.dispatchEvent(
        new CustomEvent(COMPOSE_IMAGES_EVENT, { detail: [{ mime: "image/png", fileName: "a.png", data: "iVBORw0KGgoA" }] }),
      );
    });
    const line = within(notices()!).getByText("This model can't read pictures");
    expect(screen.getByRole("button", { name: "Send" }).getAttribute("aria-describedby")).toBe(line.id);
  });
});

// [0.4.0 B2] Speaking instead of typing: audio files wait as chips with *Turn into text*, are
// never sent with the message, and their words land in the box; the microphone sits by Add.
describe("audio files and the microphone (0.4.0 B2)", () => {
  afterEach(cleanup);

  const mp3 = (name = "memo.mp3", bytes = 3) => new File([new Uint8Array(bytes)], name, { type: "audio/mpeg" });

  it("takes audio files in the picker, and has the microphone beside Add", () => {
    setup();
    const input = document.querySelector<HTMLInputElement>("input[type=file]")!;
    for (const ext of [".wav", ".mp3", ".flac", ".ogg"]) expect(input.accept.split(",")).toContain(ext);
    expect(screen.getByRole("button", { name: "Add to this message" }).getAttribute("data-tip")).toBe("Add to this message");
    screen.getByRole("button", { name: "Dictate: speak instead of typing" });
  });

  it("an audio file is a chip, not a document, and is never sent", async () => {
    const { box, onSend } = setup();
    fireEvent.paste(box, { clipboardData: { files: [mp3()] } });
    await screen.findByText("memo.mp3");
    screen.getByRole("button", { name: "Turn into text" });
    type(box, "hi");
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
    expect(onSend.mock.calls[0]![1]).toEqual([]);
    expect(onSend.mock.calls[0]![2]).toEqual([]);
  });

  it("takes 4 audio files at most and none over 32 MB, saying so", async () => {
    const { box } = setup();
    const big = new File([new Uint8Array(1)], "long.wav", { type: "audio/wav" });
    Object.defineProperty(big, "size", { value: 32 * 1024 * 1024 + 1 });
    fireEvent.paste(box, { clipboardData: { files: [1, 2, 3, 4, 5].map((n) => mp3(`m${n}.mp3`)).concat(big) } });
    await screen.findByText("long.wav is larger than 32 MB. 4 audio files at most. The rest were not added.");
    expect(screen.getAllByRole("button", { name: "Turn into text" })).toHaveLength(4);
  });

  it("Turn into text puts the words in the box and takes the chip away", async () => {
    const { setDictateApi, useDictate } = await import("../store/dictate");
    const transcribe = vi.fn(() => Promise.resolve({ text: "from the file" }));
    setDictateApi({
      status: () => Promise.resolve({ offer: null, installed: { catalogId: "x", name: "x" }, downloadGroup: null }),
      transcribe,
      cancel: () => Promise.resolve(),
      download: () => Promise.resolve("g1"),
    });
    try {
      const { box } = setup();
      type(box, "Notes:");
      fireEvent.paste(box, { clipboardData: { files: [mp3()] } });
      fireEvent.click(await screen.findByRole("button", { name: "Turn into text" }));
      await waitFor(() => expect(box.value).toBe("Notes: from the file"));
      expect((transcribe.mock.calls[0] as unknown[])[1]).toBe("file");
      expect(screen.queryByText("memo.mp3")).toBeNull();
      screen.getByText("Typed from your voice. Check it before you send.");
    } finally {
      setDictateApi(null);
      useDictate.setState({ status: null, notice: null });
    }
  });
});

// [0.6.5 B14/C5] The "/" list, "+" menu actions, Esc preventDefault, and MCP prompt/resource chips.
describe("Composer / list and MCP items (0.6.5 B14/C5)", () => {
  afterEach(() => {
    cleanup();
    useDrafts.setState({ byChat: {} });
  });

  it("closes the / list with Esc (preventDefault) and keeps the text", async () => {
    const { box } = setup();
    type(box, "/to");
    const list = await screen.findByRole("listbox", { name: "Actions and prompts" });
    expect(within(list).getAllByRole("option").length).toBeGreaterThan(0);
    const ev = new KeyboardEvent("keydown", { key: "Escape", cancelable: true, bubbles: true });
    box.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    await waitFor(() => expect(screen.queryByRole("listbox", { name: "Actions and prompts" })).toBeNull());
    expect(box.value).toBe("/to");
  });

  it("Tools… from + leaves the Tools panel open once the menu has closed", async () => {
    const { useHeader } = await import("../store/header");
    useHeader.setState({ toolsOpen: false, panelMounted: true });
    // The panel closes when the keyboard goes elsewhere, as ToolsPanel's popover does.
    function Panel() {
      const open = useHeader((h) => h.toolsOpen);
      return (
        <Popover.Root open={open} onOpenChange={useHeader.getState().setToolsOpen}>
          <Popover.Anchor />
          <Popover.Content aria-label="Tools of this chat" />
        </Popover.Root>
      );
    }
    render(<Panel />);
    setup();
    fireEvent.keyDown(screen.getByRole("button", { name: "Add to this message" }), { key: "Enter" });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Tools…" }));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    await act(async () => void (await new Promise((resolve) => setTimeout(resolve, 20))));
    const panel = screen.getByRole("dialog", { name: "Tools of this chat" });
    expect(panel.contains(document.activeElement)).toBe(true);
  });

  it("Tools… from / sets the header store's toolsOpen", async () => {
    const { useHeader } = await import("../store/header");
    useHeader.setState({ toolsOpen: false, panelMounted: true });
    const { box } = setup();
    type(box, "/tools");
    const list = await screen.findByRole("listbox", { name: "Actions and prompts" });
    expect(within(list).getByRole("option", { name: /Tools…/ })).toBeTruthy();
    fireEvent.keyDown(box, { key: "Enter" });
    expect(useHeader.getState().toolsOpen).toBe(true);
    expect(box.value).toBe("");
  });

  it("app:open-slash puts / in an empty box and opens the list", async () => {
    const { box } = setup();
    act(() => {
      window.dispatchEvent(new Event("app:open-slash"));
    });
    expect(box.value).toBe("/");
    expect(await screen.findByRole("listbox", { name: "Actions and prompts" })).toBeTruthy();
  });

  it("sends the default sentence when only an MCP prompt is attached", async () => {
    const { onSend } = setup(3);
    act(() => {
      useDrafts.setState({
        byChat: {
          "3": {
            id: 99,
            text: "",
            images: [],
            cut: false,
            documents: [],
            filesCut: false,
            chips: [],
            mcpItems: [{ previewId: "prev_1", server: "docs", kind: "prompt", name: "Review PR" }],
            problem: null,
            audios: [],
          },
        },
      });
    });
    expect(screen.getByText("Review PR")).toBeTruthy();
    const sendBtn = screen.getByRole("button", { name: "Send" }) as HTMLButtonElement;
    expect(sendBtn.disabled).toBe(false);
    await act(async () => {
      fireEvent.click(sendBtn);
    });
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
    expect(onSend).toHaveBeenCalledWith("Please use the attached prompt.", [], [], [], [{ previewId: "prev_1" }]);
  });

  it("shows MCP resources under @ and previews before attaching", async () => {
    ipcMock.listMcpResources.mockResolvedValueOnce([
      { server: "docs", uri: "file:///guide.md", name: "Guide", description: "Team guide", mimeType: "text/markdown" },
    ]);
    ipcMock.previewMcpResource.mockResolvedValueOnce({
      previewId: "prev_res_1",
      server: "docs",
      name: "Guide",
      text: "Hello from MCP resource",
      truncated: false,
    });
    const { box } = setup(3);
    type(box, "@gui");
    const opt = await screen.findByRole("option", { name: /Guide/ });
    fireEvent.click(opt);
    expect(await screen.findByText("Hello from MCP resource")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Attach" }));
    expect(screen.getByText("Guide")).toBeTruthy();
  });
});

// [0.7 fixes] What the box does late, or before any chat is open, belongs to one chat.
describe("the box's actions and the chat they are for", () => {
  const list = () => screen.findByRole("listbox", { name: "Actions and prompts" });
  const sent = vi.fn(async () => true);
  const ui = (chatId: number | null) => (
    <Composer busy={false} disabledReason={null} chatId={chatId} onSend={sent} onStop={() => undefined} />
  );
  const theBox = () => screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
  /** `newChat` as the store does it: the first screen's draft goes to chat 9. */
  const newChat = vi.fn(async () => {
    const { adoptNewChatDraft } = await import("../store/drafts");
    useApp.setState({ activeChatId: 9 });
    adoptNewChatDraft(9);
  });
  beforeEach(() => {
    vi.clearAllMocks();
    useApp.setState({ activeChatId: null, newChat });
  });
  afterEach(() => {
    cleanup();
    useApp.setState(INITIAL_APP, true);
  });

  /** Chooses the "/" list's row for `query` on the first screen. */
  async function chooseOnFirstScreen(query: string) {
    render(ui(null));
    type(theBox(), query);
    await list();
    fireEvent.keyDown(theBox(), { key: "Enter" });
    await waitFor(() => expect(newChat).toHaveBeenCalledTimes(1));
  }

  it("Add a folder… on the first screen makes the chat and approves the folder for it alone", async () => {
    await chooseOnFirstScreen("/folder");
    await waitFor(() => expect(ipcMock.approveFolder).toHaveBeenCalledTimes(1));
    expect(ipcMock.approveFolder).toHaveBeenCalledWith(9);
  });

  it("Tools… and Instructions… on the first screen open in the chat made for them", async () => {
    const { useHeader } = await import("../store/header");
    useHeader.setState({ toolsOpen: false, panelMounted: true });
    await chooseOnFirstScreen("/tools");
    await waitFor(() => expect(useHeader.getState().toolsOpen).toBe(true));
    cleanup();
    newChat.mockClear();
    useApp.setState({ activeChatId: null });
    const asked: unknown[] = [];
    const onAsk = (e: Event) => asked.push((e as CustomEvent<unknown>).detail);
    window.addEventListener("app:open-chat-instructions", onAsk);
    await chooseOnFirstScreen("/instructions");
    await waitFor(() => expect(asked).toEqual([9]));
    window.removeEventListener("app:open-chat-instructions", onAsk);
  });

  // [1.1.0 V5] The dialog opens on its Close, which the held key would press.
  it.each([
    ["the / list", "Enter"],
    ["the + menu", "Enter"],
    ["the + menu", " "],
  ])("Instructions… from %s stays open while the key that chose it (%j) is held", async (from, key) => {
    function Page() {
      const [open, setOpen] = useState(false);
      useEffect(() => {
        const onAsk = () => setOpen(true);
        window.addEventListener("app:open-chat-instructions", onAsk);
        return () => window.removeEventListener("app:open-chat-instructions", onAsk);
      }, []);
      return (
        <>
          {ui(3)}
          <SystemPromptDialog open={open} initial="" onOpenChange={setOpen} onSave={() => undefined} />
        </>
      );
    }
    render(<Page />);
    if (from === "the / list") {
      theBox().focus();
      type(theBox(), "/instructions");
      await list();
      fireEvent.keyDown(theBox(), { key });
    } else {
      fireEvent.keyDown(screen.getByRole("button", { name: "Add to this message" }), { key: "Enter" });
      fireEvent.keyDown(await screen.findByRole("menuitem", { name: "Instructions for this chat…" }), { key });
    }
    const dialog = await screen.findByRole("dialog");
    const close = within(dialog).getByRole("button", { name: "Close" });
    await waitFor(() => expect(document.activeElement).toBe(close));
    await waitFor(() => expect(fireEvent.keyDown(close, { key, repeat: true })).toBe(false));
    // A press of its own works.
    expect(fireEvent.keyDown(close, { key })).toBe(true);
  });

  it("the dialog for a prompt's blanks goes when another chat is opened, and writes nothing there", async () => {
    ipcMock.listSavedPrompts.mockResolvedValue([{ id: 1, name: "Letter", text: "Dear {name}" }] as never);
    const view = render(ui(3));
    type(theBox(), "/Letter");
    await screen.findByRole("option", { name: /Letter/ });
    fireEvent.keyDown(theBox(), { key: "Enter" });
    await screen.findByRole("dialog");
    view.rerender(ui(4));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(useDrafts.getState().byChat["4"]).toBeUndefined();
  });

  it("a prompt with instructions but no model starts its chat with the open chat's model", async () => {
    ipcMock.listSavedPrompts.mockResolvedValue([
      { id: "sp_1", name: "Letter", text: "Hi", modelRef: null, systemPrompt: "Be brief.", tools: null },
    ] as never);
    ipcMock.startChatWithPrompt.mockResolvedValue({ id: 9 });
    useApp.setState({
      runtime: null,
      detail: { chat: { id: 3, modelRef: "remote:1:m" } } as never,
      refreshChats: async () => undefined,
      openChat: async () => undefined,
    });
    render(ui(3));
    type(theBox(), "/Letter");
    await screen.findByRole("option", { name: /Letter/ });
    fireEvent.keyDown(theBox(), { key: "Enter" });
    await waitFor(() => expect(ipcMock.startChatWithPrompt).toHaveBeenCalledWith("sp_1", "remote:1:m"));
  });

  it("the / list's saved prompts load in React's strict mode too", async () => {
    ipcMock.listSavedPrompts.mockResolvedValue([{ id: 1, name: "Letter", text: "Hi" }] as never);
    const { StrictMode } = await import("react");
    render(<StrictMode>{ui(3)}</StrictMode>);
    type(theBox(), "/Letter");
    await screen.findByRole("option", { name: /Letter/ });
  });

  it("a preview whose dialog was closed does not open later, and leaves the next dialog usable", async () => {
    let answer: (p: unknown) => void = () => undefined;
    ipcMock.previewMcpPrompt.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    ipcMock.listMcpPrompts.mockResolvedValue([
      { server: "docs", name: "review", title: "Review", description: null, arguments: [{ name: "topic", required: true }] },
    ] as never);
    render(ui(3));
    const openDialog = async () => {
      type(theBox(), "/Review");
      await screen.findByRole("option", { name: /Review/ });
      fireEvent.keyDown(theBox(), { key: "Enter" });
      return screen.findByRole("dialog");
    };
    const dialog = await openDialog();
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "x" } });
    fireEvent.submit(dialog.querySelector("form")!);
    expect(ipcMock.previewMcpPrompt).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(dialog, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await openDialog();
    expect((screen.getByRole("dialog").querySelector("input") as HTMLInputElement).disabled).toBe(false);
    await act(async () => answer({ previewId: "p1", server: "docs", name: "review", text: "LATE", truncated: false }));
    expect(screen.queryByText("LATE")).toBeNull();
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("a suggestion goes after what is typed, and gives way to the next suggestion", () => {
    const compose = (detail: string) => act(() => void window.dispatchEvent(new CustomEvent("app:compose", { detail })));
    render(ui(3));
    compose("Research the web");
    compose("Summarise a file");
    expect(theBox().value).toBe("Summarise a file");
    type(theBox(), "A long message");
    compose("Research the web");
    expect(theBox().value).toBe("A long message\n\nResearch the web");
  });

  it("Enter that accepts an input method's word does not send (WebKit: keyCode 229, not composing)", () => {
    render(ui(3));
    type(theBox(), "にほん");
    fireEvent.keyDown(theBox(), { key: "Enter", keyCode: 229 });
    expect(sent).not.toHaveBeenCalled();
  });

  // [1.1.0 V6] What a held Enter chose can put the keyboard in the box, with words nobody has sent.
  it("a held Enter that chose a saved prompt writes it and sends nothing; a press of its own sends it", async () => {
    ipcMock.listSavedPrompts.mockResolvedValue([{ id: 1, name: "Summarise", text: "Summarise this:" }] as never);
    render(ui(3));
    type(theBox(), "/Summ");
    await screen.findByRole("option", { name: /Summarise/ });
    fireEvent.keyDown(theBox(), { key: "Enter" });
    await waitFor(() => expect(theBox().value).toBe("Summarise this:"));
    for (let i = 0; i < 3; i++) await act(async () => void fireEvent.keyDown(theBox(), { key: "Enter", repeat: true }));
    expect(sent).not.toHaveBeenCalled();
    // Nor a new line in it.
    expect(fireEvent.keyDown(theBox(), { key: "Enter", repeat: true })).toBe(false);
    fireEvent.keyUp(theBox(), { key: "Enter" });
    await act(async () => void fireEvent.keyDown(theBox(), { key: "Enter" }));
    expect(sent).toHaveBeenCalledTimes(1);
  });

  it("an audio file's words that come after another chat was opened go to the chat it is in", async () => {
    const { setDictateApi, useDictate } = await import("../store/dictate");
    let heard: (r: { text: string }) => void = () => undefined;
    setDictateApi({
      status: () => Promise.resolve({ offer: null, installed: { catalogId: "x", name: "x" }, downloadGroup: null }),
      transcribe: () => new Promise((resolve) => (heard = resolve)),
      cancel: () => Promise.resolve(),
      download: () => Promise.resolve("g1"),
    });
    try {
      const view = render(ui(3));
      type(theBox(), "Half a message");
      const file = new File([new Uint8Array(3)], "memo.mp3", { type: "audio/mpeg" });
      fireEvent.paste(theBox(), { clipboardData: { files: [file] } });
      fireEvent.click(await screen.findByRole("button", { name: "Turn into text" }));
      await waitFor(() => expect(useDictate.getState()).toBeTruthy());
      await act(async () => undefined);
      view.rerender(ui(4));
      type(theBox(), "Chat four");
      await act(async () => {
        await new Promise((r) => setTimeout(r, 20));
        heard({ text: "from the file" });
        await new Promise((r) => setTimeout(r, 20));
      });
      expect(theBox().value).toBe("Chat four");
      view.rerender(ui(3));
      expect(theBox().value).toBe("Half a message from the file");
      expect(screen.queryByText("memo.mp3")).toBeNull();
    } finally {
      setDictateApi(null);
      useDictate.setState({ status: null, notice: null });
    }
  });
});

// [1.1.0 V6] The "+" menu lists personas, and their blanks are asked for there too.
describe("personas in the + menu", () => {
  const ui = (chatId: number) => (
    <Composer busy={false} disabledReason={null} chatId={chatId} onSend={vi.fn(async () => true)} onStop={() => undefined} />
  );
  const theBox = () => screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
  const PLAIN = { id: "sp_p", name: "Summarise", text: "Summarise:", modelRef: null, systemPrompt: null, tools: null };
  const PERSONA = { id: "sp_r", name: "Reviewer", text: "Review this:", modelRef: null, systemPrompt: "Be brief.", tools: null };
  const LETTER = { id: "sp_l", name: "Letter writer", text: "Dear {name}", modelRef: null, systemPrompt: "Warmly.", tools: null };

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listSavedPrompts.mockResolvedValue([PLAIN, PERSONA, LETTER] as never);
    ipcMock.startChatWithPrompt.mockResolvedValue({ id: 9 });
    useApp.setState({
      activeChatId: 3,
      detail: null,
      runtime: null,
      refreshChats: async () => undefined,
      openChat: async (chatId) => useApp.setState({ activeChatId: chatId }),
    });
  });
  afterEach(() => {
    cleanup();
    useApp.setState(INITIAL_APP, true);
  });

  /** "+" opened, and its personas. */
  async function openPersonas() {
    await act(async () => {
      fireEvent.pointerDown(screen.getByRole("button", { name: "Add to this message" }), { button: 0, ctrlKey: false });
    });
    const sub = await screen.findByRole("menuitem", { name: "Start a persona" });
    await act(async () => void fireEvent.keyDown(sub, { key: "ArrowRight" }));
  }
  const pick = async (name: string) => {
    const item = await screen.findByRole("menuitem", { name });
    await act(async () => void fireEvent.click(item));
  };

  it("lists the personas and not the plain prompts, and starts the one chosen", async () => {
    render(ui(3));
    await openPersonas();
    await screen.findByRole("menuitem", { name: "Reviewer" });
    expect(screen.getByRole("menuitem", { name: "Letter writer" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Summarise" })).toBeNull();
    await pick("Reviewer");
    await waitFor(() => expect(ipcMock.startChatWithPrompt).toHaveBeenCalledExactlyOnceWith("sp_r", null));
    await waitFor(() => expect(useDrafts.getState().byChat["9"]?.text).toBe("Review this:"));
  });

  it("says where to make one when there is none", async () => {
    ipcMock.listSavedPrompts.mockResolvedValue([PLAIN] as never);
    render(ui(3));
    await openPersonas();
    expect(await screen.findByRole("menuitem", { name: PERSONA_WORDS.none })).toBeTruthy();
  });

  it("asks for a persona's blanks first, and writes them in the new chat only", async () => {
    render(ui(3));
    type(theBox(), "Half a message");
    await openPersonas();
    await pick("Letter writer");
    const dialog = await screen.findByRole("dialog");
    expect(ipcMock.startChatWithPrompt).not.toHaveBeenCalled();
    // The closing menu takes the keyboard back to its button: the dialog keeps it on its first field.
    await act(async () => void (await new Promise((r) => setTimeout(r, 50))));
    expect(document.activeElement).toBe(within(dialog).getByRole("textbox"));
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Ada" } });
    await act(async () => void fireEvent.click(within(dialog).getByRole("button", { name: "Start chat" })));
    await waitFor(() => expect(useDrafts.getState().byChat["9"]?.text).toBe("Dear Ada"));
    expect(useDrafts.getState().byChat["3"]?.text).toBe("Half a message");
    expect(ipcMock.startChatWithPrompt).toHaveBeenCalledTimes(1);
  });

  it("drops a persona's blanks when another chat is opened, and starts nothing", async () => {
    const view = render(ui(3));
    await openPersonas();
    await pick("Letter writer");
    await screen.findByRole("dialog");
    view.rerender(ui(4));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(ipcMock.startChatWithPrompt).not.toHaveBeenCalled();
    expect(useDrafts.getState().byChat["4"]).toBeUndefined();
  });
});

// [1.1.0 V6] A persona's words are written before the box of its chat is on screen. A box mounted
// with text starts with the caret before it, so what is typed or pasted next would go in front of
// the persona's words.
describe("the caret when a persona starts", () => {
  const WORDS = "Review this:";
  const PERSONA = { id: "sp_r", name: "Reviewer", text: WORDS, modelRef: null, systemPrompt: "Be brief.", tools: null };
  const theBox = () => screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
  /** The box of the persona's chat (9), mounted with its words already written, as the app mounts
   *  it for a chat that has no messages yet. */
  function mountNewChat() {
    editDraft(9, (d) => ({ ...d, text: WORDS }));
    render(<Composer busy={false} disabledReason={null} chatId={9} onSend={vi.fn(async () => true)} onStop={() => undefined} />);
    expect([theBox().selectionStart, theBox().value]).toEqual([0, WORDS]);
  }
  const caretAtTheEnd = () => expect([theBox().selectionStart, theBox().selectionEnd]).toEqual([WORDS.length, WORDS.length]);

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.startChatWithPrompt.mockResolvedValue({ id: 9 });
    useApp.setState({
      activeChatId: 3,
      detail: null,
      runtime: null,
      refreshChats: async () => undefined,
      openChat: async (chatId) => useApp.setState({ activeChatId: chatId }),
    });
  });
  afterEach(() => {
    cleanup();
    useApp.setState(INITIAL_APP, true);
  });

  it("is after the words, with the keyboard in the box", async () => {
    mountNewChat();
    await act(async () => void (await startPersona(PERSONA, WORDS)));
    await waitFor(() => expect(document.activeElement).toBe(theBox()));
    caretAtTheEnd();
  });

  it("is still after them when the question about the model gives the keyboard back", async () => {
    ipcMock.listModelOptions.mockResolvedValueOnce([{ ref: "local:/m/other.gguf", label: "other", source: "local" }] as never);
    // The app answers with the chat's model: the persona's own, which is listed.
    ipcMock.startChatWithPrompt.mockResolvedValue({ id: 9, modelRef: "local:/m/other.gguf" });
    let asked = false;
    useApp.setState({
      pickModel: async (_, opts) => {
        // The question takes the keyboard off the box, and leaves it on the page when it closes.
        await new Promise((r) => setTimeout(r, 50));
        (document.activeElement as HTMLElement).blur();
        asked = true;
        opts?.onChatSet?.();
      },
    });
    mountNewChat();
    await act(async () => void (await startPersona({ ...PERSONA, modelRef: "local:/m/other.gguf" }, WORDS)));
    await waitFor(() => expect(asked).toBe(true));
    await waitFor(() => expect(document.activeElement).toBe(theBox()));
    caretAtTheEnd();
  });
});

// [1.1.0 V7] The Enter that chooses in the "/" list may still be held when the keyboard comes to
// the box of the persona's chat.
describe("a held Enter that starts a persona", () => {
  const CLOUD = "remote:3:claude-opus-5-5";
  const PERSONA = { id: "sp_t", name: "Translator", text: "Translate into French:", modelRef: "remote:3:retired", systemPrompt: "Only the translation.", tools: null };
  const theBox = () => screen.getByRole("combobox", { name: "Message" }) as HTMLTextAreaElement;
  const onSend = vi.fn(async () => true);
  /** The open chat's box, as the app shows it: another chat has a box of its own. */
  function OpenChat() {
    const chatId = useApp((s) => s.activeChatId);
    return <Composer key={chatId} busy={false} disabledReason={null} chatId={chatId} onSend={onSend} onStop={() => undefined} />;
  }

  beforeEach(() => {
    vi.clearAllMocks();
    ipcMock.listSavedPrompts.mockResolvedValue([PERSONA] as never);
    ipcMock.listModelOptions.mockResolvedValueOnce([{ ref: CLOUD, label: "Claude Opus 5.5 · Anthropic", source: "provider", place: "internet" }] as never);
    ipcMock.startChatWithPrompt.mockResolvedValue({ id: 9, modelRef: CLOUD });
    useApp.setState({
      activeChatId: 3,
      detail: null,
      runtime: null,
      refreshChats: async () => undefined,
      openChat: async (chatId) => useApp.setState({ activeChatId: chatId }),
    });
  });
  afterEach(() => {
    cleanup();
    useApp.setState(INITIAL_APP, true);
  });

  it("does not send its words by repeating; the next press does", async () => {
    render(<OpenChat />);
    type(theBox(), "/Translator");
    await screen.findByRole("option", { name: /Translator/ });
    fireEvent.keyDown(theBox(), { key: "Enter" });
    await waitFor(() => expect(theBox().value).toBe(PERSONA.text));
    await waitFor(() => expect(document.activeElement).toBe(theBox()));
    // Nor does it write a new line.
    for (let i = 0; i < 4; i++) expect(fireEvent.keyDown(theBox(), { key: "Enter", repeat: true })).toBe(false);
    expect(onSend).not.toHaveBeenCalled();
    // The person can still read which model the chat has, and where that one runs.
    expect(useApp.getState().error?.message).toContain("Claude Opus 5.5 · Anthropic, which runs in the cloud");
    await act(async () => void fireEvent.keyDown(theBox(), { key: "Enter" }));
    expect(onSend).toHaveBeenCalledExactlyOnceWith(PERSONA.text, [], [], []);
  });
});
