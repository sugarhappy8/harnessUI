import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { canMove, EASE, MOTION, move } from "../../lib/motion";

const SHUT = { gridTemplateRows: "0fr", opacity: 0 };
const OPEN = { gridTemplateRows: "1fr", opacity: 1 };

/** Something under a heading that opens and closes: its row opens over 200 ms and closes over 140.
 *  Closed, it is not on the page. While it closes nobody can reach it (`inert`), and it goes at
 *  once where nothing moves, so what follows a close never waits. Nothing moves for one that is
 *  open as it is first drawn. */
export function Reveal(props: { open: boolean; className?: string; children: ReactNode }) {
  const { open } = props;
  const box = useRef<HTMLDivElement>(null);
  const [drawn, setDrawn] = useState(open);
  if (open && !drawn) setDrawn(true);
  const was = useRef(open);

  useLayoutEffect(() => {
    if (was.current === open) return;
    was.current = open;
    if (open) {
      move(box.current, [SHUT, OPEN], { ms: MOTION.base, ease: EASE.out, name: "reveal" });
      return;
    }
    const closing = canMove(box.current)
      ? move(box.current, [OPEN, SHUT], { ms: MOTION.quick, ease: "ease-in", name: "reveal" })
      : null;
    if (!closing) {
      setDrawn(false);
      return;
    }
    let live = true;
    closing.onfinish = () => live && setDrawn(false);
    return () => {
      live = false;
    };
  }, [open]);

  if (!drawn) return null;
  return (
    <div ref={box} className={`reveal ${props.className ?? ""}`} inert={!open} data-shut={open ? undefined : ""}>
      <div>{props.children}</div>
    </div>
  );
}
