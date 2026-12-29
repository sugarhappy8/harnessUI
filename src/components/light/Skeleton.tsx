/** The shape of something on its way. It shows only after 150 ms, so what comes at once never
 *  flashes; one sheen goes over it while it waits. `className` gives its size: "h-4 w-40". Only a
 *  picture: the words that say what is loading stay (a `sr-only` line, or `aria-busy` on what
 *  fills). `rests`: for what may never come (a read that failed is said elsewhere): the sheen goes
 *  over it for some ten seconds and then the shape keeps still. */
export function Skeleton(props: { className?: string; rests?: boolean }) {
  return <span aria-hidden className={`skeleton block rounded-md ${props.rests ? "skeleton-rests " : ""}${props.className ?? ""}`} />;
}

const WIDTHS = ["w-11/12", "w-4/5", "w-full", "w-2/3", "w-5/6", "w-1/2"];

/** Lines of text on their way. */
export function SkeletonLines(props: { lines?: number; className?: string; rests?: boolean }) {
  return (
    <span aria-hidden className={`flex flex-col gap-2.5 ${props.className ?? ""}`}>
      {Array.from({ length: props.lines ?? 3 }, (_, i) => (
        <Skeleton key={i} rests={props.rests} className={`h-3 ${WIDTHS[i % WIDTHS.length]}`} />
      ))}
    </span>
  );
}
