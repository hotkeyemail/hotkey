import { expect, test } from "bun:test";
import { rowAfterMove } from "./row-after-move";

test("list navigation moves from the selection and enters the list when none is selected", () => {
  const keys = ["a", "b", "c"];
  expect(rowAfterMove(keys, "b", "next")).toBe("c");
  expect(rowAfterMove(keys, "c", "next")).toBe("c");
  expect(rowAfterMove(keys, "b", "previous")).toBe("a");
  expect(rowAfterMove(keys, "b", "first")).toBe("a");
  expect(rowAfterMove(keys, "b", "last")).toBe("c");
  for (const move of ["next", "first"] as const) {
    expect(rowAfterMove(keys, undefined, move)).toBe("a");
  }
  for (const move of ["previous", "last"] as const) {
    expect(rowAfterMove(keys, undefined, move)).toBe("c");
  }
  expect(rowAfterMove([], undefined, "next")).toBeUndefined();
});
