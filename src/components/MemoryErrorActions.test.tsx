// [0.4.0 A3] The buttons under a memory error: which show for which error, and what they do.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("../lib/ipc", () => ({ isTauri: () => false }));

const { useApp } = await import("../store/app");
const { MemoryErrorActions } = await import("./MemoryErrorActions");

const names = () => screen.queryAllByRole("button").map((b) => b.textContent?.trim());

const continueInNewChat = vi.fn(async () => undefined);
const newChat = vi.fn(async () => undefined);
const openWorkbench = vi.fn();

beforeEach(() => {
  continueInNewChat.mockClear();
  newChat.mockClear();
  openWorkbench.mockClear();
  useApp.setState({ carrying: null, continueInNewChat, newChat, openWorkbench, error: null });
});
afterEach(cleanup);

function actions(code: string, over: Partial<Parameters<typeof MemoryErrorActions>[0]> = {}) {
  return render(<MemoryErrorActions code={code} chatId={4} localPath="/models/a.gguf" newest {...over} />);
}

describe("MemoryErrorActions", () => {
  it("offers Summarise and continue, Start a new chat and Model settings when the chat is too long", () => {
    // B3: the step that keeps the work going comes first, then the two links, Model settings last.
    for (const code of ["context_full", "context_overflow"]) {
      actions(code);
      expect(names()).toEqual(["Summarise and continue in a new chat", "Start a new chat", "Model settings"]);
      cleanup();
    }
  });

  it("offers the same for a model on an endpoint, without Model settings", () => {
    actions("context_full", { localPath: null });
    expect(names()).toEqual(["Summarise and continue in a new chat", "Start a new chat"]);
  });

  it("offers to carry on only from the newest message with the error", () => {
    actions("context_full", { newest: false });
    // B3: Model settings comes last.
    expect(names()).toEqual(["Start a new chat", "Model settings"]);
  });

  it("offers Choose tools for tools that do not fit, and Edit pinned instructions for pins that do not", () => {
    actions("tools_do_not_fit");
    // B3: Model settings comes last.
    expect(names()).toEqual(["Choose tools", "Model settings"]);
    cleanup();
    actions("pinned_do_not_fit", { localPath: null });
    expect(names()).toEqual(["Edit pinned instructions"]);
  });

  it("B3: Summarise is the main button; Start a new chat and Model settings are links", () => {
    actions("context_full");
    const summarise = screen.getByRole("button", { name: "Summarise and continue in a new chat" });
    expect(summarise.classList.contains("btn-primary")).toBe(true);
    for (const name of ["Start a new chat", "Model settings"]) {
      const link = screen.getByRole("button", { name });
      // A link's look: underlined text with no border and no fill of its own.
      expect(link.classList.contains("underline"), `${name} is underlined`).toBe(true);
      expect(link.classList.contains("btn-primary"), `${name} is not a main button`).toBe(false);
      expect(link.classList.contains("border"), `${name} has no border`).toBe(false);
    }
    // Only one main button, and Model settings keeps its icon.
    expect(document.querySelectorAll(".btn-primary")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Model settings" }).querySelector("svg")).toBeTruthy();
    // The other choices are links as well, and there is no main button when nothing can carry on.
    cleanup();
    actions("tools_do_not_fit");
    expect(document.querySelectorAll(".btn-primary")).toHaveLength(0);
    expect(screen.getByRole("button", { name: "Choose tools" }).classList.contains("underline")).toBe(true);
    cleanup();
    actions("pinned_do_not_fit");
    expect(document.querySelectorAll(".btn-primary")).toHaveLength(0);
    expect(screen.getByRole("button", { name: "Edit pinned instructions" }).classList.contains("underline")).toBe(true);
    cleanup();
    actions("context_full", { newest: false });
    expect(document.querySelectorAll(".btn-primary")).toHaveLength(0);
    // With no button first, the first link's words line up with the notice's text (the row is pulled
    // back by the link's padding); with Summarise first, the button's edge is what lines up.
    const row = () => document.querySelector("[data-memory-actions]") as HTMLElement;
    expect(row().classList.contains("-ml-2")).toBe(true);
    cleanup();
    actions("context_full");
    expect(row().classList.contains("-ml-2")).toBe(false);
  });

  it("B3: with main off, Summarise is a secondary button and still works", () => {
    actions("context_full", { main: false });
    const summarise = screen.getByRole("button", { name: "Summarise and continue in a new chat" });
    expect(summarise.classList.contains("btn-primary")).toBe(false);
    expect(summarise.classList.contains("border")).toBe(true);
    expect(summarise.classList.contains("underline")).toBe(false);
    expect(document.querySelectorAll(".btn-primary")).toHaveLength(0);
    // Same place in the row, same words and same click.
    expect(names()).toEqual(["Summarise and continue in a new chat", "Start a new chat", "Model settings"]);
    fireEvent.click(summarise);
    expect(continueInNewChat).toHaveBeenCalledWith(4);
  });

  it("Summarise and continue asks the store to carry this chat over", () => {
    actions("context_full");
    fireEvent.click(screen.getByRole("button", { name: "Summarise and continue in a new chat" }));
    expect(continueInNewChat).toHaveBeenCalledWith(4);
  });

  it("Start a new chat makes one", () => {
    actions("context_overflow");
    fireEvent.click(screen.getByRole("button", { name: "Start a new chat" }));
    expect(newChat).toHaveBeenCalledTimes(1);
  });

  it("says Summarising… and is off while this chat is being carried over", () => {
    useApp.setState({ carrying: 4 });
    actions("context_full");
    const busy = screen.getByRole("button", { name: "Summarising…" }) as HTMLButtonElement;
    expect(busy.disabled).toBe(true);
    expect(busy.getAttribute("aria-busy")).toBe("true");
    expect((screen.getByRole("button", { name: "Start a new chat" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(busy);
    expect(continueInNewChat).not.toHaveBeenCalled();
  });

  it("is off, with its own words, while another chat is being carried over", () => {
    useApp.setState({ carrying: 9 });
    actions("context_full");
    const button = screen.getByRole("button", { name: "Summarise and continue in a new chat" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    expect(button.getAttribute("aria-busy")).toBe("false");
  });

  it("Choose tools opens the Tools panel through the header store", async () => {
    const { useHeader } = await import("../store/header");
    useHeader.setState({ panelMounted: true, toolsOpen: false });
    try {
      actions("tools_do_not_fit");
      fireEvent.click(screen.getByRole("button", { name: "Choose tools" }));
      expect(useHeader.getState().toolsOpen).toBe(true);
    } finally {
      useHeader.setState({ panelMounted: false, toolsOpen: false });
    }
  });

  it("Edit pinned instructions opens the Context tab", () => {
    actions("pinned_do_not_fit");
    fireEvent.click(screen.getByRole("button", { name: "Edit pinned instructions" }));
    expect(openWorkbench).toHaveBeenCalledWith("context");
  });
});
