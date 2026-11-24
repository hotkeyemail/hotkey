import { useCallback, useEffect, useState } from "react";

/**
 * How long the selection must rest before the reader builds it. Moving through the list with
 * the keyboard selects every conversation in passing; without a delay each would be built.
 */
export const SETTLE_MS = 120;

/** The longest the reader keeps the previous conversation while the next one gets ready. */
export const SWAP_CAP_MS = 250;

/**
 * How long the selection must rest before its neighbours are built ahead. This is longer than
 * [`SETTLE_MS`], so the conversation being opened is built first.
 */
export const WARM_SETTLE_MS = 300;

/** How many conversations either side of the selection are built ahead. */
export const WARM_RADIUS = 2;

/** The items within `radius` places of `index`, nearest first, without the one at `index`. */
export function neighbours<T>(items: readonly T[], index: number, radius: number): T[] {
  if (index < 0) {
    return [];
  }
  const found: T[] = [];
  for (let distance = 1; distance <= radius; distance++) {
    for (const item of [items[index + distance], items[index - distance]]) {
      if (item !== undefined) {
        found.push(item);
      }
    }
  }
  return found;
}

/** The conversation a reader layer shows. */
export type ReaderTarget = {
  /** Identifies the conversation, see `threadKey`. */
  key: string;
  accountId: number;
  threadId: number;
  subject: string;
};

/**
 * What the reader holds: the conversation on screen, and the one being built out of sight
 * behind it until it is ready to replace it.
 */
export type ReaderLayers = {
  committed: ReaderTarget | null;
  incoming: ReaderTarget | null;
};

export const noLayers: ReaderLayers = { committed: null, incoming: null };

function same(a: ReaderTarget | null, b: ReaderTarget | null): boolean {
  return (
    a === b ||
    (a !== null &&
      b !== null &&
      a.key === b.key &&
      a.accountId === b.accountId &&
      a.threadId === b.threadId &&
      a.subject === b.subject)
  );
}

/**
 * The layers once `wanted` is the settled selection. Nothing on screen is shown at once; a
 * conversation on screen is kept until the new one is committed. Returns `previous` itself
 * when nothing changes, so it can be compared by identity.
 */
export function layersFor(previous: ReaderLayers, wanted: ReaderTarget | null): ReaderLayers {
  let next: ReaderLayers;
  if (wanted === null) {
    next = noLayers;
  } else if (previous.committed === null || previous.committed.key === wanted.key) {
    next = { committed: wanted, incoming: null };
  } else {
    next = { committed: previous.committed, incoming: wanted };
  }
  return same(next.committed, previous.committed) && same(next.incoming, previous.incoming)
    ? previous
    : next;
}

/** The incoming conversation replaces the one on screen. A superseded `key` changes nothing. */
export function commitIncoming(layers: ReaderLayers, key: string): ReaderLayers {
  return layers.incoming?.key === key ? { committed: layers.incoming, incoming: null } : layers;
}

/** `value` once it has stopped changing for `delayMs`. */
export function useSettled<T>(value: T, delayMs: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), delayMs);
    return () => clearTimeout(timer);
  }, [value, delayMs]);
  return settled;
}

/**
 * Turns the selected conversation into the reader's layers. A conversation is built only once
 * the selection has settled, and it replaces the one on screen when `ready` is called for it
 * or after [`SWAP_CAP_MS`], whichever comes first. A selection that is passed over before then
 * is dropped. `target` must keep its identity while its fields are unchanged.
 */
export function useReaderLayers(target: ReaderTarget | null) {
  const settled = useSettled(target, SETTLE_MS);
  const [layers, setLayers] = useState(noLayers);
  // With nothing on screen there is nothing to keep, so the first conversation need not settle.
  const wanted = target === null ? null : layers.committed === null ? target : settled;
  const next = layersFor(layers, wanted);
  if (next !== layers) {
    // Adjusted while rendering, so the first conversation never shows an empty frame.
    setLayers(next);
  }
  const incomingKey = layers.incoming?.key;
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
  return { layers: next, ready };
}
