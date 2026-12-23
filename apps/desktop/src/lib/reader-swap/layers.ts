import { threadKey } from "../conversations";

/** The conversation a reader layer shows. */
export type ReaderTarget = {
  /** Identifies the conversation, see `threadKey`. */
  key: string;
  accountId: number;
  threadId: number;
  subject: string;
};

export function readerTarget(accountId: number, threadId: number, subject: string): ReaderTarget {
  return { key: threadKey(accountId, threadId), accountId, threadId, subject };
}

/**
 * The conversation on screen, and the one being built out of sight behind it until it is
 * ready to replace it.
 */
export type ReaderLayers = {
  committed: ReaderTarget | null;
  incoming: ReaderTarget | null;
};

export const noLayers: ReaderLayers = { committed: null, incoming: null };

function sameTarget(a: ReaderTarget | null, b: ReaderTarget | null): boolean {
  if (a === null || b === null) {
    return a === b;
  }
  return (
    a.key === b.key &&
    a.accountId === b.accountId &&
    a.threadId === b.threadId &&
    a.subject === b.subject
  );
}

function isListed(targets: readonly ReaderTarget[], key: string): boolean {
  return targets.some((target) => target.key === key);
}

export function sameTargets(a: readonly ReaderTarget[], b: readonly ReaderTarget[]): boolean {
  return a.length === b.length && a.every((target, index) => sameTarget(target, b[index] ?? null));
}

/**
 * The conversation the reader should work towards. The selection is followed at once when
 * nothing is on screen, when it is the conversation on screen, when it is already built ahead, or when
 * it was chosen rather than stepped to, because a choice is not one of a run. Otherwise it is
 * followed only once it has rested (`settled` is the same conversation), and until then the
 * conversation on screen is kept, so a key held down builds nothing on the way and a
 * conversation passed over is dropped.
 */
export function selectionToShow(
  selected: ReaderTarget | null,
  settled: ReaderTarget | null,
  layers: ReaderLayers,
  neighbours: readonly ReaderTarget[],
  stepping: boolean,
): ReaderTarget | null {
  if (selected === null) {
    return null;
  }
  const { committed } = layers;
  if (
    !stepping ||
    committed === null ||
    committed.key === selected.key ||
    isListed(neighbours, selected.key)
  ) {
    return selected;
  }
  return settled?.key === selected.key ? selected : committed;
}

/**
 * The layers once `wanted` is the conversation to show. A conversation on screen is kept until
 * the new one is committed. Returns `previous` itself when nothing changes, so a caller can
 * compare by identity.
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
  const unchanged =
    sameTarget(next.committed, previous.committed) && sameTarget(next.incoming, previous.incoming);
  return unchanged ? previous : next;
}

/** The incoming conversation replaces the one on screen. A superseded `key` changes nothing. */
export function commitIncoming(layers: ReaderLayers, key: string): ReaderLayers {
  return layers.incoming?.key === key ? { committed: layers.incoming, incoming: null } : layers;
}

export function previewing(
  selected: ReaderTarget | null,
  layers: ReaderLayers,
  neighbours: readonly ReaderTarget[],
): boolean {
  return (
    selected !== null &&
    layers.committed !== null &&
    layers.committed.key !== selected.key &&
    !isListed(neighbours, selected.key)
  );
}

export function neighboursToHold(
  neighbours: readonly ReaderTarget[],
  layers: ReaderLayers,
  held: readonly ReaderTarget[],
): readonly ReaderTarget[] {
  return layers.incoming === null ? neighbours : held;
}

/**
 * Every conversation the reader holds, once each, in an order that depends only on the
 * conversations. React moves a node whose place among its siblings changes, and moving an
 * iframe reloads it, so an order that followed each conversation's role would reload frames
 * with every selection.
 */
export function heldConversations(
  layers: ReaderLayers,
  neighbours: readonly ReaderTarget[],
): ReaderTarget[] {
  const byKey = new Map<string, ReaderTarget>();
  for (const target of [layers.committed, layers.incoming, ...neighbours]) {
    if (target !== null && !byKey.has(target.key)) {
      byKey.set(target.key, target);
    }
  }
  return [...byKey.values()].sort((a, b) => a.key.localeCompare(b.key));
}

export type ReaderState = {
  layers: ReaderLayers;
  neighbours: readonly ReaderTarget[];
};

export const noReader: ReaderState = { layers: noLayers, neighbours: [] };

export type ReaderInput = {
  selected: ReaderTarget | null;
  settledSelection: ReaderTarget | null;
  settledNeighbours: readonly ReaderTarget[];
  stepping: boolean;
};

export function advance(previous: ReaderState, input: ReaderInput): ReaderState {
  const wanted = selectionToShow(
    input.selected,
    input.settledSelection,
    previous.layers,
    previous.neighbours,
    input.stepping,
  );
  const layers = layersFor(previous.layers, wanted);
  const wantedNeighbours = neighboursToHold(input.settledNeighbours, layers, previous.neighbours);
  const neighbours = sameTargets(wantedNeighbours, previous.neighbours)
    ? previous.neighbours
    : wantedNeighbours;
  return layers === previous.layers && neighbours === previous.neighbours
    ? previous
    : { layers, neighbours };
}

export function commitReady(state: ReaderState, key: string): ReaderState {
  const layers = commitIncoming(state.layers, key);
  return layers === state.layers ? state : { ...state, layers };
}
