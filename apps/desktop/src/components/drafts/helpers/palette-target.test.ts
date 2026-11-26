import { expect, test } from "bun:test";
import { draftPaletteTarget } from "./palette-target";

const drafts = [{ id: "first" }, { id: "open" }, { id: "focused" }];

test("targets the focused row before the open draft", () => {
  expect(draftPaletteTarget(drafts, "focused", "open")?.id).toBe("focused");
});

test("falls back to the open draft and then the first row when the focus is stale", () => {
  expect(draftPaletteTarget(drafts, "removed", "open")?.id).toBe("open");
  expect(draftPaletteTarget(drafts, null, null)?.id).toBe("first");
  expect(draftPaletteTarget([], "removed", null)).toBeUndefined();
});
