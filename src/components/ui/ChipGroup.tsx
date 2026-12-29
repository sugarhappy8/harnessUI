import { useRef } from "react";
import { ToggleGroup } from "radix-ui";
import { MovingLight } from "../light/MovingLight";
import { FOCUS_RING } from "./styles";

/** A row of chips of which one is pressed at a time. Pressing the pressed one keeps it.
 *  `size` "md" draws them at body size, for a page's main filter (Get models).
 *  `labelledBy` names them by a visible label on the page instead of by `label`.
 *  `look` "tabs": a setting with one answer out of a few (Theme, Text size), drawn as the app's tab
 *  rows are, one groove with a light that goes from answer to answer. The default is a filter: loose
 *  words, the chosen one filled. */
export function ChipGroup<const T extends string>(props: {
  label: string;
  labelledBy?: string;
  value: T;
  options: readonly { value: T; label: string }[];
  onChange(v: NoInfer<T>): void;
  size?: "sm" | "md";
  look?: "filter" | "tabs";
}) {
  const tabs = props.look === "tabs";
  const box = useRef<HTMLDivElement>(null);
  return (
    <ToggleGroup.Root
      ref={box}
      type="single"
      role="group"
      aria-label={props.labelledBy ? undefined : props.label}
      aria-labelledby={props.labelledBy}
      value={props.value}
      onValueChange={(v) => {
        if (v) props.onChange(v as T);
      }}
      className={`relative isolate flex flex-wrap ${tabs ? "niche w-fit gap-0.5 rounded-[0.625rem] p-0.5" : "gap-1"}`}
    >
      <MovingLight within={box} watch={props.value} className={tabs ? "lit-slab" : "lit-chip"} />
      {props.options.map((o) => (
        <ToggleGroup.Item
          role="button"
          aria-pressed={o.value === props.value}
          aria-checked={undefined}
          key={o.value}
          value={o.value}
          className={`rounded-lg whitespace-nowrap text-fg-muted hover:text-fg ${
            tabs ? "aria-pressed:text-fg" : "hover:bg-bg-muted aria-pressed:bg-transparent aria-pressed:text-accent"
          } ${props.size === "md" ? "h-7 px-3 text-sm aria-pressed:font-medium" : "px-2.5 py-0.5 text-xs"} ${FOCUS_RING}`}
        >
          {o.label}
        </ToggleGroup.Item>
      ))}
    </ToggleGroup.Root>
  );
}
