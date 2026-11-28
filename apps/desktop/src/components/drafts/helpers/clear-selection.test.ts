import { expect, test } from "bun:test";
import { collapsed } from "../../../lib/list-selection";
import { clearSelection } from "./clear-selection";

test("clearing a selection keeps the cursor where it is when the clear applies", () => {
  const latest = { key: "moved-to", list: { anchor: "first", picked: new Set(["first"]) } };

  expect(clearSelection(latest)).toEqual({ key: "moved-to", list: collapsed("moved-to") });
});
