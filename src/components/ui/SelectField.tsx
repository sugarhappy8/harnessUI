import { useId } from "react";
import { Select } from "radix-ui";
import { Check, ChevronDown } from "lucide-react";
import clsx from "clsx";
import { FIELD, OPTION, POPUP } from "./styles";
import { installTrustedTypes } from "../../lib/trustedTypes";

/** A closed list of options that opens as a styled popup (Radix Select), named by its label.
 *  `labelledBy` names it by a label its owner draws instead (a Studio field's row), and then it
 *  draws none of its own.
 *
 *  Radix draws the list's viewport with a fixed `<style>` written as HTML, even while closed,
 *  which the window's Trusted Types rule refuses without the app's policy (the blank window of
 *  0.2.0). The app makes that policy before it draws anything (main.tsx); a SelectField makes
 *  sure of it too (once, and nothing where the browser has no Trusted Types), so it can never be
 *  drawn without it. */
export function SelectField<const T extends string>(props: {
  id?: string;
  label: string;
  hideLabel?: boolean;
  labelledBy?: string;
  value: T | null;
  placeholder?: string;
  options: readonly { value: T; label: string; hint?: string; disabled?: boolean }[];
  groups?: readonly { label: string; values: readonly T[] }[];
  onChange(v: NoInfer<T>): void;
  disabled?: boolean;
  dataFine?: boolean;
}) {
  installTrustedTypes();
  const id = useId();
  const renderOption = (o: { value: T; label: string; hint?: string; disabled?: boolean }) => (
    <Select.Item key={o.value} value={o.value} data-value={o.value} disabled={o.disabled} className={OPTION}>
      <Select.ItemText>{o.label}</Select.ItemText>
      {o.hint && <span className="ml-auto pl-3 text-xs text-fg-muted">{o.hint}</span>}
      <Select.ItemIndicator className={clsx(!o.hint && "ml-auto")}>
        <Check className="size-4 text-accent" aria-hidden />
      </Select.ItemIndicator>
    </Select.Item>
  );
  const byValue = props.groups ? new Map(props.options.map((o) => [o.value, o])) : null;
  return (
    <div className="flex flex-col gap-1">
      {props.labelledBy === undefined && (
        <label id={id} className={clsx("text-xs text-fg-muted", props.hideLabel && "sr-only")}>
          {props.label}
        </label>
      )}
      {/* Always controlled: "" (no value) shows the placeholder, also after a value was chosen. */}
      <Select.Root
        value={props.value ?? ""}
        onValueChange={(v) => props.onChange(v as T)}
        disabled={props.disabled}
      >
        <Select.Trigger
          id={props.id}
          data-fine={props.dataFine ? "" : undefined}
          data-value={props.value ?? ""}
          aria-labelledby={props.labelledBy ?? id}
          className={`group ${FIELD}`}
        >
          <Select.Value placeholder={props.placeholder} />
          <Select.Icon>
            <ChevronDown
              className="size-4 text-fg-muted transition-transform duration-150 group-data-[state=open]:rotate-180"
              aria-hidden
            />
          </Select.Icon>
        </Select.Trigger>
        <Select.Portal>
          <Select.Content
            position="popper"
            sideOffset={4}
            collisionPadding={8}
            className={clsx(
              POPUP,
              "flex max-h-[min(24rem,var(--radix-select-content-available-height))] min-w-[var(--radix-select-trigger-width)] flex-col overflow-hidden",
            )}
          >
            <Select.Viewport className="min-h-0 flex-1 overflow-y-auto">
              {props.groups && byValue
                ? props.groups.map((g) => {
                    const items = g.values
                      .map((v) => byValue.get(v))
                      .filter((o): o is { value: T; label: string; hint?: string } => o !== undefined);
                    if (items.length === 0) return null;
                    return (
                      <Select.Group key={g.label}>
                        <Select.Label className="px-2.5 pt-2 pb-1 text-meta font-medium first:pt-1">
                          {g.label}
                        </Select.Label>
                        {items.map(renderOption)}
                      </Select.Group>
                    );
                  })
                : props.options.map(renderOption)}
            </Select.Viewport>
          </Select.Content>
        </Select.Portal>
      </Select.Root>
    </div>
  );
}
