import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import type { NetworkContactDto } from "../lib/types";
import { NETWORK_CONTACTS } from "../lib/words";

const listNetworkContactsMock = vi.fn<() => Promise<NetworkContactDto[]>>();
vi.mock("../lib/ipc", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/ipc")>();
  return {
    ...actual,
    listNetworkContacts: () => listNetworkContactsMock(),
  };
});

const { NetworkContacts } = await import("./NetworkContacts");

describe("NetworkContacts (0.6.0 E6.4)", () => {
  afterEach(() => {
    cleanup();
    listNetworkContactsMock.mockReset();
  });

  it("lists contacts newest first with the reason in plain words", async () => {
    const now = Date.now();
    listNetworkContactsMock.mockResolvedValue([
      {
        atMs: now - 120_000,
        reason: "ModelSearchAndDownload",
        scheme: "https",
        host: "huggingface.co",
        port: 443,
        count: 3,
      },
      {
        atMs: now - 600_000,
        reason: "UpdateCheck",
        scheme: "https",
        host: "github.com",
        port: 443,
        count: 1,
      },
    ]);
    await act(async () => {
      render(<NetworkContacts />);
    });
    const rows = screen.getAllByRole("row").slice(1);
    expect(rows).toHaveLength(2);
    expect(within(rows[0]!).getByText(NETWORK_CONTACTS.reason.ModelSearchAndDownload!)).toBeTruthy();
    expect(within(rows[0]!).getByText("https://huggingface.co")).toBeTruthy();
    expect(within(rows[0]!).getByText("×3")).toBeTruthy();
    expect(within(rows[0]!).getByText("2 minutes ago")).toBeTruthy();
    expect(within(rows[1]!).getByText(NETWORK_CONTACTS.reason.UpdateCheck!)).toBeTruthy();
    expect(within(rows[1]!).getByText("https://github.com")).toBeTruthy();
    expect(within(rows[1]!).queryByText("×1")).toBeNull();
  });

  it("says nothing has left the computer when the list is empty", async () => {
    listNetworkContactsMock.mockResolvedValue([]);
    await act(async () => {
      render(<NetworkContacts />);
    });
    expect(screen.getByText(NETWORK_CONTACTS.empty)).toBeTruthy();
    expect(screen.queryByRole("table")).toBeNull();
  });

  it("names what the list does not cover", async () => {
    listNetworkContactsMock.mockResolvedValue([]);
    await act(async () => {
      render(<NetworkContacts />);
    });
    const note = screen.getByText(NETWORK_CONTACTS.outside);
    expect(note.textContent).toContain("browser");
    expect(note.textContent).toContain("git");
    expect(note.textContent).toContain("MCP");
    expect(note.textContent).toContain("terminal");
  });
});
