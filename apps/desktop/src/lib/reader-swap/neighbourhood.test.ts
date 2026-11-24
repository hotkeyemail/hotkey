import { expect, test } from "bun:test";
import type { Arrival } from "./arrival";
import { ahead, around, neighbourhood } from "./neighbourhood";

const items = [0, 1, 2, 3, 4, 5, 6, 7, 8];

test("neighbours are the nearest items either side, without the selected one", () => {
  expect(around([0, 1, 2, 3, 4, 5], 2, 2)).toEqual([3, 1, 4, 0]);
});

test("neighbours stop at the ends of the list", () => {
  expect(around([0, 1, 2], 0, 2)).toEqual([1, 2]);
  expect(around([0, 1, 2], 2, 2)).toEqual([1, 0]);
});

test("nothing selected has no neighbours", () => {
  expect(around([0, 1, 2], -1, 2)).toEqual([]);
  expect(ahead([0, 1, 2], -1, "forward", 4)).toEqual([]);
});

test("building ahead goes the way the selection moves, nearest first", () => {
  expect(ahead(items, 1, "forward", 4)).toEqual([2, 3, 4, 5]);
  expect(ahead(items, 6, "backward", 4)).toEqual([5, 4, 3, 2]);
});

test("building ahead stops at the end of the list", () => {
  expect(ahead([0, 1, 2], 1, "forward", 4)).toEqual([2]);
  expect(ahead([0, 1, 2], 1, "backward", 4)).toEqual([0]);
});

test("a chosen selection has two neighbours either side", () => {
  expect(neighbourhood(items, 4, { kind: "chosen" })).toEqual([5, 3, 6, 2]);
});

test("a stepped or jumped selection has four ahead in its direction", () => {
  const stepped: Arrival = { kind: "stepped", direction: "forward" };
  const jumped: Arrival = { kind: "jumped", direction: "backward" };
  expect(neighbourhood(items, 2, stepped)).toEqual([3, 4, 5, 6]);
  expect(neighbourhood(items, 7, jumped)).toEqual([6, 5, 4, 3]);
});
