import { expect, test } from "bun:test";
import { printable } from "./report";

test("keeps commit text from forming workflow commands", () => {
  expect(printable("a\r::error::b\n##[group]c")).toBe("a : :error: :b ## [group]c");
});
