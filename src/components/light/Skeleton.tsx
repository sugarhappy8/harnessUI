/** The shape of something on its way. It shows only after 150 ms, so what comes at once never
 *  flashes; one sheen goes over it while it waits. `className` gives its size: "h-4 w-40". Only a
 *  picture: the words that say what is loading stay (a `sr-only` line, or `aria-busy` on what
 *  fills). */
export function Skeleton(props: { className?: string }) {
  return <span aria-hidden className={`skeleton block rounded-md ${props.className ?? ""}`} />;
}

const WIDTHS = ["w-11/12", "w-4/5", "w-full", "w-2/3", "w-5/6", "w-1/2"];

/** Lines of text on their way. */
export function SkeletonLines(props: { lines?: number; className?: string }) {
  return (
    <span aria-hidden className={`flex flex-col gap-2.5 ${props.className ?? ""}`}>
      {Array.from({ length: props.lines ?? 3 }, (_, i) => (
        <Skeleton key={i} className={`h-3 ${WIDTHS[i % WIDTHS.length]}`} />
      ))}
    </span>
  );
}
