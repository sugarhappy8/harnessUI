// [0.6.5 B16.2] Shared radio choice control (Radix RadioGroup) with a sentence per option.
import { useId, type ReactNode } from "react";
import { RadioGroup } from "radix-ui";
import { FOCUS_RING } from "./styles";

export interface RadioOption<T extends string> {
  value: T;
  label: ReactNode;
  description?: ReactNode;
  /** Optional text class applied to the chosen option's label (e.g. warning/danger mode colour). */
  activeClassName?: string;
  /** Optional extra content drawn under the option (e.g. expandable details on the selected row). */
  extra?: ReactNode;
  /** Optional trailing action placed beside the radio item (e.g. Remove button). */
  trailing?: ReactNode;
}

/**
 * Radio group for 2–4 choices when each choice needs a sentence of explanation.
 * Draws the app's unified radio look with an accent dot and `FOCUS_RING`.
 */
export function RadioField<const T extends string>(props: {
  label: string;
  hideLabel?: boolean;
  value: T;
  options: readonly RadioOption<T>[];
  onChange(value: NoInfer<T>): void;
  disabled?: boolean;
  card?: boolean;
}) {
  const legendId = useId();
  return (
    <div className="space-y-1.5">
      {!props.hideLabel && (
        <p id={legendId} className="text-sm font-medium">
          {props.label}
        </p>
      )}
      <RadioGroup.Root
        value={props.value}
        disabled={props.disabled}
        onValueChange={(v) => props.onChange(v as T)}
        aria-label={props.hideLabel ? props.label : undefined}
        aria-labelledby={props.hideLabel ? undefined : legendId}
        className={props.card ? "space-y-2" : "space-y-1"}
      >
        {props.options.map((opt) => {
          const selected = props.value === opt.value;
          const item = (
            <RadioGroup.Item
              key={opt.value}
              value={opt.value}
              className={`flex min-w-0 flex-1 items-start gap-2 text-left text-sm disabled:opacity-60 ${
                props.card ? "w-full" : "w-full rounded-md px-2 py-1.5 hover:bg-bg-muted"
              } ${FOCUS_RING}`}
            >
              <span className={`mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border bg-surface transition-colors ${selected ? "border-accent" : "border-switch-off"}`}>
                <RadioGroup.Indicator className="pop-on h-2 w-2 rounded-full bg-accent" />
              </span>
              <span className="min-w-0 flex-1">
                <span className={selected && opt.activeClassName ? `font-medium ${opt.activeClassName}` : "font-medium"}>
                  {opt.label}
                </span>
                {opt.description && <span className="block text-xs text-fg-muted">{opt.description}</span>}
              </span>
            </RadioGroup.Item>
          );
          if (props.card) {
            return (
              <div
                key={opt.value}
                className={`choice rounded-xl px-3.5 py-2.5 text-sm ${selected ? "choice-lit" : ""}`}
              >
                {opt.trailing ? (
                  <div className="flex items-start gap-2">
                    {item}
                    {opt.trailing}
                  </div>
                ) : (
                  item
                )}
                {opt.extra}
              </div>
            );
          }
          if (opt.trailing || opt.extra) {
            return (
              <div key={opt.value}>
                <div className="flex items-center gap-2">
                  {item}
                  {opt.trailing}
                </div>
                {opt.extra}
              </div>
            );
          }
          return item;
        })}
      </RadioGroup.Root>
    </div>
  );
}
