import { expect, test } from "bun:test";
import { clampListWidth, MAX_LIST_WIDTH, MIN_LIST_WIDTH } from "./list-width";

test("the list leaves the reader room inside the workspace, not the whole window", () => {
  // A 900px workspace keeps 360px for the reader, so the list stops at 540px.
  expect(clampListWidth(700, 900)).toBe(540);
  expect(clampListWidth(400, 900)).toBe(400);
  expect(clampListWidth(2000, 2000)).toBe(MAX_LIST_WIDTH);
  // A workspace too narrow for both still keeps the list at its minimum.
  expect(clampListWidth(500, 500)).toBe(MIN_LIST_WIDTH);
});
