import { describe, expect, it } from "bun:test";
import { dragLayout, dropOrder, moveItem, shiftOf, targetIndex } from "./sortable";

const boxes = [0, 1, 2, 3].map((index) => ({ top: index * 50, height: 40 }));

describe("moveItem", () => {
  it("moves an item and clamps the place", () => {
    expect(moveItem([1, 2, 3], 0, 2)).toEqual([2, 3, 1]);
    expect(moveItem([1, 2, 3], 2, 0)).toEqual([3, 1, 2]);
    expect(moveItem([1, 2, 3], 0, 99)).toEqual([2, 3, 1]);
    expect(moveItem([1, 2, 3], 5, 0)).toEqual([1, 2, 3]);
  });
});

describe("targetIndex", () => {
  it("keeps the place until the center crosses a neighbour's middle", () => {
    expect(targetIndex(boxes, 1, 0)).toBe(1);
    expect(targetIndex(boxes, 1, 49)).toBe(1);
    expect(targetIndex(boxes, 1, 51)).toBe(2);
    expect(targetIndex(boxes, 1, -51)).toBe(0);
  });

  it("can pass several items in one drag", () => {
    expect(targetIndex(boxes, 0, 151)).toBe(3);
    expect(targetIndex(boxes, 3, -200)).toBe(0);
  });

  it("is harmless for an unknown item", () => {
    expect(targetIndex(boxes, 9, 10)).toBe(9);
  });
});

describe("shiftOf", () => {
  it("slides the items between the old and new place out of the way", () => {
    expect(shiftOf(2, 1, 3, 50)).toBe(-50);
    expect(shiftOf(3, 1, 3, 50)).toBe(-50);
    expect(shiftOf(0, 1, 3, 50)).toBe(0);
    expect(shiftOf(1, 3, 1, 50)).toBe(50);
    expect(shiftOf(2, 3, 1, 50)).toBe(50);
    expect(shiftOf(3, 3, 1, 50)).toBe(0);
  });

  it("leaves everything when nothing moved", () => {
    for (let index = 0; index < 4; index++) {
      expect(shiftOf(index, 2, 2, 50)).toBe(0);
    }
  });
});

it("moves a tall card past a short card by the short height while displacing its sibling by the tall height", () => {
  const varied = [
    { top: 0, height: 80 },
    { top: 90, height: 200 },
    { top: 300, height: 80 },
  ];
  expect(dragLayout(varied, 1, 2)).toEqual({ step: 210, offset: 90 });
  expect(shiftOf(2, 1, 2, dragLayout(varied, 1, 2).step)).toBe(-210);
  expect(dragLayout(varied, 1, 0)).toEqual({ step: 210, offset: -90 });
  expect(dragLayout(varied, 2, 0)).toEqual({ step: 90, offset: -300 });
});

it("preserves undefined values and ignores missing sources", () => {
  expect(moveItem([undefined, 1], 0, 1)).toEqual([1, undefined]);
  expect(moveItem([1, 2], -1, 0)).toEqual([1, 2]);
});
it("cancels a drop when account membership or order changes before settlement", () => {
  expect(dropOrder([1, 2], [1, 2, 3], 1, 1)).toBeNull();
  expect(dropOrder([1, 2], [1], 1, 1)).toBeNull();
  expect(dropOrder([1, 2], [2, 1], 1, 1)).toBeNull();
  expect(dropOrder([1, 2], [1, 2], 1, 1)).toEqual([2, 1]);
});
