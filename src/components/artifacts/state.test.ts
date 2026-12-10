import { beforeEach, describe, expect, it } from "vitest";
import { useArtifacts } from "./state";

describe("the artifact each chat has open", () => {
  beforeEach(() => {
    useArtifacts.setState({ opened: {}, focus: null, focusSeen: {} });
  });

  it("remembers the open artifact for each chat", () => {
    const { setOpened } = useArtifacts.getState();
    setOpened(1, { id: 5, version: 2 });
    setOpened(2, { id: 9, version: null });
    expect(useArtifacts.getState().opened).toEqual({
      1: { id: 5, version: 2 },
      2: { id: 9, version: null },
    });
    // A chat's choice is replaced by its next one, and the other chat keeps its own.
    setOpened(1, { id: 6, version: null });
    expect(useArtifacts.getState().opened).toEqual({
      1: { id: 6, version: null },
      2: { id: 9, version: null },
    });
  });

  it("forgets it when set to null", () => {
    const { setOpened } = useArtifacts.getState();
    setOpened(1, { id: 5, version: 2 });
    setOpened(2, { id: 9, version: null });
    setOpened(1, null);
    expect(useArtifacts.getState().opened).toEqual({ 2: { id: 9, version: null } });
    // A chat that had no choice stays without one.
    setOpened(3, null);
    expect(useArtifacts.getState().opened).toEqual({ 2: { id: 9, version: null } });
  });

  it("does not change the choice it already holds when another chat's is set", () => {
    const { setOpened } = useArtifacts.getState();
    setOpened(1, { id: 5, version: 2 });
    const before = useArtifacts.getState().opened[1];
    setOpened(2, { id: 9, version: null });
    expect(useArtifacts.getState().opened[1]).toBe(before);
  });
});

describe("the requests to show an artifact that each chat's panel has dealt with", () => {
  beforeEach(() => {
    useArtifacts.setState({ opened: {}, focus: null, focusSeen: {} });
  });

  it("remembers the newest one for each chat", () => {
    const { markFocusSeen } = useArtifacts.getState();
    markFocusSeen(1, 4);
    markFocusSeen(2, 7);
    markFocusSeen(1, 9);
    expect(useArtifacts.getState().focusSeen).toEqual({ 1: 9, 2: 7 });
  });

  it("is not changed by a new request, which is a new number", () => {
    const { requestFocus, markFocusSeen } = useArtifacts.getState();
    requestFocus(1, 5, 2);
    const first = useArtifacts.getState().focus;
    markFocusSeen(1, first?.seq ?? 0);
    requestFocus(1, 5, 2);
    const second = useArtifacts.getState().focus;
    expect(second?.seq).not.toBe(first?.seq);
    expect(useArtifacts.getState().focusSeen[1]).toBe(first?.seq);
  });
});
