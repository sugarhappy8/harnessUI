let last = 0;
const keys = new WeakMap<object, number>();

/** A key of its own for a thing that has none (a picture or a file in the message box, of which two
 *  can have one name): the same as long as it is the same thing, wherever it stands in its list. */
export function keyOf(thing: object): number {
  let key = keys.get(thing);
  if (key === undefined) keys.set(thing, (key = ++last));
  return key;
}
