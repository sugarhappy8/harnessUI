// [0.3.0 F3] What is written in the message box belongs to its chat: each chat has its own
// draft, the first screen (no chat open) has one for the chat that is made next, and a change
// that arrives late (a file still being read, the app's answer to a send) finds the draft it
// was meant for, wherever it is by then.
import { beforeEach, describe, expect, it } from "vitest";
import { adoptNewChatDraft, draftOf, dropDraft, editDraft, editDraftById, NO_DRAFT, useDrafts } from "./drafts";

const picture = { mime: "image/png", fileName: "shot.png", data: "iVBORw0KGgo" };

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
