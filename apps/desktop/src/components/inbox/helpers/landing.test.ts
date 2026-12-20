import { describe, expect, test } from "bun:test";
import { extendTo } from "../../../lib/list-selection";
import { type InboxSelection, landIfCurrent, selectOnly } from "./landing";

const view = "/false";
const started = selectOnly("b", view);

/** Starts an action on `started`, selects `meanwhile` while it saves, and then lands on "c". */
async function landAfterSave(meanwhile: InboxSelection): Promise<InboxSelection> {
  let current = started;
  const save = Promise.withResolvers<void>();
  const landed = save.promise.then(() => {
    current = landIfCurrent(current, started, "c");
  });
  current = meanwhile;
  save.resolve();
  await landed;
  return current;
}

describe("landing after an action", () => {
  test("moves to the landing row when nothing else was selected", async () => {
    expect(await landAfterSave(started)).toEqual(selectOnly("c", view));
  });

  test("keeps a conversation selected while the action ran", async () => {
    const newer = selectOnly("a", view);
    expect(await landAfterSave(newer)).toBe(newer);
  });

  test("keeps a view opened while the action ran", async () => {
    const newer = { ...started, view: "/true" };
    expect(await landAfterSave(newer)).toBe(newer);
  });

  test("keeps a newer range whose cursor is still the same conversation", async () => {
    const newer = { ...started, list: extendTo(started.list, ["a", "b", "c"], "b", "c") };
    expect(await landAfterSave(newer)).toBe(newer);
  });

  test("can land on no conversation", () => {
    expect(landIfCurrent(started, started, null)).toEqual(selectOnly(null, view));
  });
});
