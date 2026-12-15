import { useRef } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render } from "@testing-library/react";
import { stubMeasure } from "./testing/measure";
import { useWide } from "./useWide";

function Probe(props: { rem: number; unmeasured: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const wide = useWide(ref, props.rem, props.unmeasured);
  return <div ref={ref} data-wide={wide ? "1" : "0"} />;
}

describe("useWide (0.5.0 B1.1)", () => {
  let restore: (() => void) | null = null;
  afterEach(() => {
    cleanup();
    restore?.();
    restore = null;
  });

  it("is false until measured, then follows the element's width across the threshold", () => {
    const m = stubMeasure(0);
    restore = m.restore;
    const { container } = render(<Probe rem={48} unmeasured={false} />);
    const el = container.querySelector("[data-wide]")!;
    expect(el.getAttribute("data-wide")).toBe("0");
    act(() => m.setWidth(800));
    expect(el.getAttribute("data-wide")).toBe("1");
    act(() => m.setWidth(700));
    expect(el.getAttribute("data-wide")).toBe("0");
  });

  it("with unmeasured true, a width of 0 counts as wide", () => {
    const m = stubMeasure(0);
    restore = m.restore;
    const { container } = render(<Probe rem={56} unmeasured={true} />);
    expect(container.querySelector("[data-wide]")!.getAttribute("data-wide")).toBe("1");
  });

  it("a width of 0 after a real measure keeps the last answer", () => {
    const m = stubMeasure(700);
    restore = m.restore;
    const { container } = render(<Probe rem={56} unmeasured={true} />);
    const el = container.querySelector("[data-wide]")!;
    expect(el.getAttribute("data-wide")).toBe("0");
    act(() => m.setWidth(0));
    expect(el.getAttribute("data-wide")).toBe("0");
    act(() => m.setWidth(950));
    expect(el.getAttribute("data-wide")).toBe("1");
    act(() => m.setWidth(0));
    expect(el.getAttribute("data-wide")).toBe("1");
  });
});
