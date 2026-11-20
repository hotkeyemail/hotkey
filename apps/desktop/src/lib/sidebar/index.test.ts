import { expect, test } from "bun:test";
import { isAccountCollapsed, sidebarLayoutOptions, withAccountCollapsed } from "./index";

test("account sections start unfolded", () => {
  expect(isAccountCollapsed([], 3)).toBe(false);
  expect(isAccountCollapsed([2, 3], 3)).toBe(true);
});

test("folding adds the account once and keeps the list sorted", () => {
  expect(withAccountCollapsed([2, 9], 5, true)).toEqual([2, 5, 9]);
  expect(withAccountCollapsed([2, 5], 5, true)).toEqual([2, 5]);
});

test("unfolding removes only that account", () => {
  expect(withAccountCollapsed([2, 5], 5, false)).toEqual([2]);
  expect(withAccountCollapsed([2], 7, false)).toEqual([2]);
});

test("both layouts are offered, with the per-account layout first", () => {
  expect(sidebarLayoutOptions.map((option) => option.value)).toEqual(["accounts", "grouped"]);
});
