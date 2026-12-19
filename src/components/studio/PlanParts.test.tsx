import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { IDEOGRAM_SECOND_FILE, MODEL_DETAIL } from "../../lib/words";
import { useDownloads } from "../../store/downloads";
import { PlanParts } from "./PlanParts";
import type { PlannedSlot } from "./types";

describe("PlanParts: D9.2b second-file offer", () => {
  afterEach(() => {
    cleanup();
    useDownloads.setState({ groups: [] });
  });

  it("shows Download and Choose a file and hides why when an offer is set", () => {
    const onChoose = vi.fn();
    const onDownloadOffer = vi.fn();
    const slots: PlannedSlot[] = [
      {
        role: "uncond-diffusion",
        required: true,
        source: "missing",
        part: null,
        why: "Studio can't pick this file for you yet.",
        offer: {
          repo: "org/ideogram-4",
          commit: "abcdef1234",
          path: "uncond/ideogram4-uncond-q4.gguf",
          sizeBytes: 2_500_000_000,
        },
      },
    ];
    render(
      <PlanParts slots={slots} licences={[]} onChoose={onChoose} onDownloadOffer={onDownloadOffer} />,
    );
    expect(screen.getByText(IDEOGRAM_SECOND_FILE.title)).toBeTruthy();
    expect(screen.queryByText("Studio can't pick this file for you yet.")).toBeNull();
    const dlBtn = screen.getByRole("button", { name: /Download ideogram4-uncond-q4\.gguf/i });
    fireEvent.click(dlBtn);
    expect(onDownloadOffer).toHaveBeenCalledWith("uncond-diffusion", slots[0]?.offer);
    const chooseBtn = screen.getByRole("button", { name: MODEL_DETAIL.chooseFile });
    fireEvent.click(chooseBtn);
    expect(onChoose).toHaveBeenCalledWith("uncond-diffusion");
  });
});
