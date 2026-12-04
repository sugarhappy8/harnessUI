import { afterEach, describe, expect, it, vi } from "vitest";
import { confirmBox } from "./confirm";

// In the app, tauri-plugin-dialog replaces window.confirm with an async function: it returns a
// Promise of the answer, and a Promise is truthy whatever the answer is. A browser (and the
// tests' jsdom) returns the answer itself.
describe("confirmBox", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("is false when the app's box is answered Cancel (a Promise of false)", async () => {
    const confirm = vi.spyOn(window, "confirm").mockResolvedValue(false);
    await expect(confirmBox("Delete it?")).resolves.toBe(false);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(confirm).toHaveBeenCalledWith("Delete it?");
  });

  it("is true when the app's box is answered OK (a Promise of true)", async () => {
    vi.spyOn(window, "confirm").mockResolvedValue(true);
    await expect(confirmBox("Delete it?")).resolves.toBe(true);
  });

  it("is true for a plain true, as a browser answers", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(true);
    await expect(confirmBox("Delete it?")).resolves.toBe(true);
  });

  it("is false for a plain false", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(false);
    await expect(confirmBox("Delete it?")).resolves.toBe(false);
  });

  it("is false when the box could not be shown (the call rejects)", async () => {
    vi.spyOn(window, "confirm").mockRejectedValue(new Error("dialog.message not allowed"));
    await expect(confirmBox("Delete it?")).resolves.toBe(false);
  });

  it("is false for an answer that is not exactly true", async () => {
    vi.spyOn(window, "confirm").mockResolvedValue("Ok" as never);
    await expect(confirmBox("Delete it?")).resolves.toBe(false);
  });
});
