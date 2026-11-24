import { useCallback, useEffect, useRef, useState } from "react";
import {
  commitIncoming,
  heldConversations,
  layersFor,
  neighboursToHold,
  noLayers,
  previewing,
  type ReaderTarget,
  selectionToShow,
} from "./layers";
import { NEIGHBOUR_SETTLE_MS, SETTLE_MS, SWAP_CAP_MS } from "./timing";
import { useSettled } from "./use-settled";

/**
 * Turns the selected conversation into what the reader holds. A conversation is built once the
 * selection has settled, or at once when it is already held or was chosen rather than stepped
 * to (`stepping` is false), and it replaces the one on screen when `ready` is called for it or
 * after [`SWAP_CAP_MS`], whichever comes first. A selection passed over before then is dropped.
 * The `neighbours` are held too, once they have settled, so they open already built. `selected`
 * and `neighbours` must keep their identity while their contents are unchanged.
 */
export function useReaderLayers(
  selected: ReaderTarget | null,
  neighbours: readonly ReaderTarget[],
  stepping: boolean,
) {
  const settledSelection = useSettled(selected, SETTLE_MS);
  const settledNeighbours = useSettled(neighbours, NEIGHBOUR_SETTLE_MS);
  const [layers, setLayers] = useState(noLayers);
  const heldNow = useRef<readonly ReaderTarget[]>([]);
  const heldNeighbours = useRef<readonly ReaderTarget[]>([]);

  const wanted = selectionToShow(
    selected,
    settledSelection,
    layers,
    new Set(heldNow.current.map((conversation) => conversation.key)),
    stepping,
  );
  const current = layersFor(layers, wanted);
  if (current !== layers) {
    // Adjusted while rendering, so the first conversation never shows an empty frame.
    setLayers(current);
  }
  const neighbourList = neighboursToHold(settledNeighbours, current, heldNeighbours.current);
  const held = heldConversations(current, neighbourList);
  useEffect(() => {
    heldNow.current = held;
    heldNeighbours.current = neighbourList;
  });

  const incomingKey = current.incoming?.key;
  useEffect(() => {
    if (incomingKey === undefined) {
      return;
    }
    const timer = setTimeout(
      () => setLayers((now) => commitIncoming(now, incomingKey)),
      SWAP_CAP_MS,
    );
    return () => clearTimeout(timer);
  }, [incomingKey]);

  const ready = useCallback((key: string) => setLayers((now) => commitIncoming(now, key)), []);
  return {
    layers: current,
    held,
    ready,
    previewing: previewing(selected, current, heldNeighbours.current),
  };
}
