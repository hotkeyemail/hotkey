import { describe, expect, test } from "bun:test";
import { extendTo } from "../../../lib/list-selection";
import { type InboxSelection, landIfCurrent, selectOnly } from "./landing";

const view = "/false";

/** Lands on `landing` after a save during which the person may have chosen something else. */
async function landAfterSave(meanwhile?: (current: InboxSelection) => InboxSelection) {
  const started = selectOnly("b", view);
  let current = started;
  const save = Promise.withResolvers<void>();
  const landed = save.promise.then(() => {
    current = landIfCurrent(current, started, "c");
  });
  const newer = meanwhile?.(current);
  current = newer ?? current;
  save.resolve();
  await landed;
  return { current, newer };
}

describe("landing after an action", () => {
  test("moves to the landing row when nothing else was selected", async () => {
    const { current } = await landAfterSave();
    expect(current).toEqual(selectOnly("c", view));
  });

  test("keeps a conversation selected while the action ran", async () => {
    const { current, newer } = await landAfterSave(() => selectOnly("a", view));
    expect(newer).toBeDefined();
    expect(current).toBe(newer as InboxSelection);
  });

  test("keeps a view opened while the action ran", async () => {
    const { current, newer } = await landAfterSave((selection) => ({
      ...selection,
      view: "/true",
    }));
    expect(newer).toBeDefined();
    expect(current).toBe(newer as InboxSelection);
  });

  test("keeps a newer range whose cursor is still the same conversation", async () => {
    const { current, newer } = await landAfterSave((selection) => ({
      ...selection,
      list: extendTo(selection.list, ["a", "b", "c"], "b", "c"),
    }));
    expect(newer).toBeDefined();
    expect(current).toBe(newer as InboxSelection);
  });

  test("can land on no conversation", () => {
    const started = selectOnly("b", view);
    expect(landIfCurrent(started, started, null)).toEqual(selectOnly(null, view));
  });
});
