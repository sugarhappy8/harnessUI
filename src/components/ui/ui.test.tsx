import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { Tooltip } from "radix-ui";
import { RadioField } from "./RadioField";
import { SelectField } from "./SelectField";
import { SwitchField } from "./SwitchField";
import { SliderField } from "./SliderField";
import { Tip } from "./Tip";
import { ChipGroup } from "./ChipGroup";
import { MenuButton, MenuRadio } from "./MenuButton";
import { SlideOver } from "./SlideOver";
import { UiProviders } from "./UiProviders";
import { BOX } from "../studio/styles";
import { FOCUS_RING, HEADER_CONTROL, HEADER_CONTROL_BOX } from "./styles";

// jsdom has none of what Radix Select, Slider and the menus measure and capture with.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.setPointerCapture ??= () => {};
Element.prototype.releasePointerCapture ??= () => {};
Element.prototype.scrollIntoView ??= () => {};

afterEach(cleanup);

describe("shared controls", () => {
  it("SelectField is a combobox named by its label, and choosing an option calls onChange", () => {
    const onChange = vi.fn();
    render(
      <SelectField
        label="Shape"
        value={"a" as string}
        options={[
          { value: "a", label: "Square" },
          { value: "b", label: "Wide" },
        ]}
        onChange={onChange}
      />,
    );
    const box = screen.getByRole("combobox", { name: "Shape" });
    fireEvent.pointerDown(box, {
      button: 0,
      ctrlKey: false,
      pointerType: "mouse",
    });
    fireEvent.click(screen.getByRole("option", { name: "Wide" }));
    expect(onChange).toHaveBeenCalledWith("b");
  });

  it("draws SelectField options under group labels", () => {
    const onChange = vi.fn();
    render(
      <SelectField
        label="Section"
        value={"general" as string}
        options={[
          { value: "general", label: "General" },
          { value: "voice", label: "Voice" },
          { value: "audit", label: "Audit log" },
        ]}
        groups={[
          { label: "Basics", values: ["general"] },
          { label: "Models and media", values: ["voice"] },
          { label: "Advanced", values: ["audit"] },
        ]}
        onChange={onChange}
      />,
    );
    const box = screen.getByRole("combobox", { name: "Section" });
    fireEvent.pointerDown(box, { button: 0, ctrlKey: false, pointerType: "mouse" });
    expect(screen.getByText("Basics")).toBeTruthy();
    expect(screen.getByText("Models and media")).toBeTruthy();
    expect(screen.getByText("Advanced")).toBeTruthy();
    fireEvent.click(screen.getByRole("option", { name: "Voice" }));
    expect(onChange).toHaveBeenCalledWith("voice");
  });

  it("caps SelectField popup height to the viewport and scrolls long option lists", () => {
    render(
      <SelectField
        label="Long list"
        value={"o1" as string}
        options={Array.from({ length: 24 }, (_, i) => ({ value: `o${i + 1}`, label: `Option ${i + 1}` }))}
        onChange={() => undefined}
      />,
    );
    const box = screen.getByRole("combobox", { name: "Long list" });
    fireEvent.pointerDown(box, { button: 0, ctrlKey: false, pointerType: "mouse" });
    const listbox = screen.getByRole("listbox");
    expect(listbox.className).toContain("max-h-[min(24rem,var(--radix-select-content-available-height))]");
    expect(listbox.querySelector("[data-radix-select-viewport]")?.className).toContain("overflow-y-auto");
  });

  it("SwitchField has role switch with aria-checked, and toggles on click and Space", () => {
    function Host() {
      const [on, setOn] = useState(false);
      return <SwitchField label="Spend" description="Allows paid runs" checked={on} onChange={setOn} />;
    }
    render(<Host />);
    const sw = screen.getByRole("switch", { name: "Spend" });
    expect(sw.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(sw);
    expect(sw.getAttribute("aria-checked")).toBe("true");
    // A button activates on Space's keyup in a browser; jsdom does not, so send that click.
    fireEvent.keyDown(sw, { key: " " });
    fireEvent.keyUp(sw, { key: " " });
    fireEvent.click(sw);
    expect(sw.getAttribute("aria-checked")).toBe("false");
  });

  it("SliderField moves by its step on arrow keys and shows its value as text", () => {
    const onChange = vi.fn();
    render(
      <SliderField
        label="Strength"
        min={-1}
        max={2}
        step={0.05}
        value={1}
        onChange={onChange}
        format={(v) => `${v.toFixed(2)}x`}
      />,
    );
    expect(screen.getByText("1.00x")).toBeTruthy();
    const thumb = screen.getByRole("slider", { name: "Strength" });
    fireEvent.keyDown(thumb, { key: "ArrowRight" });
    expect(onChange).toHaveBeenCalledWith(1.05);
  });

  it("Tip shows its content on keyboard focus", async () => {
    render(
      <Tooltip.Provider delayDuration={0}>
        <Tip content="Runs on this computer">
          <button type="button">Dot</button>
        </Tip>
      </Tooltip.Provider>,
    );
    expect(screen.queryByRole("tooltip")).toBeNull();
    await act(async () => {
      screen.getByRole("button", { name: "Dot" }).focus();
    });
    expect((await screen.findByRole("tooltip")).textContent).toContain("Runs on this computer");
  });

  it("ChipGroup is a group of pressed buttons, one at a time", () => {
    function Host() {
      const [v, setV] = useState("a");
      return (
        <ChipGroup
          label="Filter"
          value={v}
          options={[
            { value: "a", label: "All" },
            { value: "b", label: "Cloud" },
          ]}
          onChange={setV}
        />
      );
    }
    render(<Host />);
    const group = screen.getByRole("group", { name: "Filter" });
    const all = within(group).getByRole("button", { name: "All" });
    const cloud = within(group).getByRole("button", { name: "Cloud" });
    expect(all.getAttribute("aria-pressed")).toBe("true");
    expect(cloud.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(cloud);
    expect(cloud.getAttribute("aria-pressed")).toBe("true");
    expect(all.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(cloud);
    expect(cloud.getAttribute("aria-pressed")).toBe("true");
  });

  it("MenuButton opens a menu, and its radio items report the choice", () => {
    const onChange = vi.fn();
    render(
      <MenuButton label="Count" trigger="×1">
        <MenuRadio
          value={"1"}
          options={[
            { value: "1", label: "One" },
            { value: "2", label: "Two" },
          ]}
          onChange={onChange}
        />
      </MenuButton>,
    );
    fireEvent.pointerDown(screen.getByRole("button", { name: "Count" }), {
      button: 0,
      ctrlKey: false,
    });
    expect(screen.getByRole("menuitemradio", { name: "One" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.click(screen.getByRole("menuitemradio", { name: "Two" }));
    expect(onChange).toHaveBeenCalledWith("2");
  });

  it("SlideOver traps focus, closes on Esc and returns focus to its opener", async () => {
    function Host() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setOpen(true)}>
            Open
          </button>
          <SlideOver open={open} onOpenChange={setOpen} title="Settings" width="panel">
            <button type="button">Inside</button>
          </SlideOver>
        </>
      );
    }
    render(<Host />);
    const opener = screen.getByRole("button", { name: "Open" });
    opener.focus();
    fireEvent.click(opener);
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    // Focus moved inside, and the page behind is out of the way.
    expect(dialog.contains(document.activeElement)).toBe(true);
    expect(within(dialog).getByRole("button", { name: "Close" })).toBeTruthy();
    // Tab at the last control wraps inside the panel (Radix's focus scope).
    const inside = within(dialog).getByRole("button", { name: "Inside" });
    inside.focus();
    fireEvent.keyDown(inside, { key: "Tab" });
    expect(dialog.contains(document.activeElement)).toBe(true);
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });

  // [0.5.0 E1.1] Every fixed dialog is at most the window's height less 1rem each side (styles.css,
  // `[role="dialog"].fixed` in the base layer). A panel that fills the window from top to bottom
  // keeps its whole height: it says `max-h-none`, which beats the base layer. It is a column
  // (`flex`): its body scrolls, and the panel does not scroll as a whole as a dialog that is not a
  // column does (`:not(.flex)` there).
  it("SlideOver fills the window's height, outside the window-sized dialog rule", () => {
    render(
      <SlideOver open onOpenChange={() => {}} title="Details" width="half">
        <p>Body</p>
      </SlideOver>,
    );
    const classes = screen.getByRole("dialog", { name: "Details" }).className.split(/\s+/);
    expect(classes).toEqual(expect.arrayContaining(["fixed", "inset-y-0", "max-h-none", "flex", "flex-col"]));
  });

  it("UiProviders lets a Tip render inside a dialog with no other provider, as App's first-run branch does", async () => {
    render(
      <UiProviders>
        <SlideOver open onOpenChange={() => {}} title="Welcome" width="panel">
          <Tip content="Why">
            <button type="button">Help</button>
          </Tip>
        </SlideOver>
      </UiProviders>,
    );
    await act(async () => {
      screen.getByRole("button", { name: "Help" }).focus();
    });
    expect((await screen.findByRole("tooltip")).textContent).toContain("Why");
  });

  // [0.3.0 C4 fix 1] Every control of the chat's header (Thinking, Tools, the folder chip, the
  // approval mode, System prompt, Panel) is one quiet ghost button: one height, one radius, one
  // size and weight of words, muted words, one grey ground under the pointer, one focus ring, and
  // the accent only while a toggle is pressed.
  it("the chat header's controls share one quiet ghost look, pressed in the accent", () => {
    const control = HEADER_CONTROL.split(" ");
    for (const c of ["h-8", "rounded-lg", "text-sm", "text-fg-muted", "hover:bg-bg-muted", "hover:text-fg", ...FOCUS_RING.split(" ")]) {
      expect(control, c).toContain(c);
    }
    for (const c of ["aria-pressed:border-accent/40", "aria-pressed:bg-accent/10", "aria-pressed:text-accent", "aria-pressed:shadow-none"]) {
      expect(control, c).toContain(c);
    }
    // A ghost: no box of its own (a control that holds a state adds one), no weight of its own.
    expect(HEADER_CONTROL).not.toMatch(/(^| )(border|border-border|bg-surface|shadow-soft|font-medium|font-semibold)( |$)/);
    // Its box is the shared part: the same height, radius, words and ring, and no colour at all,
    // so a warning or danger look laid on it (Allow all, Full access) never fights its words.
    // Tailwind orders two colours of one kind by their names, not by where they are written:
    // `text-fg-muted` would beat `text-danger`, and `hover:text-fg` `hover:text-danger`.
    for (const c of HEADER_CONTROL_BOX.split(" ")) expect(control, c).toContain(c);
    for (const c of ["h-8", "rounded-lg", "text-sm", ...FOCUS_RING.split(" ")]) expect(HEADER_CONTROL_BOX.split(" "), c).toContain(c);
    expect(HEADER_CONTROL_BOX.split(" ").filter((c) => /^(hover:)?(text|bg|border)-(fg|bg|accent|surface|border|danger|warning)/.test(c))).toEqual([]);
  });

  it("Studio's text boxes carry the shared focus ring", () => {
    for (const cls of FOCUS_RING.split(" ")) expect(BOX.split(" ")).toContain(cls);
  });

  // Final review, area 3, I5: the ring is a box-shadow, which Windows High Contrast removes, so
  // a focused control also gets the transparent outline that forced colors draw
  // (`outline-hidden`); at rest it has none, so only focus shows one.
  it("the focus ring shows in normal themes and in forced colors, and only on focus", async () => {
    const css = await tailwindFor(FOCUS_RING.split(" "));
    const rule = (selector: string) => {
      const at = css.indexOf(`${selector} {`);
      expect(at, `${selector} in ${css}`).toBeGreaterThanOrEqual(0);
      let depth = 0;
      for (let i = css.indexOf("{", at); i < css.length; i++) {
        if (css[i] === "{") depth++;
        if (css[i] === "}" && --depth === 0) return css.slice(at, i + 1);
      }
      return css.slice(at);
    };
    // Normal themes: no outline, the 2 px ring on focus, [0.3.0 P1] in the ring's own colour
    // (`--color-focus-ring`, the theme's focus colour at 80 %, 3:1 on white and on the grey; it
    // was `ring-accent/40`, 1.8:1).
    expect(rule(".focus-visible\\:ring-2:focus-visible")).toContain("box-shadow");
    expect(rule(".focus-visible\\:ring-focus-ring:focus-visible")).toContain("--tw-ring-color");
    expect(FOCUS_RING).not.toContain("ring-accent/40");
    // Forced colors: a focused control's outline, which they draw.
    const focused = rule(".focus-visible\\:outline-hidden:focus-visible");
    expect(focused).toContain("outline-style: none");
    expect(focused).toMatch(/@media \(forced-colors: active\)\s*\{\s*outline: 2px solid transparent;/);
    // At rest, nothing forced colors would draw.
    const atRest = FOCUS_RING.split(" ").filter((c) => !c.includes(":"));
    for (const cls of atRest) expect(rule(`.${cls}`)).not.toContain("forced-colors");
  });

  it("RadioField shows each choice with its sentence and changes on click", () => {
    const onChange = vi.fn();
    render(
      <RadioField
        label="Where voice runs"
        value="auto"
        options={[
          { value: "auto", label: "Automatic", description: "Uses the graphics card when it fits." },
          { value: "processor", label: "Processor only", description: "Leaves the graphics card free." },
        ]}
        onChange={onChange}
      />,
    );
    const group = screen.getByRole("radiogroup", { name: "Where voice runs" });
    expect(within(group).getByText("Uses the graphics card when it fits.")).toBeTruthy();
    expect(within(group).getByText("Leaves the graphics card free.")).toBeTruthy();
    const auto = within(group).getByRole("radio", { name: /Automatic/ });
    const cpu = within(group).getByRole("radio", { name: /Processor only/ });
    expect(auto.getAttribute("aria-checked")).toBe("true");
    expect(cpu.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(cpu);
    expect(onChange).toHaveBeenCalledWith("processor");
  });

  it("RadioField moves with the arrow keys", async () => {
    function Host() {
      const [val, setVal] = useState<"a" | "b">("a");
      return (
        <RadioField
          label="Choice"
          value={val}
          options={[
            { value: "a", label: "First", description: "First choice." },
            { value: "b", label: "Second", description: "Second choice." },
          ]}
          onChange={setVal}
        />
      );
    }
    render(<Host />);
    const first = screen.getByRole("radio", { name: /First/ });
    const second = screen.getByRole("radio", { name: /Second/ });
    await act(async () => {
      first.focus();
      fireEvent.keyDown(first, { key: "ArrowDown" });
      await new Promise((r) => setTimeout(r, 0));
    });
    expect(document.activeElement).toBe(second);
    expect(second.getAttribute("aria-checked")).toBe("true");
  });
});

/** The CSS Tailwind (the app's own, from node_modules) makes for `classes`. */
async function tailwindFor(classes: string[]): Promise<string> {
  const { compile } = await import("tailwindcss");
  const fs = await import("node:fs");
  const path = await import("node:path");
  const root = path.resolve(__dirname, "../../..");
  const compiler = await compile(
    '@import "tailwindcss/theme.css" layer(theme); @import "tailwindcss/utilities.css" layer(utilities); @theme { --color-accent: #3366ff; --color-focus-ring: #3366ffcc; }',
    {
      base: root,
      loadStylesheet: async (id: string) => {
        const file = path.join(root, "node_modules", id);
        return { path: file, base: path.dirname(file), content: fs.readFileSync(file, "utf8") };
      },
    },
  );
  return compiler.build(classes);
}
