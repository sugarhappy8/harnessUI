import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Tooltip } from "radix-ui";
import { MASK_PAINTER } from "../../lib/words";
import { useStudio } from "../../store/studio";
import { InputZones } from "./InputZones";
import type { MediaModel } from "./types";

vi.mock("./api", () => ({
  studioRefBytes: vi.fn(async () => new ArrayBuffer(0)),
  studioAddRef: vi.fn(async () => ({ sha256: "b".repeat(64), mime: "image/png", sizeBytes: 128, role: "mask" })),
  studioRemoveRef: vi.fn(async () => undefined),
}));

const INPAINT_MODEL: MediaModel = {
  id: "flux-fill",
  displayName: "FLUX Fill",
  family: "flux",
  kind: "image",
  acceptsImages: true,
  params: [
    {
      key: "source",
      canonical: null,
      label: "Picture to change",
      help: null,
      layer: "simple",
      kind: { type: "images", min: 1, max: 1, role: "source" },
      companyDefault: null,
      initial: null,
      affectsPrice: false,
      requires: null,
    },
    {
      key: "mask",
      canonical: null,
      label: "Mask",
      help: null,
      layer: "simple",
      kind: { type: "images", min: 0, max: 1, role: "mask" },
      companyDefault: null,
      initial: null,
      affectsPrice: false,
      requires: null,
    },
  ],
  price: { unit: "free", low: 0, high: 0 },
  priceKnown: true,
  priceFetchedAt: null,
  companies: [],
  notes: [],
  usable: null,
  created: null,
};

const CONTROL_ONLY_MODEL: MediaModel = {
  ...INPAINT_MODEL,
  id: "canny",
  params: [
    {
      key: "control",
      canonical: null,
      label: "Control picture",
      help: null,
      layer: "simple",
      kind: { type: "images", min: 0, max: 1, role: "control" },
      companyDefault: null,
      initial: null,
      affectsPrice: false,
      requires: null,
    },
  ],
};

describe("InputZones (C8.2 / C8.4)", () => {
  afterEach(() => {
    cleanup();
    useStudio.setState((s) => ({
      drafts: {
        ...s.drafts,
        image: { ...s.drafts.image, refs: [], maskStrokes: null },
      },
    }));
  });

  it("shows Paint the mask disabled until a source picture is added, then enables Paint and Extend", () => {
    const { rerender } = render(
      <Tooltip.Provider>
        <InputZones tab="image" model={INPAINT_MODEL} />
      </Tooltip.Provider>,
    );
    const paintBtn = screen.getByRole("button", { name: MASK_PAINTER.open }) as HTMLButtonElement;
    expect(paintBtn.disabled).toBe(true);
    expect(screen.queryByRole("button", { name: MASK_PAINTER.extend })).toBeNull();

    useStudio.setState((s) => ({
      drafts: {
        ...s.drafts,
        image: {
          ...s.drafts.image,
          refs: [{ sha256: "a".repeat(64), mime: "image/png", sizeBytes: 512, role: "source" }],
        },
      },
    }));
    rerender(
      <Tooltip.Provider>
        <InputZones tab="image" model={INPAINT_MODEL} />
      </Tooltip.Provider>,
    );
    expect((screen.getByRole("button", { name: MASK_PAINTER.open }) as HTMLButtonElement).disabled).toBe(false);
    expect(screen.getByRole("button", { name: MASK_PAINTER.extend })).toBeTruthy();
  });

  it("shows neither Paint the mask nor Extend for models without a mask field", () => {
    render(
      <Tooltip.Provider>
        <InputZones tab="image" model={CONTROL_ONLY_MODEL} />
      </Tooltip.Provider>,
    );
    expect(screen.queryByRole("button", { name: MASK_PAINTER.open })).toBeNull();
    expect(screen.queryByRole("button", { name: MASK_PAINTER.extend })).toBeNull();
  });

  it("addPictures awaits deferred source upload so new sha256 is stored before follow-up mask strokes (TAIL-02)", async () => {
    const { addPictures } = await import("./RefTray");
    const oldSha = "a".repeat(64);
    const newSha = "c".repeat(64);
    useStudio.setState((s) => ({
      drafts: {
        ...s.drafts,
        image: {
          ...s.drafts.image,
          target: "thisComputer",
          model: INPAINT_MODEL.id,
          refs: [{ sha256: oldSha, mime: "image/png", sizeBytes: 512, role: "source" }],
        },
      },
      local: {
        installed: [
          {
            id: INPAINT_MODEL.id,
            name: INPAINT_MODEL.displayName,
            kind: "image",
            needsSetup: false,
            model: INPAINT_MODEL,
          },
        ],
        recommended: [],
        notHere: [],
        loras: [],
      } as never,
    }));

    let resolveUpload!: (item: { sha256: string; mime: string; sizeBytes: number; role: "source" }) => void;
    const deferredSource = () =>
      new Promise<{ sha256: string; mime: string; sizeBytes: number; role: "source" }>((res) => {
        resolveUpload = res;
      });

    let settled = false;
    const uploadPromise = addPictures("image", [deferredSource], "source", true).then((r) => {
      settled = true;
      return r;
    });
    expect(settled).toBe(false);
    resolveUpload({ sha256: newSha, mime: "image/png", sizeBytes: 1024, role: "source" });
    const refusal = await uploadPromise;
    expect(refusal).toBeNull();
    expect(useStudio.getState().drafts.image.refs.find((r) => r.role === "source")?.sha256).toBe(newSha);
  });

  it("strokes of a mask painted a second time are kept with it", async () => {
    const mocked = await import("./api");
    const source = { sha256: "a".repeat(64), mime: "image/png", sizeBytes: 512, role: "source" as const };
    const oldMask = { sha256: "d".repeat(64), mime: "image/png", sizeBytes: 64, role: "mask" as const };
    const stroke = { tool: "brush" as const, size: 40, soft: 8, points: [{ x: 5, y: 5 }] };
    useStudio.setState((s) => ({
      drafts: {
        ...s.drafts,
        image: {
          ...s.drafts.image,
          target: "thisComputer",
          model: INPAINT_MODEL.id,
          refs: [source, oldMask],
          maskStrokes: { sourceSha256: source.sha256, strokes: [stroke], inverted: false },
        },
      },
      local: {
        installed: [{ id: INPAINT_MODEL.id, name: "FLUX Fill", kind: "image", needsSetup: false, model: INPAINT_MODEL }],
        recommended: [],
        notHere: [],
        loras: [],
      } as never,
    }));
    const urls = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
    URL.createObjectURL = vi.fn(() => "blob:source");
    URL.revokeObjectURL = vi.fn();
    try {
      render(
        <Tooltip.Provider>
          <InputZones tab="image" model={INPAINT_MODEL} />
        </Tooltip.Provider>,
      );
      fireEvent.click(screen.getByRole("button", { name: MASK_PAINTER.open }));
      const img = await waitFor(() => {
        const found = screen.getByRole("dialog").querySelector("img");
        if (!found) throw new Error("no picture yet");
        return found;
      });
      Object.defineProperty(img, "naturalWidth", { value: 64 });
      Object.defineProperty(img, "naturalHeight", { value: 64 });
      fireEvent.load(img);
      fireEvent.click(screen.getByRole("button", { name: MASK_PAINTER.done }));
      await waitFor(() => expect(mocked.studioAddRef).toHaveBeenCalled());
      await waitFor(() =>
        expect(useStudio.getState().drafts.image.refs.find((r) => r.role === "mask")?.sha256).toBe("b".repeat(64)),
      );
      await waitFor(() => expect(useStudio.getState().drafts.image.maskStrokes?.strokes).toEqual([stroke]));
    } finally {
      cleanup();
      URL.createObjectURL = urls.create;
      URL.revokeObjectURL = urls.revoke;
    }
  });
});
