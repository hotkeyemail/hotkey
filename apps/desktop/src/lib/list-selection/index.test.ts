import { describe, expect, test } from "bun:test";
import {
  afterFocus,
  allHave,
  collapsed,
  extendTo,
  isSelecting,
  keysKeptUnread,
  landingAfterRemoval,
  selectAll,
  selectedKeys,
  toggleKey,
  toggleMode,
  unselected,
} from "./index";

const order = ["a", "b", "c", "d", "e"];

describe("list selection", () => {
  test("outside select mode only the cursor row is selected", () => {
    expect(selectedKeys(unselected, order, "c")).toEqual(["c"]);
    expect(selectedKeys(unselected, order, undefined)).toEqual([]);
  });

  test("the mode key selects the cursor row and a second press leaves it", () => {
    const started = toggleMode(unselected, "b");
    expect(isSelecting(started)).toBe(true);
    expect(selectedKeys(started, order, "b")).toEqual(["b"]);
    expect(isSelecting(toggleMode(started, "b"))).toBe(false);
  });

  test("extending grows from the anchor in either direction", () => {
    const started = toggleMode(unselected, "c");
    const down = extendTo(started, order, "c", "e");
    expect(selectedKeys(down, order, "e")).toEqual(["c", "d", "e"]);
    const up = extendTo(down, order, "e", "a");
    expect(selectedKeys(up, order, "a")).toEqual(["a", "b", "c"]);
  });

  test("moving back toward the anchor shrinks the range", () => {
    let selection = toggleMode(unselected, "a");
    selection = extendTo(selection, order, "a", "b");
    selection = extendTo(selection, order, "b", "c");
    selection = extendTo(selection, order, "c", "d");
    selection = extendTo(selection, order, "d", "c");
    expect(selectedKeys(selection, order, "c")).toEqual(["a", "b", "c"]);
  });

  test("extending from outside select mode uses the anchor that followed the cursor", () => {
    const extended = extendTo(collapsed("b"), order, "b", "d");
    expect(isSelecting(extended)).toBe(true);
    expect(selectedKeys(extended, order, "d")).toEqual(["b", "c", "d"]);
  });

  test("extending from an anchor that left the list continues from the cursor", () => {
    const started = extendTo(toggleMode(unselected, "b"), order, "b", "c");
    const refreshed = ["a", "c", "d", "e"];
    const extended = extendTo(started, refreshed, "c", "e");
    expect(extended.anchor).toBe("c");
    expect(selectedKeys(extended, refreshed, "e")).toEqual(["c", "d", "e"]);
  });

  test("toggling a row keeps the cursor row selected and moves the anchor", () => {
    const toggled = toggleKey(unselected, order, "a", "c");
    expect(selectedKeys(toggled, order, "c")).toEqual(["a", "c"]);
    expect(toggled.anchor).toBe("c");
    const removed = toggleKey(toggled, order, "c", "a");
    expect(selectedKeys(removed, order, "c")).toEqual(["c"]);
  });

  test("toggling the last selected row ends select mode", () => {
    const toggled = toggleKey(unselected, order, "a", "a");
    expect(isSelecting(toggled)).toBe(false);
  });

  test("a range from the anchor replaces scattered picks", () => {
    const scattered = toggleKey(toggleKey(unselected, order, "a", "c"), order, "c", "e");
    const ranged = extendTo(scattered, order, "e", "d");
    expect(selectedKeys(ranged, order, "d")).toEqual(["d", "e"]);
  });

  test("selecting all selects every row and keeps the anchor", () => {
    const all = selectAll(collapsed("b"), order, "b");
    expect(selectedKeys(all, order, "b")).toEqual(order);
    expect(all.anchor).toBe("b");
  });

  test("rows that left the list are no longer selected", () => {
    const selection = extendTo(toggleMode(unselected, "a"), order, "a", "c");
    expect(selectedKeys(selection, ["a", "c", "d"], "c")).toEqual(["a", "c"]);
  });

  test("focusing the row of a range just started keeps the range", () => {
    const started = extendTo(collapsed("b"), order, "b", "c");
    expect(afterFocus(started, "c")).toBe(started);
  });

  test("focusing the row already selected leaves the selection untouched", () => {
    const current = collapsed("d");

    expect(afterFocus(current, "d")).toBe(current);
  });

  test("focusing a row outside select mode makes it the only selected row", () => {
    const focused = afterFocus(collapsed("a"), "d");
    expect(isSelecting(focused)).toBe(false);
    expect(focused.anchor).toBe("d");
  });

  test("the cursor lands below the removed rows, else above", () => {
    expect(landingAfterRemoval(order, ["b", "c"])).toBe("d");
    expect(landingAfterRemoval(order, ["d", "e"])).toBe("c");
    expect(landingAfterRemoval(order, ["a", "c"])).toBe("d");
    expect(landingAfterRemoval(order, ["a", "e"])).toBe("b");
    expect(landingAfterRemoval(order, ["a", "c", "e"])).toBe("b");
    expect(landingAfterRemoval(order, order)).toBeUndefined();
    expect(landingAfterRemoval(order, [])).toBeUndefined();
  });

  test("only an explicit mark-unread keeps conversations from being read again on open", () => {
    expect(keysKeptUnread({ kind: "setUnread", unread: true }, ["a", "b"])).toEqual(["a", "b"]);
    expect(keysKeptUnread({ kind: "setUnread", unread: false }, ["a"])).toEqual([]);
    expect(keysKeptUnread({ kind: "move", folder: "archive" }, ["a"])).toEqual([]);
  });

  test("a toggle flips only when every selected thread has the state", () => {
    expect(allHave([true, true])).toBe(true);
    expect(allHave([true, false])).toBe(false);
    expect(allHave([])).toBe(false);
  });
});
