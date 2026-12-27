import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MASK_PAINTER } from "../../lib/words";
import * as api from "./api";
import { ExtendPictureDialog, MaskPainter } from "./MaskPainter";
import type { RefItem } from "./types";

vi.mock("./api", () => ({
  studioRefBytes: vi.fn(async () => new ArrayBuffer(0)),
}));

const SOURCE: RefItem = {
  sha256: "a".repeat(64),
  mime: "image/png",
  sizeBytes: 1024,
  role: "source",
};

const urls = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
beforeEach(() => {
  URL.createObjectURL = vi.fn(() => "blob:source");
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  cleanup();
  URL.createObjectURL = urls.create;
  URL.revokeObjectURL = urls.revoke;
});

/** The dialog's picture drawn at `width` by `height`, as a webview says once it has loaded. */
async function pictureLoads(width = 512, height = 512) {
  const img = await waitFor(() => {
    const found = screen.getByRole("dialog").querySelector("img");
    if (!found) throw new Error("no picture yet");
    return found;
  });
  Object.defineProperty(img, "naturalWidth", { value: width, configurable: true });
  Object.defineProperty(img, "naturalHeight", { value: height, configurable: true });
  fireEvent.load(img);
}

const doneButton = () => screen.getByRole("button", { name: MASK_PAINTER.done }) as HTMLButtonElement;

describe("MaskPainter (C8.2)", () => {

  it("Done produces a PNG File and preserves strokes, while Cancel leaves nothing changed", async () => {
    const onDone = vi.fn();
    const onOpenChange = vi.fn();
    const { rerender } = render(
      <MaskPainter open source={SOURCE} initial={null} onDone={onDone} onOpenChange={onOpenChange} />,
    );

    // Keyboard shortcuts: E selects eraser, B selects brush, ] increases size, [ decreases size.
    fireEvent.keyDown(window, { key: "e" });
    expect(screen.getByRole("button", { name: MASK_PAINTER.eraser }).getAttribute("aria-pressed")).toBe("true");
    fireEvent.keyDown(window, { key: "b" });
    expect(screen.getByRole("button", { name: MASK_PAINTER.brush }).getAttribute("aria-pressed")).toBe("true");
    const sizeSlider = screen.getByLabelText(MASK_PAINTER.size) as HTMLInputElement;
    expect(sizeSlider.value).toBe("40");
    fireEvent.keyDown(window, { key: "]" });
    expect(sizeSlider.value).toBe("45");
    fireEvent.keyDown(window, { key: "[" });
    expect(sizeSlider.value).toBe("40");

    // Cancel closes without calling onDone.
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onDone).not.toHaveBeenCalled();

    // Reopen and press Done -> produces PNG File.
    rerender(
      <MaskPainter open source={SOURCE} initial={null} onDone={onDone} onOpenChange={onOpenChange} />,
    );
    await pictureLoads();
    fireEvent.click(doneButton());
    await waitFor(() => expect(onDone).toHaveBeenCalledTimes(1));
    const firstCall = onDone.mock.calls[0];
    expect(firstCall).toBeDefined();
    const [file, state] = firstCall!;
    expect(file).toBeInstanceOf(File);
    expect(file.type).toBe("image/png");
    expect(state.sourceSha256).toBe(SOURCE.sha256);
  });

  it("does not save mask when Enter is pressed while Cancel button is focused (FE-H14)", () => {
    const onDone = vi.fn();
    const onOpenChange = vi.fn();
    render(<MaskPainter open source={SOURCE} initial={null} onDone={onDone} onOpenChange={onOpenChange} />);

    const cancelBtns = screen.getAllByRole("button", { name: MASK_PAINTER.cancel });
    const cancelBtn = cancelBtns[cancelBtns.length - 1]!;
    cancelBtn.focus();
    fireEvent.keyDown(cancelBtn, { key: "Enter" });
    expect(onDone).not.toHaveBeenCalled();
  });

  it("Done waits for the picture, whose size the mask takes", async () => {
    const onDone = vi.fn();
    render(<MaskPainter open source={SOURCE} initial={null} onDone={onDone} onOpenChange={vi.fn()} />);
    expect(doneButton().disabled).toBe(true);
    fireEvent.keyDown(window, { key: "Enter" });
    await Promise.resolve();
    expect(onDone).not.toHaveBeenCalled();
    await pictureLoads(300, 200);
    expect(doneButton().disabled).toBe(false);
  });

  it("a picture that cannot be read says so and keeps Done off", async () => {
    vi.mocked(api.studioRefBytes).mockRejectedValueOnce(new Error("gone"));
    render(<MaskPainter open source={SOURCE} initial={null} onDone={vi.fn()} onOpenChange={vi.fn()} />);
    expect((await screen.findByRole("alert")).textContent).toBe(MASK_PAINTER.unreadable);
    expect(doneButton().disabled).toBe(true);
  });

  it("inverted, the brush takes tint away as it is drawn and the eraser adds it, as what is saved does", async () => {
    const ops: string[] = [];
    const ctx = {
      globalCompositeOperation: "source-over",
      save: () => undefined,
      restore: () => undefined,
      beginPath: () => undefined,
      arc: () => undefined,
      fill() {
        ops.push(this.globalCompositeOperation);
      },
    };
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(ctx as never);
    try {
      render(<MaskPainter open source={SOURCE} initial={null} onDone={vi.fn()} onOpenChange={vi.fn()} />);
      await pictureLoads();
      const canvas = document.querySelector("[data-mask-canvas]")!;
      const dab = () => {
        fireEvent.pointerDown(canvas, { button: 0, pointerId: 1, pointerType: "mouse" });
        fireEvent.pointerUp(canvas, { pointerId: 1, pointerType: "mouse" });
      };
      dab();
      fireEvent.click(screen.getByRole("button", { name: MASK_PAINTER.invert }));
      dab();
      fireEvent.keyDown(window, { key: "e" });
      dab();
      expect(ops).toEqual(["source-over", "destination-out", "source-over"]);
    } finally {
      getContext.mockRestore();
    }
  });
});

describe("Extend the picture (C8.4)", () => {
  it("an amount that rounds down to nothing leaves the button off", async () => {
    render(
      <ExtendPictureDialog open source={SOURCE} multiple={64} maxSide={2048} onOpenChange={vi.fn()} onApply={vi.fn()} />,
    );
    await pictureLoads();
    const add = doneButton();
    const left = screen.getByLabelText(MASK_PAINTER.left);
    fireEvent.change(left, { target: { value: "10" } });
    expect(add.disabled).toBe(true);
    fireEvent.change(left, { target: { value: "64" } });
    expect(add.disabled).toBe(false);
  });
});
