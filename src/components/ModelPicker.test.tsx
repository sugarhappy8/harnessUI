import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;

vi.mock("../lib/ipc", () => ({ isTauri: () => false }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const { ModelPicker } = await import("./ModelPicker");
const { useApp } = await import("../store/app");

async function openMenu() {
  await act(async () => {
    render(<ModelPicker />);
  });
  await act(async () => {
    fireEvent.keyDown(screen.getByRole("button", { name: "Model for this chat" }), { key: "Enter" });
  });
}

describe("ModelPicker: a gear on each local model", () => {
  const pickModel = vi.fn(async () => undefined);
  beforeEach(() => {
    vi.clearAllMocks();
    useApp.setState({
      detail: null,
      pickModel,
      refreshModelOptions: async () => undefined,
      modelOptions: [
        { ref: "local:/models/b.gguf", label: "b.gguf", source: "local", contextLength: null },
        { ref: "provider:1:x", label: "x", source: "provider", contextLength: null },
      ],
    });
  });
  afterEach(cleanup);

  it("opens Settings for this model from the gear, without picking the model", async () => {
    const opened = vi.fn();
    window.addEventListener("app:open-model-settings", opened);
    await openMenu();
    const gears = screen.getAllByRole("menuitem", { name: /^Settings for this model/ });
    expect(gears).toHaveLength(1);
    expect(gears[0]?.getAttribute("aria-label")).toBe("Settings for this model: b.gguf");
    await act(async () => {
      fireEvent.click(gears[0] as HTMLElement);
    });
    expect((opened.mock.calls[0]?.[0] as CustomEvent).detail).toBe("/models/b.gguf");
    expect(pickModel).not.toHaveBeenCalled();
    window.removeEventListener("app:open-model-settings", opened);
  });

  // [0.3.0 F7] The header's "Choose another model" (after a load that cannot work) opens this menu.
  it("opens when the header asks for another model, and reads the list again", async () => {
    const refresh = vi.fn(async () => undefined);
    useApp.setState({ refreshModelOptions: refresh });
    await act(async () => {
      render(<ModelPicker />);
    });
    expect(screen.queryByRole("menu")).toBeNull();
    refresh.mockClear();
    await act(async () => {
      window.dispatchEvent(new Event("app:choose-model"));
    });
    expect(screen.getByRole("menu")).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "b.gguf" })).toBeTruthy();
    expect(refresh).toHaveBeenCalledTimes(1);
    // It closes as it does after a click on its own button.
    await act(async () => {
      fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  // [0.3.0 F7] A file the app refused is on the list afterwards, dimmed: the list is read again
  // once the pick is over, so the header and the menu say so without the menu being reopened.
  it("reads the list again after Open a GGUF file…, whether the file loaded or was refused", async () => {
    const refresh = vi.fn(async () => undefined);
    const openModelFile = vi.fn(async () => undefined);
    useApp.setState({ refreshModelOptions: refresh, openModelFile });
    await openMenu();
    refresh.mockClear();
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: "Open a GGUF file…" }));
    });
    expect(openModelFile).toHaveBeenCalledTimes(1);
    expect(refresh).toHaveBeenCalledTimes(1);
  });

  it("keeps room for about 12 characters of the model's name, with the whole name as its tooltip (header-layout)", async () => {
    const name = "Qwen3-Coder-30B-A3B-Instruct-UD-Q4_K_XL.gguf";
    useApp.setState({
      detail: {
        chat: {
          id: 1,
          title: "t",
          modelRef: `local:/models/${name}`,
          systemPrompt: null,
          leafMessageId: null,
          createdAt: 0,
          updatedAt: 0,
          thinking: false,
          workingFolder: null,
        },
        messages: [],
        summary: null,
      },
    });
    await act(async () => {
      render(<ModelPicker />);
    });
    const button = screen.getByRole("button", { name: "Model for this chat" });
    // The button's text is the name alone (the menu has it whole too); its tooltip says it whole.
    expect(button.textContent).toBe(name);
    expect(button.title).toBe(name);
    // A crowded header never squeezes it below 12 characters and the ellipsis (jsdom has no
    // layout: the e2e scenario header-layout measures it, also with the Panel open). A longer
    // name ends in an ellipsis on one line, and the header wraps its buttons onto a second row
    // before it shrinks the name further.
    expect(button.className.split(" ")).toContain("min-w-[9.75rem]");
    const shown = button.querySelector("[data-model-name]") as HTMLElement;
    expect(shown.textContent).toBe(name);
    for (const c of ["line-clamp-1", "break-all"]) expect(shown.className.split(" ")).toContain(c);
  });

  it("still picks a model by its name", async () => {
    await openMenu();
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: "b.gguf" }));
    });
    expect(pickModel).toHaveBeenCalledWith("local:/models/b.gguf");
  });
});

describe("ModelPicker: a model this version can't open yet", () => {
  const pickModel = vi.fn(async () => undefined);
  beforeEach(() => {
    vi.clearAllMocks();
    useApp.setState({
      detail: null,
      pickModel,
      refreshModelOptions: async () => undefined,
      modelOptions: [
        { ref: "local:/models/ok.gguf", label: "ok.gguf", source: "local", contextLength: null },
        { ref: "local:/models/new.gguf", label: "new.gguf", source: "local", contextLength: null, cantOpen: true },
      ],
    });
  });
  afterEach(cleanup);

  /** The Installed row switches Use off and says why; the picker listed the same model with no
   *  hint, and choosing it stopped the working model and failed. */
  it("says so beside its name and does not pick it", async () => {
    await openMenu();
    const items = screen.getAllByRole("menuitem").filter((el) => !/^Settings for this model/.test(el.getAttribute("aria-label") ?? ""));
    const dim = items.find((el) => el.textContent?.includes("new.gguf"));
    expect(dim?.textContent).toContain("can't be used");
    expect(dim?.getAttribute("aria-disabled")).toBe("true");
    await act(async () => {
      fireEvent.click(dim as HTMLElement);
    });
    expect(pickModel).not.toHaveBeenCalled();
    const ok = items.find((el) => el.textContent?.includes("ok.gguf"));
    expect(ok?.textContent).not.toContain("can't be used");
    expect(ok?.getAttribute("aria-disabled")).toBeNull();
    // Its settings stay reachable: they say why.
    expect(screen.getByRole("menuitem", { name: "Settings for this model: new.gguf" })).toBeTruthy();
  });

  // Fix round 1: the row's reason was a sentence of its own ("… Its settings say why."), and only
  // a tooltip. It is the one sentence the model's page, the chat header and its Installed row
  // say for that file, and a screen reader is told it as the row's description.
  it("says the reason the model's page says, where a screen reader finds it", async () => {
    useApp.setState({
      modelOptions: [
        { ref: "local:/models/ok.gguf", label: "ok.gguf", source: "local", contextLength: null },
        { ref: "local:/models/new.gguf", label: "new.gguf", source: "local", contextLength: null, cantOpen: true },
        { ref: "local:/models/early.gguf", label: "early.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "layout" },
        { ref: "local:/models/voice.gguf", label: "voice.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "speech" },
        { ref: "local:/models/flux.gguf", label: "flux.gguf", source: "local", contextLength: null, cantOpen: true, cantOpenWhy: "picture" },
      ],
    });
    await openMenu();
    const rows = screen.getAllByRole("menuitem").filter((el) => !/^Settings for this model/.test(el.getAttribute("aria-label") ?? ""));
    const row = (name: string) => rows.find((el) => el.textContent?.includes(name)) as HTMLElement;
    for (const [name, reason] of [
      ["new.gguf", "This version can't open this model yet"],
      ["early.gguf", "This file is in an early layout"],
      ["voice.gguf", "This is a speech or sound model"],
      ["flux.gguf", "This is a picture or video model"],
    ] as const) {
      const dim = row(name);
      expect(dim.getAttribute("title"), name).toBe(reason);
      // The description a screen reader reads after the row's name: text that is in the page.
      const described = document.getElementById(dim.getAttribute("aria-describedby") ?? "");
      expect(described?.textContent, name).toBe(reason);
      expect(described?.className, name).toContain("sr-only");
      // The words in sight stay as they were, and the name is the file's.
      expect(dim.textContent, name).toContain("· can't be used");
      expect(dim.textContent, name).not.toContain(reason);
    }
    expect(document.body.textContent).not.toContain("Its settings say why");
    // A model that opens has no description, and its tooltip is where the file is.
    const ok = row("ok.gguf");
    expect(ok.getAttribute("aria-describedby")).toBeNull();
    expect(ok.getAttribute("title")).toBe("/models/ok.gguf");
  });
});
