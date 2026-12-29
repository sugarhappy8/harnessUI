import { Component, type RefObject } from "react";
import { canMove, EASE, MOTION, move } from "../../lib/motion";

type Key = string | number;
interface Place {
  el: HTMLElement;
  top: number;
  left: number;
  width: number;
  height: number;
}

/** The most items that are followed: past it only what is new fades in. */
const LIMIT = 60;
/** The most that fade out, and that wait for each other coming in. */
const LEAVING = 6;
const STAGGER = { ms: 22, steps: 6 };

/** Where each `data-item` of `list` stands, from the list's own corner, wherever it is scrolled. */
function places(list: HTMLElement, limit: number): Map<string, Place> {
  const found = new Map<string, Place>();
  const box = list.getBoundingClientRect();
  const items = list.querySelectorAll<HTMLElement>("[data-item]");
  for (let i = 0; i < items.length && i < limit; i++) {
    const el = items[i]!;
    const r = el.getBoundingClientRect();
    found.set(el.dataset.item!, {
      el,
      top: r.top - box.top + list.scrollTop,
      left: r.left - box.left + list.scrollLeft,
      width: r.width,
      height: r.height,
    });
  }
  return found;
}

/** The marks the kit's own rules colour a part by: a copy keeps them, or a finished bar would turn
 *  back to the lamp's colour as it goes. */
const DRAWN_BY = new Set(["data-tone", "data-progress", "data-unknown", "data-selected", "data-state"]);

/** A picture of an item that has gone, fading where it stood. The item itself is off the page
 *  already, so nothing waits for this: it holds no focus, no name and no mark a test could find. */
function fadeAway(list: HTMLElement, was: Place): void {
  const ghost = was.el.cloneNode(true) as HTMLElement;
  for (const el of [ghost, ...ghost.querySelectorAll<HTMLElement>("*")]) {
    for (const { name } of [...el.attributes]) {
      if (name === "id" || name === "role" || (name.startsWith("data-") && !DRAWN_BY.has(name))) el.removeAttribute(name);
    }
    // A copy is new to the page: without this it would come in again as it goes.
    el.classList.remove("enter", "enter-fade", "exposed");
    el.dataset.entered = "";
  }
  ghost.setAttribute("aria-hidden", "true");
  ghost.inert = true;
  ghost.style.cssText = `position:absolute;margin:0;pointer-events:none;top:${was.top}px;left:${was.left}px;width:${was.width}px;height:${was.height}px`;
  // Not first and not last where the list has two items left: rules for its ends (a gap, a rule
  // between rows) still find the real ones, so nothing under the list jumps.
  list.insertBefore(ghost, list.lastElementChild);
  const going = move(ghost, [{ opacity: 1 }, { opacity: 0, transform: "scale(0.98)" }], { ms: MOTION.quick, ease: "ease-out" });
  if (!going) {
    ghost.remove();
    return;
  }
  going.onfinish = going.oncancel = () => ghost.remove();
}

/** A list that shows what happened to it: a new item comes in, one that goes fades where it stood,
 *  and the rest glide to their new places. Put it anywhere inside the component that draws the list,
 *  give each item `data-item={its key}`, the list `relative`, and here the keys in their order:
 *
 *      <ul ref={list} className="relative">{chats.map((c) => <li key={c.id} data-item={c.id} />)}</ul>
 *      <ListMotion list={list} items={chats.map((c) => c.id)} />
 *
 *  The page is right before anything moves: focus, tests and the next click never wait. Only the
 *  items in the window move. `still` while the change is not worth showing (a search as it is
 *  typed). Nothing moves as the list is first drawn. */
export class ListMotion extends Component<{
  list: RefObject<HTMLElement | null>;
  items: readonly Key[];
  still?: boolean;
  limit?: number;
}> {
  // The one moment React gives to look at the page as it was, after everything is worked out and
  // before anything is changed.
  override getSnapshotBeforeUpdate(prev: Readonly<{ items: readonly Key[] }>): Map<string, Place> | null {
    const { items, still, list, limit = LIMIT } = this.props;
    const same = items.length === prev.items.length && items.every((key, i) => key === prev.items[i]);
    if (same || still || !canMove(list.current)) return null;
    return places(list.current as HTMLElement, limit);
  }

  override componentDidUpdate(_prev: unknown, _state: unknown, before: Map<string, Place> | null): void {
    const list = this.props.list.current;
    if (!before || !list) return;
    const now = places(list, this.props.limit ?? LIMIT);
    const kept = [...now.keys()].some((key) => before.has(key));
    const inSight = (top: number, height: number) => {
      const at = top - list.scrollTop + list.getBoundingClientRect().top;
      return at + height > 0 && at < window.innerHeight;
    };
    let fresh = 0;
    for (const [key, at] of now) {
      const was = before.get(key);
      if (was) {
        const x = was.left - at.left;
        const y = was.top - at.top;
        if (Math.abs(x) + Math.abs(y) < 1 || !(inSight(was.top, was.height) || inSight(at.top, at.height))) continue;
        move(at.el, [{ transform: `translate(${x}px, ${y}px)` }, { transform: "none" }], { ms: MOTION.base, ease: EASE.out, name: "list" });
      } else if (inSight(at.top, at.height)) {
        move(at.el, [{ opacity: 0, transform: "translateY(6px)" }, {}], {
          ms: MOTION.base,
          delay: Math.min(fresh++, STAGGER.steps) * STAGGER.ms,
          name: "list",
        });
      }
    }
    // Another list altogether: what was there does not linger over it.
    if (!kept) return;
    let leaving = 0;
    for (const [key, was] of before) {
      if (now.has(key) || leaving >= LEAVING || !inSight(was.top, was.height)) continue;
      leaving += 1;
      fadeAway(list, was);
    }
  }

  override render(): null {
    return null;
  }
}
