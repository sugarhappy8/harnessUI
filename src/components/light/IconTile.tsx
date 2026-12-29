import type { LucideIcon } from "lucide-react";

/** What the icon stands for: a thing of the app (`plain`), something chosen or offered (`accent`),
 *  the model's light (`lamp`), or how something went. */
export type Tone = "plain" | "accent" | "lamp" | "success" | "warning" | "danger";

/** An icon that leads a card, a page or a notice: glass in a small cut of the wall, its shape
 *  filled with a trace of its own colour. Icons inside buttons and rows stay bare. */
export function IconTile(props: { icon: LucideIcon; tone?: Tone; size?: "sm" | "md" | "lg"; className?: string }) {
  const Icon = props.icon;
  const size = props.size ?? "md";
  return (
    <span aria-hidden data-tone={props.tone ?? "accent"} className={`icon-tile icon-tile-${size} ${props.className ?? ""}`}>
      <Icon size={size === "sm" ? 15 : size === "md" ? 17 : 21} className="icon-glass" />
    </span>
  );
}
