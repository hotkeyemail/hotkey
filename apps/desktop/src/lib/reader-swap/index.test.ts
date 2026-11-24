import { expect, test } from "bun:test";
import {
  builtConversations,
  commitIncoming,
  isThreadReady,
  layersFor,
  neighbours,
  noLayers,
  type ReaderTarget,
} from "./index";

function target(threadId: number, subject = `Thread ${threadId}`): ReaderTarget {
  return { key: `1:${threadId}`, accountId: 1, threadId, subject };
}

test("the first conversation is shown at once", () => {
  expect(layersFor(noLayers, target(1))).toEqual({ committed: target(1), incoming: null });
});

test("another conversation is built behind the one on screen", () => {
  const shown = layersFor(noLayers, target(1));
  expect(layersFor(shown, target(2))).toEqual({ committed: target(1), incoming: target(2) });
});

test("a conversation passed over before it is ready is dropped", () => {
  const building = layersFor(layersFor(noLayers, target(1)), target(2));
  expect(layersFor(building, target(3))).toEqual({ committed: target(1), incoming: target(3) });
  expect(commitIncoming(building, "1:3")).toBe(building);
});

test("returning to the conversation on screen drops the incoming one", () => {
  const building = layersFor(layersFor(noLayers, target(1)), target(2));
  expect(layersFor(building, target(1))).toEqual({ committed: target(1), incoming: null });
});

test("a ready conversation replaces the one on screen", () => {
  const building = layersFor(layersFor(noLayers, target(1)), target(2));
  const committed = commitIncoming(building, "1:2");
  expect(committed).toEqual({ committed: target(2), incoming: null });
  expect(layersFor(committed, target(2))).toBe(committed);
});

test("unchanged input keeps the same layers", () => {
  const shown = layersFor(noLayers, target(1));
  expect(layersFor(shown, target(1))).toBe(shown);
  const building = layersFor(shown, target(2));
  expect(layersFor(building, target(2))).toBe(building);
});

test("a changed subject refreshes the conversation on screen", () => {
  const shown = layersFor(noLayers, target(1));
  expect(layersFor(shown, target(1, "Renamed")).committed?.subject).toBe("Renamed");
});

test("nothing selected clears both layers", () => {
  const building = layersFor(layersFor(noLayers, target(1)), target(2));
  expect(layersFor(building, null)).toBe(noLayers);
});

test("neighbours are the nearest items either side, without the selected one", () => {
  expect(neighbours([0, 1, 2, 3, 4, 5], 2, 2)).toEqual([3, 1, 4, 0]);
});

test("neighbours stop at the ends of the list", () => {
  expect(neighbours([0, 1, 2], 0, 2)).toEqual([1, 2]);
  expect(neighbours([0, 1, 2], 2, 2)).toEqual([1, 0]);
});

test("nothing selected has no neighbours", () => {
  expect(neighbours([0, 1, 2], -1, 2)).toEqual([]);
});

test("a thread is ready once its open messages are loaded, sized and know their attachments", () => {
  const frame = { open: true, needsFrame: true, sized: true, attachmentsLoaded: true };
  expect(isThreadReady({ loaded: true, frames: [frame] })).toBe(true);
  expect(isThreadReady({ loaded: false, frames: [] })).toBe(false);
  expect(isThreadReady({ loaded: true, frames: [{ ...frame, sized: false }] })).toBe(false);
  expect(isThreadReady({ loaded: true, frames: [{ ...frame, attachmentsLoaded: false }] })).toBe(
    false,
  );
});

test("a closed message, or one with no frame, does not hold the thread back", () => {
  const frame = { open: true, needsFrame: false, sized: false, attachmentsLoaded: true };
  expect(isThreadReady({ loaded: true, frames: [frame] })).toBe(true);
  expect(
    isThreadReady({
      loaded: true,
      frames: [{ open: false, needsFrame: true, sized: false, attachmentsLoaded: false }],
    }),
  ).toBe(true);
});

test("built conversations keep their order whatever role each plays", () => {
  const [a, b, c, d] = [target(1), target(2), target(3), target(4)];
  const before = builtConversations({ committed: b, incoming: null }, [c, a, d]);
  const after = builtConversations({ committed: c, incoming: null }, [b, d, a]);
  expect(before.map((layer) => layer.key)).toEqual(["1:1", "1:2", "1:3", "1:4"]);
  expect(after.map((layer) => layer.key)).toEqual(["1:1", "1:2", "1:3", "1:4"]);
});

test("a conversation that is committed and a neighbour is built once", () => {
  const a = target(1);
  expect(builtConversations({ committed: a, incoming: a }, [a])).toEqual([a]);
});
