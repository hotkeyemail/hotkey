import { expect, test } from "bun:test";
import { draftListCursor } from "./list-cursor";

const drafts = ["first", "open", "focused"];

test("targets the focused row before the open draft", () => {
  expect(draftListCursor(drafts, "focused", "open")).toBe("focused");
});

test("falls back to the open draft and then the first row when the focus is stale", () => {
  expect(draftListCursor(drafts, "removed", "open")).toBe("open");
  expect(draftListCursor(drafts, null, null)).toBe("first");
  expect(draftListCursor([], "removed", null)).toBeUndefined();
});
