import { expect, test } from "bun:test";
import { viewLook } from "./view-look";

const base = {
  searching: false,
  unified: undefined,
  category: undefined,
  mailbox: undefined,
  folder: undefined,
  accountColor: undefined,
};

test("the unified trash heading uses the destructive color", () => {
  expect(viewLook({ ...base, unified: "trash" })?.color).toBe("var(--destructive)");
  expect(viewLook({ ...base, unified: "inbox" })?.color).toBeUndefined();
});
