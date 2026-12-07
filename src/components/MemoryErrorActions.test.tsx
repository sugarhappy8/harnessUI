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
  it("offers Model settings, Summarise and continue, and Start a new chat when the chat is too long", () => {
    for (const code of ["context_full", "context_overflow"]) {
      actions(code);
      expect(names()).toEqual(["Model settings", "Summarise and continue in a new chat", "Start a new chat"]);
      cleanup();
    }
  });

  it("offers the same for a model on an endpoint, without Model settings", () => {
    actions("context_full", { localPath: null });
    expect(names()).toEqual(["Summarise and continue in a new chat", "Start a new chat"]);
  });

  it("offers to carry on only from the newest message with the error", () => {
    actions("context_full", { newest: false });
    expect(names()).toEqual(["Model settings", "Start a new chat"]);
  });

  it("offers Choose tools for tools that do not fit, and Edit pinned instructions for pins that do not", () => {
    actions("tools_do_not_fit");
    expect(names()).toEqual(["Model settings", "Choose tools"]);
    cleanup();
    actions("pinned_do_not_fit", { localPath: null });
    expect(names()).toEqual(["Edit pinned instructions"]);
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

  it("Choose tools clicks the header's Tools button", () => {
    const tools = vi.fn();
    render(
      <header>
        <button type="button" title="Tools for this chat" onClick={tools}>
          Tools
        </button>
      </header>,
    );
    actions("tools_do_not_fit");
    fireEvent.click(screen.getByRole("button", { name: "Choose tools" }));
    expect(tools).toHaveBeenCalledTimes(1);
  });

  it("Edit pinned instructions opens the Context tab", () => {
    actions("pinned_do_not_fit");
    fireEvent.click(screen.getByRole("button", { name: "Edit pinned instructions" }));
    expect(openWorkbench).toHaveBeenCalledWith("context");
  });
});
