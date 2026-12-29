import { expect, it } from "vitest";
import { keyOf } from "./keyOf";

it("gives each thing one key, also when two look the same", () => {
  const a = { name: "a.png" };
  const b = { name: "a.png" };
  expect(keyOf(a)).not.toBe(keyOf(b));
  expect([b, a].map(keyOf)).toEqual([keyOf(b), keyOf(a)]);
});
