import { useMemo, type RefObject } from "react";
import { middleCut } from "./middleCut";
import { useRoom } from "./useRoom";

// [Task M1] A name on a line as wide as the name itself, up to the room the page gives it (a
// model sheet's row or Recent tile, a downloads list's row), cut in its MIDDLE where it has no
// room (`middleCut`), as a model page's tiles are: a line cut at its end hid the quantisation
// that tells two files of one repository apart.

/** Data attributes passed on to a name's line (`data-sheet-name`). */
type DataProps = { [key: `data-${string}`]: string | boolean | undefined };

/** `names`, one list's, as their lines marked `data-cut="<mark>"` inside `container` show
 *  them: each whole where its line has room for it, else cut in its middle, the list's together
 *  so that each still differs from the others. `unmeasured` is the room, in characters, where
 *  nothing is laid out (a test). */
export function useCutNames(container: RefObject<HTMLElement | null>, mark: string, names: readonly string[], unmeasured: number): string[] {
  const key = names.join("\n");
  const room = useRoom(container, mark, unmeasured, key);
  // eslint-disable-next-line react-hooks/exhaustive-deps -- `key` is the names, joined.
  return useMemo(() => middleCut(names, room.room, room.width), [key, room]);
}

/**
 * One name on its line (or `lines` lines): `shown` is what is drawn, `full` what its tooltip
 * says and a screen reader reads. A hidden copy of the whole name, with no words of its own
 * (`data-cut-sizer`: the text is its `::before`), keeps the line as wide as the whole name up to
 * its room, whatever is drawn, which tells `useRoom` whether the name has room. A name drawn
 * whole that is still too wide ends in an ellipsis at the line's end; a cut one is never cut
 * again there. On two lines, a cut name may break anywhere, so that it fills them.
 */
export function CutName(
  props: {
    mark: string;
    full: string;
    shown: string;
    lines?: 1 | 2;
    /** The line's element: a paragraph where the list's line was one. */
    as?: "span" | "p";
    /** [0.5.0 B3] The line's tooltip: the whole name when left out (as before), this text when
     *  given, none when null (an element around it has its own tooltip). */
    title?: string | null;
    className?: string;
  } & DataProps,
) {
  const { mark, full, shown, lines = 1, as: Line = "span", title, className = "", ...data } = props;
  const whole = shown === full;
  const two = lines === 2;
  return (
    <Line
      {...data}
      data-cut={mark}
      data-cut-lines={two ? 2 : undefined}
      title={title === undefined ? full : (title ?? undefined)}
      className={`min-w-0 ${className}`}
    >
      <span
        className={
          two
            ? `line-clamp-2 ${whole ? "break-words" : "break-all"}`
            : `block overflow-hidden whitespace-nowrap${whole ? " text-ellipsis" : ""}`
        }
      >
        {whole ? (
          <bdi dir="ltr">{full}</bdi>
        ) : (
          <>
            <span aria-hidden="true">
              <bdi dir="ltr">{shown}</bdi>
            </span>
            <span className="sr-only">{full}</span>
          </>
        )}
      </span>
      {/* After what is drawn, so that the line's baseline is the drawn name's (a row's kind
          beside it lines up with it). */}
      <span
        aria-hidden
        data-cut-sizer
        data-full={full}
        className={`invisible block h-0 overflow-hidden before:content-[attr(data-full)] ${two ? "break-words" : "whitespace-nowrap"}`}
      />
    </Line>
  );
}
