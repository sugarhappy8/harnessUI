import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { GitInfo } from "../lib/types";

let now: GitInfo;
const ipcMock = vi.hoisted(() => ({
  gitInfo: vi.fn<() => Promise<GitInfo>>(),
  setGitToken: vi.fn<(host: string, token: string) => Promise<void>>(),
  removeGitToken: vi.fn<(host: string) => Promise<void>>(),
  setGitIdentity: vi.fn(async () => undefined),
}));
vi.mock("../lib/ipc", () => ipcMock);

const { GitSettings } = await import("./GitSettings");

const field = (name: string) => screen.getByLabelText(name) as HTMLInputElement;
const type = (name: string, value: string) => fireEvent.change(field(name), { target: { value } });

describe("GitSettings: a name and email not saved yet", () => {
  beforeEach(() => {
    now = { tokenHosts: ["gitlab.com"], identity: { name: "Old", email: "old@example.com" }, notice: null, backend: "libgit2" } as unknown as GitInfo;
    ipcMock.gitInfo.mockImplementation(async () => now);
    ipcMock.setGitToken.mockImplementation(async (host) => {
      now = { ...now, tokenHosts: [...now.tokenHosts, host] };
    });
    ipcMock.removeGitToken.mockImplementation(async (host) => {
      now = { ...now, tokenHosts: now.tokenHosts.filter((h) => h !== host) };
    });
  });
  afterEach(cleanup);

  it("stay in their boxes when a token is saved or removed", async () => {
    await act(async () => {
      render(<GitSettings />);
    });
    expect(field("Name").value).toBe("Old");
    type("Name", "New Name");
    type("Email", "new@example.com");
    type("Host", "github.com");
    type("Token", "t0ken");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save token" }));
    });
    expect(screen.getByText("github.com")).toBeTruthy();
    expect(field("Name").value).toBe("New Name");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove the token for gitlab.com" }));
    });
    expect(screen.queryByText("gitlab.com")).toBeNull();
    expect(field("Name").value).toBe("New Name");
    expect(field("Email").value).toBe("new@example.com");
  });
});
