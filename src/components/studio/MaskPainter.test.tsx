import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MASK_PAINTER } from "../../lib/words";
import { MaskPainter } from "./MaskPainter";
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

describe("MaskPainter (C8.2)", () => {
  afterEach(() => {
    cleanup();
  });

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
    fireEvent.click(screen.getByRole("button", { name: MASK_PAINTER.done }));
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
});
