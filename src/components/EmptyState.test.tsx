// [0.7.0 B10] Tests for unified EmptyState and Starters (folder picker flow, model card visibility).
import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { EmptyState } from "./EmptyState";
import { Starters } from "./Starters";
import { EMPTY, STARTERS } from "../lib/words";
import * as ipc from "../lib/ipc";
import { useApp } from "../store/app";

vi.mock("../lib/ipc", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/ipc")>();
  return {
    ...actual,
    listApprovedFolders: vi.fn(async () => []),
    approveFolder: vi.fn(async () => null),
  };
});

describe("EmptyState & Starters (0.7.0 B10)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useApp.setState({
      activeChatId: null,
      detail: null,
      runtime: { state: "stopped", modelPath: null, backend: null, nCtx: null, ctxSource: null } as never,
      modelOptions: [],
    });
  });

  it("shows the unified greeting and hides the model card once a model is ready or loading", () => {
    const { rerender, container } = render(<EmptyState />);
    expect(screen.getByRole("heading", { name: EMPTY.greeting })).toBeTruthy();
    expect(container.querySelector("[data-empty-model-card]")).not.toBeNull();

    useApp.setState({
      runtime: { state: "ready", modelPath: "/m.gguf", backend: "metal", nCtx: 8192, ctxSource: "default" } as never,
    });
    rerender(<EmptyState />);
    expect(container.querySelector("[data-empty-model-card]")).toBeNull();
  });

  it("leaves the model card to the one under it that is about the chat's own model: always for a failed load, in a narrow chat for Load it", () => {
    const { rerender, container } = render(<EmptyState gate="failed" />);
    expect(container.querySelector("h1")?.textContent).toBe(EMPTY.greeting);
    expect(container.querySelector("[data-empty-model-card]")).toBeNull();
    const card = () => container.querySelector("[data-empty-model-card]") as HTMLElement;
    rerender(<EmptyState gate="notLoaded" />);
    expect(card().className).toContain("@max-[26rem]/empty:hidden");
    rerender(<EmptyState />);
    expect(card().className).not.toContain("hidden");
    // Its drawing goes in a chat too narrow for it beside the words.
    expect(card().querySelector("[data-scene]")?.parentElement?.className).toContain("@max-[26rem]/empty:hidden");
  });

  it("marks folder starters with Needs a folder and opens the picker for the new chat", async () => {
    const composed: string[] = [];
    const onCompose = (e: Event) => composed.push((e as CustomEvent<string>).detail);
    window.addEventListener("app:compose", onCompose);

    const newChat = vi.fn(async () => {
      useApp.setState({ activeChatId: 42 });
    });
    const openChat = vi.fn(async () => undefined);
    useApp.setState({ newChat, openChat } as never);
    vi.mocked(ipc.listApprovedFolders).mockResolvedValue([]);
    vi.mocked(ipc.approveFolder).mockResolvedValue({
      id: 1,
      path: "/work/demo",
      chatId: 42,
      projectId: null,
      projectName: null,
    });

    render(<Starters />);
    expect(screen.getAllByText(EMPTY.needsFolder)).toHaveLength(2);

    fireEvent.click(screen.getByRole("button", { name: new RegExp(STARTERS[0].title) }));
    await waitFor(() => {
      expect(ipc.approveFolder).toHaveBeenCalledWith(42);
      expect(composed).toEqual([STARTERS[0].text]);
    });

    // Cancelling the picker leaves the box empty.
    composed.length = 0;
    vi.mocked(ipc.approveFolder).mockResolvedValue(null);
    fireEvent.click(screen.getByRole("button", { name: new RegExp(STARTERS[1].title) }));
    await waitFor(() => expect(ipc.approveFolder).toHaveBeenCalledTimes(2));
    expect(composed).toEqual([]);

    window.removeEventListener("app:compose", onCompose);
  });
});
