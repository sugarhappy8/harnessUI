/**
 * What tells a model from another model of its name, beside the name in the muted style
 * (`sameName`, known item D15). `shown` is what is drawn (cut in its middle where its line has no
 * room, `cutApart`; by default all of it, which wraps); a screen reader reads it whole after the
 * name, as "(Top folder)", and a cut one has it whole as its tooltip.
 */
export function ApartWords(props: { apart: string; shown?: string | null; className?: string }) {
  const shown = props.shown ?? props.apart;
  return (
    <span data-apart className={`text-fg-muted ${props.className ?? ""}`} title={shown === props.apart ? undefined : props.apart}>
      <span aria-hidden="true">
        <bdi dir="ltr">{shown}</bdi>
      </span>
      <span className="sr-only"> ({props.apart})</span>
    </span>
  );
}
