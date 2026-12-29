// A small label used by the Models dialog's sections. Shared by Installed, Browse and
// RepoDetail; change it only together with all three.
import clsx from "clsx";
import { FOCUS_RING } from "../ui/styles";
import { Tip } from "../ui/Tip";

/** `tone="danger"`: the label names what is wrong (the kind of model this version cannot open). */
export function Badge(props: { children: React.ReactNode; title?: string; tone?: "danger" }) {
  const pill = (
    <span
      data-tone={props.tone}
      tabIndex={props.title ? 0 : undefined}
      className={clsx(
        "rounded-full px-2 py-0.5 text-xs",
        props.tone === "danger" ? "bg-danger/10 text-danger" : "chip text-fg",
        props.title && FOCUS_RING,
      )}
    >
      {props.children}
    </span>
  );
  return props.title ? <Tip content={props.title}>{pill}</Tip> : pill;
}
