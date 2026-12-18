import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, within } from "@testing-library/react";
import { render } from "../lib/testing/renderWithUi";
import type { RuntimeStatus } from "../lib/types";

vi.mock("../lib/ipc", () => ({ isTauri: () => false }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const { useApp } = await import("../store/app");
const { Welcome } = await import("./Welcome");
const { Composer } = await import("./Composer");

const ready: RuntimeStatus = {
  state: "ready",
  backend: "vulkan",
  device: "Vulkan0",
  modelPath: "/models/a.gguf",
  modelName: "a.gguf",
  progress: 1,
  stage: null,
  nCtx: 65536,
  supportsTools: true,
  preserveReasoning: false,
  thinking: true,
  speedTps: null,
  slow: false,
  vision: false,
  offloadedLayers: null,
  totalLayers: null,
  error: null,
  loadStage: null,
  adjustments: [],
  ctxSource: null,
  settingsChanged: false,
  reloadWaiting: false,
  unloadedPath: null,
  placement: null,
};

describe("the welcome screen", () => {
  afterEach(cleanup);

  it("offers recent models and a file when nothing is loaded", () => {
    const pickModel = vi.fn(async () => undefined);
    useApp.setState({
      runtime: null,
      modelOptions: [{ ref: "local:/models/b.gguf", label: "b.gguf", source: "local", contextLength: null }],
      pickModel,
    });
    render(<Welcome />);
    expect(screen.getByText("Pick up where you left off")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Open a GGUF file/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "b.gguf" }));
    expect(pickModel).toHaveBeenCalledWith("local:/models/b.gguf");
  });

  /** One click on a model this version cannot use would stop nothing and fail; the card offers the ones that open. */
  it("does not offer a model this version can't use", () => {
    useApp.setState({
      runtime: null,
      modelOptions: [
        { ref: "local:/models/new.gguf", label: "new.gguf", source: "local", contextLength: null, cantOpen: true },
        { ref: "local:/models/b.gguf", label: "b.gguf", source: "local", contextLength: null },
      ],
      pickModel: vi.fn(async () => undefined),
    });
    render(<Welcome />);
    expect(screen.queryByRole("button", { name: "new.gguf" })).toBeNull();
    expect(screen.getByRole("button", { name: "b.gguf" })).toBeTruthy();
  });

  it("shows the loaded model and starts a chat with it", () => {
    const pickModel = vi.fn(async () => undefined);
    useApp.setState({ runtime: ready, modelOptions: [], pickModel });
    render(<Welcome />);
    expect(screen.getByText("a.gguf")).toBeTruthy();
    expect(screen.getByText("Ready on Graphics card (Vulkan) · Remembers about 49,000 words")).toBeTruthy();
    expect(document.body.textContent).not.toMatch(/vulkan|Vulkan0|context/);
    fireEvent.click(screen.getByRole("button", { name: "Chat with it" }));
    expect(pickModel).toHaveBeenCalledWith("local:/models/a.gguf");
  });

  it("names a loaded catalog model by the catalog (0.4.0)", () => {
    useApp.setState({ runtime: ready, modelOptions: [{ ref: "local:/models/a.gguf", label: "a.gguf", source: "local" as const, contextLength: null, friendlyName: "Fancy 4B" }] });
    render(<Welcome />);
    expect(screen.getByText("Fancy 4B")).toBeTruthy();
    expect(screen.queryByText("a.gguf")).toBeNull();
  });

  // A GGUF named with a right-to-left override reads reversed unless the name is escaped
  // (the header's model menu and the model list do the same).
  it("shows model names with hidden and right-to-left characters as codes", () => {
    useApp.setState({
      runtime: { ...ready, modelName: "X-\u202Efuug.Q4_K_M.gguf\u200B", modelPath: "/models/X-\u202Efuug.Q4_K_M.gguf\u200B" },
      modelOptions: [],
    });
    render(<Welcome />);
    const name = screen.getByText("X-\\u{202E}fuug.Q4_K_M.gguf\\u{200B}");
    expect(name.tagName).toBe("BDI");
    expect(name.getAttribute("dir")).toBe("ltr");
    expect(new XMLSerializer().serializeToString(document.body)).not.toMatch(/[\u202E\u200B]/);
    cleanup();
    const pickModel = vi.fn(async () => undefined);
    useApp.setState({
      runtime: null,
      modelOptions: [{ ref: "local:/models/Y-\u202Efuug.gguf", label: "Y-\u202Efuug.gguf", source: "local", contextLength: null }],
      pickModel,
    });
    render(<Welcome />);
    const option = screen.getByText("Y-\\u{202E}fuug.gguf");
    expect(option.tagName).toBe("BDI");
    expect(option.getAttribute("dir")).toBe("ltr");
    expect(option.closest("button")?.title).toBe("Y-\\u{202E}fuug.gguf");
    expect(new XMLSerializer().serializeToString(document.body)).not.toMatch(/[\u202E\u200B]/);
    fireEvent.click(option);
    expect(pickModel).toHaveBeenCalledWith("local:/models/Y-\u202Efuug.gguf");
  });

  // A suggestion only fills the message box: nothing is sent until the user sends it.
  it("writes a chosen idea into the message box without sending it", () => {
    useApp.setState({ runtime: ready, modelOptions: [] });
    const onSend = vi.fn();
    render(
      <>
        <Welcome />
        <Composer busy={false} disabledReason={null} onSend={onSend} onStop={() => undefined} />
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: /Run and fix/ }));
    const box = screen.getByLabelText("Message") as HTMLTextAreaElement;
    expect(box.value).toBe("Run the tests in my project folder and fix whatever fails.");
    expect(onSend).not.toHaveBeenCalled();
  });

  // [0.3.0 F6] The foot said "Every action needs your approval" under a paragraph that said
  // Allow all and Full access switch the asking off.
  it("its foot says when the model asks, and nothing else on the screen says it again", () => {
    useApp.setState({ runtime: null, modelOptions: [] });
    render(<Welcome />);
    const foot = screen.getByRole("list");
    expect(within(foot).getByText("It asks before it changes anything, unless you choose Allow all or Full access.")).toBeTruthy();
    expect(within(foot).getByText("Works offline, no account")).toBeTruthy();
    expect(document.body.textContent).not.toContain("Every action needs your approval");
    // [fix round 1] Said once on the screen: the paragraph under the heading leaves it to the foot.
    expect(screen.getAllByText(/asks before it changes anything/)).toHaveLength(1);
    expect(screen.getByText("Start a new chat or pick one from the list. The model runs on this computer.")).toBeTruthy();
  });

  // The end-to-end tests click buttons by their label, first match in the page. An idea
  // whose text contained one of those labels would be clicked instead.
  it("uses no wording that is another button's label", () => {
    useApp.setState({ runtime: null, modelOptions: [] });
    render(<Welcome />);
    const text = screen.getAllByRole("button").map((b) => b.textContent ?? "").join(" | ");
    for (const label of ["Use", "Save", "Send", "Stop", "Skills", "Browse", "General", "Installed", "Deny", "Continue", "Tools", "Models", "Settings", "New chat", "Allow"]) {
      expect(text, label).not.toContain(label);
    }
  });

  it("B12: uses the comfortable 45rem chat column", async () => {
    const { EmptyChat } = await import("./Welcome");
    useApp.setState({ runtime: null, modelOptions: [] });
    const w = render(<Welcome />);
    expect(w.container.querySelector(".max-w-\\[45rem\\]")).toBeTruthy();
    expect(w.container.querySelector(".max-w-4xl")).toBeNull();
    w.unmount();

    const e = render(<EmptyChat />);
    expect(e.container.querySelector(".max-w-\\[45rem\\]")).toBeTruthy();
    expect(e.container.querySelector(".max-w-4xl")).toBeNull();
  });

  it("0.6.6: Find a model to download opens the Models dialog directly on Browse", () => {
    useApp.setState({ runtime: null, modelOptions: [] });
    const opened = vi.fn();
    window.addEventListener("app:open-models", opened);
    try {
      render(<Welcome />);
      fireEvent.click(screen.getByRole("button", { name: "Find a model to download" }));
      expect(opened).toHaveBeenCalledTimes(1);
      expect((opened.mock.calls[0]![0] as CustomEvent).detail).toBe("browse");
    } finally {
      window.removeEventListener("app:open-models", opened);
    }
  });
});
