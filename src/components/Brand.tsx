/** The app's mark: the two overlapping windows of the app icon, the near one lit and the far one
 *  holding the sky, in a dark wall. `live`, over a reply being written: the far
 *  one alone while it is thought about, both once words come. */
export function BrandMark(props: { size?: number; glow?: boolean; live?: boolean }) {
  const size = props.size ?? 24;
  return (
    <span
      aria-hidden
      className={"brand-tile inline-flex shrink-0 items-center justify-center" + (props.live ? " brand-live" : "")}
      // In rem, so it grows with the text beside it.
      style={{ width: `${size / 16}rem`, height: `${size / 16}rem`, borderRadius: "26%" }}
    >
      <svg className="size-[66%]" viewBox="0 0 24 24" fill="none">
        <rect className="brand-far" x="9.5" y="10" width="12" height="9.5" rx="3" />
        <rect className="brand-near" x="2.5" y="4" width="13" height="10.5" rx="3" />
      </svg>
    </span>
  );
}

/** A model's state as two small windows, lit when it is in memory. Beside words that say it. */
export function StateWindow(props: { state: "ready" | "starting" | "failed" | "off" }) {
  return <span aria-hidden data-state={props.state} className="state-window text-border-strong" />;
}
