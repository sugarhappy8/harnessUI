import type { ReactNode } from "react";
import { DropdownMenu } from "radix-ui";
import { Check, ChevronRight } from "lucide-react";
import { ignoreHeldKeys } from "./heldKeys";
import { FIELD, OPTION, POPUP } from "./styles";
import { Tip } from "./Tip";

/** A button that opens a menu (Radix DropdownMenu); `trigger` is what the button shows.
 *  `className` draws the button in place of the field look (a toolbar's chip); `contentClassName`
 *  adds to the menu's own look (its width, a long list's scrolling). */
export function MenuButton(props: {
  label: string;
  title?: string;
  trigger: ReactNode;
  align?: "start" | "end";
  side?: "top" | "bottom" | "left" | "right";
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Runs as the menu, closed, gives the focus back to the button; `preventDefault` keeps it from
   *  that. What closes when the focus leaves it (a popover) has to open here, not from its row. */
  onCloseAutoFocus?: (e: Event) => void;
  disabled?: boolean;
  className?: string;
  contentClassName?: string;
  children: ReactNode;
}) {
  const trigger = (
    <DropdownMenu.Trigger aria-label={props.label} disabled={props.disabled} className={props.className ?? FIELD}>
      {props.trigger}
    </DropdownMenu.Trigger>
  );
  return (
    <DropdownMenu.Root open={props.open} onOpenChange={props.onOpenChange}>
      {props.title ? <Tip content={props.title}>{trigger}</Tip> : trigger}
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align={props.align ?? "start"}
          side={props.side}
          sideOffset={4}
          // [1.1.0 V5] The key that chose a row can still be held as what it opens takes the focus.
          onCloseAutoFocus={(e) => {
            ignoreHeldKeys();
            props.onCloseAutoFocus?.(e);
          }}
          className={`${POPUP} min-w-40 ${props.contentClassName ?? ""}`}
        >
          {props.children}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

/** One action in a menu. */
export function MenuItem(props: { onSelect(): void; disabled?: boolean; children: ReactNode }) {
  return (
    <DropdownMenu.Item className={OPTION} disabled={props.disabled} onSelect={props.onSelect}>
      {props.children}
    </DropdownMenu.Item>
  );
}

/** A submenu inside a menu (Radix DropdownMenu.Sub). */
export function MenuSub(props: {
  trigger: ReactNode;
  contentClassName?: string;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <DropdownMenu.Sub>
      <DropdownMenu.SubTrigger className={`${OPTION} justify-between`} disabled={props.disabled}>
        <span className="flex min-w-0 items-center gap-2">{props.trigger}</span>
        <ChevronRight className="ml-auto size-3.5 shrink-0 text-fg-muted" aria-hidden />
      </DropdownMenu.SubTrigger>
      <DropdownMenu.Portal>
        <DropdownMenu.SubContent
          sideOffset={4}
          className={`${POPUP} min-w-44 ${props.contentClassName ?? ""}`}
        >
          {props.children}
        </DropdownMenu.SubContent>
      </DropdownMenu.Portal>
    </DropdownMenu.Sub>
  );
}

/** A choice of one among several in a menu, the chosen one ticked. */
export function MenuRadio<T extends string>(props: {
  value: T;
  options: { value: T; label: string }[];
  onChange(v: T): void;
}) {
  return (
    <DropdownMenu.RadioGroup value={props.value} onValueChange={(v) => props.onChange(v as T)}>
      {props.options.map((o) => (
        <DropdownMenu.RadioItem key={o.value} value={o.value} className={OPTION}>
          {o.label}
          <DropdownMenu.ItemIndicator className="ml-auto">
            <Check className="size-4 text-accent" aria-hidden />
          </DropdownMenu.ItemIndicator>
        </DropdownMenu.RadioItem>
      ))}
    </DropdownMenu.RadioGroup>
  );
}
