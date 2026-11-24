import { expect, test } from "bun:test";
import {
  advance,
  commitIncoming,
  commitReady,
  heldConversations,
  layersFor,
  neighboursToHold,
  noLayers,
  noReader,
  previewing,
  type ReaderInput,
  type ReaderTarget,
  readerTarget,
  selectionToShow,
} from "./layers";

function target(threadId: number, subject = `Thread ${threadId}`): ReaderTarget {
  return readerTarget(1, threadId, subject);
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

test("with nothing on screen the selection is followed at once", () => {
  expect(selectionToShow(target(2), target(1), noLayers, [], true)).toEqual(target(2));
});

test("a held conversation is followed at once, any other once it has rested", () => {
  const shown = layersFor(noLayers, target(1));
  const held = [target(2)];
  expect(selectionToShow(target(2), target(1), shown, held, true)).toEqual(target(2));
  expect(selectionToShow(target(3), target(1), shown, held, true)).toEqual(target(1));
  expect(selectionToShow(target(3), target(3), shown, held, true)).toEqual(target(3));
  expect(selectionToShow(null, target(1), shown, held, true)).toBeNull();
});

test("a conversation that was chosen is followed at once, without resting", () => {
  const shown = layersFor(noLayers, target(1));
  expect(selectionToShow(target(5), target(1), shown, [], false)).toEqual(target(5));
});

test("a selection that moves past the incoming conversation drops it", () => {
  const building = layersFor(layersFor(noLayers, target(1)), target(2));
  const wanted = selectionToShow(target(3), target(2), building, [], true);
  expect(layersFor(building, wanted)).toEqual({ committed: target(1), incoming: null });
});

test("the first conversation stays shown while the settled selection is still empty", () => {
  const shown = layersFor(noLayers, target(1));
  const wanted = selectionToShow(target(1), null, shown, [], true);
  expect(wanted).toEqual(target(1));
  expect(layersFor(shown, wanted)).toBe(shown);
});

test("held conversations keep their order whatever role each plays", () => {
  const [a, b, c, d] = [target(1), target(2), target(3), target(4)];
  const before = heldConversations({ committed: b, incoming: null }, [c, a, d]);
  const after = heldConversations({ committed: c, incoming: null }, [b, d, a]);
  expect(before.map((conversation) => conversation.key)).toEqual(["1:1", "1:2", "1:3", "1:4"]);
  expect(after.map((conversation) => conversation.key)).toEqual(["1:1", "1:2", "1:3", "1:4"]);
});

test("a conversation that is committed and a neighbour is held once", () => {
  const a = target(1);
  expect(heldConversations({ committed: a, incoming: a }, [a])).toEqual([a]);
});

test("neighbours are built once nothing is being built for the screen", () => {
  const shown = layersFor(noLayers, target(1));
  const neighbours = [target(2), target(3)];
  expect(neighboursToHold(neighbours, shown, [])).toEqual(neighbours);
});

test("a conversation being built for the screen keeps the neighbours held until now", () => {
  const building = layersFor(layersFor(noLayers, target(1)), target(5));
  const held = [target(2), target(3)];
  expect(neighboursToHold([target(4), target(6)], building, held)).toEqual(held);
});

test("a selection withheld while a key is held is previewed", () => {
  const shown = layersFor(noLayers, target(1));
  expect(previewing(target(9), shown, [target(2), target(3)])).toBe(true);
});

test("a selection built ahead is not previewed, it replaces the one on screen at once", () => {
  const shown = layersFor(noLayers, target(1));
  expect(previewing(target(2), shown, [target(2), target(3)])).toBe(false);
});

test("the conversation on screen, the first one and an empty selection are not previewed", () => {
  const shown = layersFor(noLayers, target(1));
  expect(previewing(target(1), shown, [])).toBe(false);
  expect(previewing(target(1), noLayers, [])).toBe(false);
  expect(previewing(null, shown, [])).toBe(false);
});

test("a selection stays previewed while it is built behind the conversation on screen", () => {
  const building = layersFor(layersFor(noLayers, target(1)), target(9));
  expect(previewing(target(9), building, [target(2)])).toBe(true);
});

function input(selected: ReaderTarget | null, overrides: Partial<ReaderInput> = {}): ReaderInput {
  return {
    selected,
    settledSelection: selected,
    settledNeighbours: [],
    stepping: false,
    ...overrides,
  };
}

test("the reader shows the first selection at once", () => {
  const state = advance(noReader, input(target(1)));
  expect(state.layers).toEqual({ committed: target(1), incoming: null });
});

test("advancing with the same input changes nothing", () => {
  const state = advance(noReader, input(target(1), { settledNeighbours: [target(2)] }));
  expect(advance(state, input(target(1), { settledNeighbours: [target(2)] }))).toBe(state);
});

test("neighbours equal in content do not replace the held ones", () => {
  const state = advance(noReader, input(target(1), { settledNeighbours: [target(2), target(3)] }));
  const refreshed = input(target(1), { settledNeighbours: [target(2), target(3)] });
  expect(advance(state, refreshed)).toBe(state);
});

test("stepping onto a neighbour built ahead opens it without a preview", () => {
  const start = advance(noReader, input(target(1), { settledNeighbours: [target(2), target(3)] }));
  const stepped = advance(
    start,
    input(target(2), {
      settledSelection: target(1),
      settledNeighbours: [target(2), target(3)],
      stepping: true,
    }),
  );
  expect(stepped.layers).toEqual({ committed: target(1), incoming: target(2) });
  expect(previewing(target(2), stepped.layers, stepped.neighbours)).toBe(false);
});

test("a conversation opening keeps the neighbours held until it is shown", () => {
  const start = advance(noReader, input(target(1), { settledNeighbours: [target(2), target(3)] }));
  const nearNew = [target(10), target(11)];
  const opening = advance(start, input(target(9), { settledNeighbours: nearNew }));
  expect(opening.layers.incoming).toEqual(target(9));
  expect(opening.neighbours).toEqual([target(2), target(3)]);

  const passedOver = advance(opening, input(target(10), { settledNeighbours: nearNew }));
  expect(passedOver.layers.incoming).toEqual(target(10));
  expect(passedOver.neighbours).toEqual([target(2), target(3)]);

  const shown = commitReady(passedOver, "1:10");
  expect(shown.layers).toEqual({ committed: target(10), incoming: null });
  expect(advance(shown, input(target(10), { settledNeighbours: nearNew })).neighbours).toEqual(
    nearNew,
  );
});

test("a ready signal for a superseded conversation changes nothing", () => {
  const start = advance(noReader, input(target(1)));
  const opening = advance(start, input(target(2)));
  expect(commitReady(opening, "1:9")).toBe(opening);
});
