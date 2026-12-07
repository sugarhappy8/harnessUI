import { beforeEach, describe, expect, it, vi } from "vitest";

const ipcMock = vi.hoisted(() => ({
  listToolTitles: vi.fn<() => Promise<{ exposed: string; title: string }[]>>(),
}));
vi.mock("./ipc", () => ipcMock);

const { useToolTitles } = await import("./toolTitles");

describe("the titles MCP servers gave their tools (0.4.0 A2)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useToolTitles.setState({ titles: {} });
  });

  it("fills the map from the app's list", async () => {
    ipcMock.listToolTitles.mockResolvedValue([{ exposed: "gh__create_issue", title: "Create an issue" }]);
    await useToolTitles.getState().refresh();
    expect(useToolTitles.getState().titles).toEqual({ gh__create_issue: "Create an issue" });
  });

  it("keeps what it knew when the app cannot answer", async () => {
    useToolTitles.setState({ titles: { a__b: "Known" } });
    ipcMock.listToolTitles.mockRejectedValue(new Error("no"));
    await useToolTitles.getState().refresh();
    expect(useToolTitles.getState().titles).toEqual({ a__b: "Known" });
  });

  it("makes one request for calls made while one is in flight", async () => {
    let done: (v: { exposed: string; title: string }[]) => void = () => {};
    ipcMock.listToolTitles.mockReturnValue(new Promise((r) => (done = r)));
    const a = useToolTitles.getState().refresh();
    const b = useToolTitles.getState().refresh();
    done([]);
    await Promise.all([a, b]);
    expect(ipcMock.listToolTitles).toHaveBeenCalledTimes(1);
  });

  it("asks again after a call that threw at once", async () => {
    ipcMock.listToolTitles.mockImplementationOnce(() => {
      throw new Error("sync");
    });
    await useToolTitles.getState().refresh();
    ipcMock.listToolTitles.mockResolvedValue([{ exposed: "a__b", title: "Later" }]);
    await useToolTitles.getState().refresh();
    expect(ipcMock.listToolTitles).toHaveBeenCalledTimes(2);
    expect(useToolTitles.getState().titles).toEqual({ a__b: "Later" });
  });
});
