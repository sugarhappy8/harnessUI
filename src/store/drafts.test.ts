// [0.3.0 F3] What is written in the message box belongs to its chat: each chat has its own
// draft, the first screen (no chat open) has one for the chat that is made next, and a change
// that arrives late (a file still being read, the app's answer to a send) finds the draft it
// was meant for, wherever it is by then.
import { beforeEach, describe, expect, it } from "vitest";
import {
  adoptNewChatDraft,
  draftOf,
  dropDraft,
  editDraft,
  editDraftById,
  holdDraft,
  NO_DRAFT,
  releaseDraft,
  useDrafts,
} from "./drafts";

const picture = { mime: "image/png", fileName: "shot.png", data: "iVBORw0KGgo" };
const file = { fileName: "notes.txt", data: "bm90ZXM=" };
const chip = { label: "calc.py", kind: "file", input: { path: "/w/calc.py" } };

/** The chats (and "new") that have a draft stored. */
const stored = () => Object.keys(useDrafts.getState().byChat);

beforeEach(() => {
  useDrafts.setState({ byChat: {} });
});

describe("drafts", () => {
  it("keeps what is written in each chat apart", () => {
    editDraft(1, (d) => ({ ...d, text: "for the first chat", images: [picture] }));
    editDraft(2, (d) => ({ ...d, text: "for the second" }));
    editDraft(null, (d) => ({ ...d, text: "for a new chat" }));
    expect(draftOf(1)).toMatchObject({ text: "for the first chat", images: [picture] });
    expect(draftOf(2)).toMatchObject({ text: "for the second", images: [] });
    expect(draftOf(null)).toMatchObject({ text: "for a new chat" });
    // A change builds on what the chat already had.
    editDraft(1, (d) => ({ ...d, text: `${d.text}, continued` }));
    expect(draftOf(1)).toMatchObject({ text: "for the first chat, continued", images: [picture] });
    expect(draftOf(2).text).toBe("for the second");
  });

  it("has nothing for a chat nobody wrote in, and reading stores nothing", () => {
    expect(draftOf(7)).toBe(NO_DRAFT);
    expect(draftOf(null)).toBe(NO_DRAFT);
    expect(NO_DRAFT).toMatchObject({ text: "", images: [], documents: [], chips: [], problem: null });
    expect(useDrafts.getState().byChat).toEqual({});
  });

  it("gives what was written before a chat had an id to the chat made for it", () => {
    const id = editDraft(null, (d) => ({ ...d, text: "written on the first screen" }));
    editDraft(3, (d) => ({ ...d, text: "another chat's" }));
    adoptNewChatDraft(9);
    expect(draftOf(9)).toMatchObject({ id, text: "written on the first screen" });
    expect(draftOf(null)).toBe(NO_DRAFT);
    expect(draftOf(3).text).toBe("another chat's");
    // With nothing written, a new chat starts empty and nothing is stored for it.
    adoptNewChatDraft(10);
    expect(draftOf(10)).toBe(NO_DRAFT);
  });

  it("finds a draft by its id after it moved to its chat, and keeps the id through changes", () => {
    const id = editDraft(null, (d) => ({ ...d, text: "look at this" }));
    expect(editDraft(null, (d) => ({ ...d, text: "look at this picture" }))).toBe(id);
    // A picture dropped on the first screen is still being read when the chat is made.
    adoptNewChatDraft(9);
    editDraftById(id, (d) => ({ ...d, images: [...d.images, picture] }));
    expect(draftOf(9)).toMatchObject({ id, text: "look at this picture", images: [picture] });
    expect(draftOf(null)).toBe(NO_DRAFT);
    // A change that gives back an object of its own (no id) keeps the draft's id.
    editDraftById(id, () => ({ ...NO_DRAFT, text: "next" }));
    expect(draftOf(9)).toMatchObject({ id, text: "next", images: [] });
    // Another chat's draft is another draft.
    expect(editDraft(4, (d) => d)).not.toBe(id);
  });

  it("forgets a deleted chat's draft; a late change for it goes nowhere", () => {
    const id = editDraft(5, (d) => ({ ...d, text: "half a message", images: [picture] }));
    editDraft(6, (d) => ({ ...d, text: "kept" }));
    dropDraft(5);
    expect(draftOf(5)).toBe(NO_DRAFT);
    editDraftById(id, (d) => ({ ...d, images: [...d.images, picture] }));
    expect(draftOf(5)).toBe(NO_DRAFT);
    expect(Object.keys(useDrafts.getState().byChat)).toEqual(["6"]);
    expect(draftOf(6).text).toBe("kept");
  });
});

// [fix round 1] A long session opens many chats. A chat's entry goes once nothing is written
// or attached in its box, so the store holds only the drafts that have something in them.
describe("a draft with nothing in it", () => {
  it("is forgotten once the text is deleted and everything attached is removed", () => {
    editDraft(1, (d) => ({ ...d, text: "half a message" }));
    expect(stored()).toEqual(["1"]);
    editDraft(1, (d) => ({ ...d, text: "" }));
    expect(stored()).toEqual([]);
    expect(draftOf(1)).toBe(NO_DRAFT);
    // A picture, a file or a mention alone keeps it; without them it goes.
    for (const part of [{ images: [picture] }, { documents: [file] }, { chips: [chip] }]) {
      editDraft(2, (d) => ({ ...d, ...part }));
      expect(stored()).toEqual(["2"]);
      editDraft(2, (d) => ({ ...d, images: [], documents: [], chips: [] }));
      expect(stored()).toEqual([]);
    }
    // A change that leaves an unwritten chat with nothing stores nothing.
    editDraft(3, (d) => ({ ...d, problem: null }));
    expect(stored()).toEqual([]);
  });

  // [0.4.0 B2] An audio file waiting for *Turn into text* keeps the draft too.
  it("stays while an audio file is attached, and goes once it is turned into text", () => {
    expect(NO_DRAFT.audios).toEqual([]);
    const audio = { id: 1, fileName: "memo.mp3", file: new File(["x"], "memo.mp3", { type: "audio/mpeg" }) };
    editDraft(4, (d) => ({ ...d, audios: [audio] }));
    expect(stored()).toEqual(["4"]);
    expect(draftOf(4).audios).toEqual([audio]);
    editDraft(4, (d) => ({ ...d, audios: [] }));
    expect(stored()).toEqual([]);
  });

  it("stays while it says why a file was not taken", () => {
    editDraft(1, (d) => ({ ...d, problem: "old-scan.bmp is not a PNG, JPEG, GIF or WebP image." }));
    expect(stored()).toEqual(["1"]);
    expect(draftOf(1).problem).toBe("old-scan.bmp is not a PNG, JPEG, GIF or WebP image.");
    editDraft(1, (d) => ({ ...d, problem: null }));
    expect(stored()).toEqual([]);
  });

  it("stays while a file is still being read for it, and takes the file", () => {
    // A picture is dropped on an empty box: the draft is held until it is read.
    const id = holdDraft(3);
    expect(stored()).toEqual(["3"]);
    // Text typed and deleted meanwhile does not lose it.
    editDraft(3, (d) => ({ ...d, text: "a" }));
    editDraft(3, (d) => ({ ...d, text: "" }));
    expect(stored()).toEqual(["3"]);
    editDraftById(id, (d) => ({ ...d, images: [picture] }));
    releaseDraft(id);
    expect(draftOf(3)).toMatchObject({ id, images: [picture] });
    // A read that brought nothing leaves nothing behind.
    const none = holdDraft(4);
    expect(stored()).toEqual(["3", "4"]);
    releaseDraft(none);
    expect(stored()).toEqual(["3"]);
  });

  it("stays until every file on its way to it is read", () => {
    const first = holdDraft(5);
    const second = holdDraft(5);
    expect(second).toBe(first);
    releaseDraft(first);
    expect(stored()).toEqual(["5"]);
    editDraftById(second, (d) => ({ ...d, documents: [file] }));
    editDraftById(second, (d) => ({ ...d, documents: [] }));
    expect(stored()).toEqual(["5"]);
    releaseDraft(second);
    expect(stored()).toEqual([]);
  });

  it("held on the first screen, goes to the chat made there and still takes its file", () => {
    const id = holdDraft(null);
    adoptNewChatDraft(9);
    expect(stored()).toEqual(["9"]);
    editDraftById(id, (d) => ({ ...d, images: [picture] }));
    releaseDraft(id);
    expect(draftOf(9)).toMatchObject({ id, images: [picture] });
    expect(draftOf(null)).toBe(NO_DRAFT);
  });

  it("held for a chat that is then deleted, is gone for good", () => {
    const id = holdDraft(6);
    dropDraft(6);
    editDraftById(id, (d) => ({ ...d, images: [picture] }));
    releaseDraft(id);
    expect(stored()).toEqual([]);
  });
});
