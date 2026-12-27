// Compare answers: which models it offers, and Stop while the differences are written.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { COMPARE_ANSWERS } from "../lib/words";
import { useApp } from "../store/app";
import { useCompareAnswers } from "../store/compareAnswers";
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
