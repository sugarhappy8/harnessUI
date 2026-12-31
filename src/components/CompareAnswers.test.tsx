// Compare answers: which models it offers, and Stop while the differences are written.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { COMPARE_ANSWERS } from "../lib/words";
import { useApp } from "../store/app";
import { type CompareColumn, useCompareAnswers } from "../store/compareAnswers";
import { CompareAnswers } from "./CompareAnswers";

const INITIAL = useCompareAnswers.getState();

beforeEach(() => {
  useApp.setState({
    modelOptions: [
      { ref: "local:/a.gguf", label: "Model one" },
      { ref: "local:/b.gguf", label: "Model two" },
      { ref: "local:/bad.gguf", label: "Speech model", cantOpen: true },
    ] as never,
  });
});
afterEach(() => {
  cleanup();
  useCompareAnswers.setState(INITIAL, true);
  useApp.setState({ modelOptions: [] });
});

it("does not offer a model this version cannot open", () => {
  useCompareAnswers.setState({ open: true });
  render(<CompareAnswers />);
  expect(screen.getByRole("button", { name: "Model one" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Speech model" })).toBeNull();
});

it("offers Stop while the differences are being written", () => {
  const stop = vi.fn(async () => undefined);
  useCompareAnswers.setState({ open: true, diffRunning: true, stop });
  render(<CompareAnswers />);
  expect(screen.queryByRole("button", { name: COMPARE_ANSWERS.run })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: COMPARE_ANSWERS.stop }));
  expect(stop).toHaveBeenCalledTimes(1);
});

// [1.1.0 V7] A column shows the model's reasoning, folded, as a stored reply does (ThinkingFold).
describe("an answer's reasoning (1.1.0 V7)", () => {
  /** A column as a run leaves it in the store. */
  function column(over: Partial<CompareColumn>): CompareColumn {
    return { modelRef: "local:/a.gguf", label: "Model one", status: "done", text: "", reasoning: "", messageId: 5, error: null, ...over };
  }
  /** Two columns: the first as given, the second with a finished answer. */
  function setColumns(first: Partial<CompareColumn>) {
    useCompareAnswers.setState({
      open: true,
      selectedRefs: ["local:/a.gguf", "local:/b.gguf"],
      columns: [column(first), column({ modelRef: "local:/b.gguf", label: "Model two", messageId: 6, text: "Another answer." })],
    });
  }

  it("shows the reasoning folded, above the answer", () => {
    setColumns({ text: "Split it in two.", reasoning: "Work out the order first." });
    render(<CompareAnswers />);
    const details = screen.getByText("Work out the order first.").closest("details") as HTMLDetailsElement;
    expect(details.open).toBe(false);
    expect(within(details).getByText("Thinking")).toBeTruthy();
    const answer = screen.getByText("Split it in two.");
    expect(details.compareDocumentPosition(answer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("shows no reasoning block when the answer has none", () => {
    setColumns({ text: "Split it in two." });
    render(<CompareAnswers />);
    expect(screen.getByText("Split it in two.")).toBeTruthy();
    expect(document.querySelector("details")).toBeNull();
  });

  it("says it is still thinking, and keeps its placeholder, while only the reasoning has come", () => {
    setColumns({ status: "streaming", messageId: null, reasoning: "Weighing the first step." });
    render(<CompareAnswers />);
    const details = screen.getByText("Weighing the first step.").closest("details") as HTMLDetailsElement;
    expect(within(details).getByText("Thinking…")).toBeTruthy();
    expect(screen.getByRole("region", { name: "Model one" }).querySelector(".skeleton")).not.toBeNull();
  });

  it("stops saying it is still thinking once the answer's words have come", () => {
    setColumns({ status: "streaming", messageId: null, text: "Split it.", reasoning: "Weighing the first step." });
    render(<CompareAnswers />);
    const details = screen.getByText("Weighing the first step.").closest("details") as HTMLDetailsElement;
    expect(within(details).getByText("Thinking")).toBeTruthy();
  });

  it("names no model in a column's reasoning while the names are hidden", () => {
    setColumns({ text: "Split it in two.", reasoning: "Work out the order first." });
    useCompareAnswers.setState({ blind: true, revealed: false });
    render(<CompareAnswers />);
    const section = screen.getByRole("region", { name: "Model A" });
    expect(within(section).getByText("Work out the order first.")).toBeTruthy();
    expect(section.textContent).not.toContain("Model one");
    for (const el of Array.from(section.querySelectorAll("[aria-label]"))) {
      expect(el.getAttribute("aria-label")).not.toContain("Model one");
    }
  });
});
