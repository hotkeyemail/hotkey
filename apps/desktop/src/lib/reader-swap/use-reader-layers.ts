import { useCallback, useEffect, useState } from "react";
import {
  advance,
  commitReady,
  heldConversations,
  noReader,
  previewing,
  type ReaderTarget,
} from "./layers";
import { NEIGHBOUR_SETTLE_MS, SETTLE_MS, SWAP_CAP_MS } from "./timing";
import { useSettled } from "./use-settled";

/**
 * Turns the selected conversation into what the reader holds. A conversation is built once the
 * selection has settled, or at once when it is already built ahead or was chosen rather than
 * stepped to (`stepping` is false), and it replaces the one on screen when `ready` is called
 * for it or after [`SWAP_CAP_MS`], whichever comes first. A selection passed over before then
 * is dropped. The `neighbours` are built too, once they have settled, so they open already
 * built. `selected` and `neighbours` must keep their identity while their contents are
 * unchanged.
 */
export function useReaderLayers(
  selected: ReaderTarget | null,
  neighbours: readonly ReaderTarget[],
  stepping: boolean,
) {
  const settledSelection = useSettled(selected, SETTLE_MS);
  const settledNeighbours = useSettled(neighbours, NEIGHBOUR_SETTLE_MS);
  const [state, setState] = useState(noReader);

  const current = advance(state, { selected, settledSelection, settledNeighbours, stepping });
  if (current !== state) {
    setState(current);
  }

  const incomingKey = current.layers.incoming?.key;
  useEffect(() => {
    if (incomingKey === undefined) {
      return;
    }
    const timer = setTimeout(() => setState((now) => commitReady(now, incomingKey)), SWAP_CAP_MS);
    return () => clearTimeout(timer);
  }, [incomingKey]);

  const ready = useCallback((key: string) => setState((now) => commitReady(now, key)), []);
  return {
    layers: current.layers,
    held: heldConversations(current.layers, current.neighbours),
    ready,
    previewing: previewing(selected, current.layers, current.neighbours),
  };
}
