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

/**
 * The conversation the reader should work towards. The selection is followed at once when
 * nothing is on screen, when it is the conversation on screen, when it is already held, or when
 * it was chosen rather than stepped to, because a choice is not one of a run. Otherwise it is
 * followed only once it has rested (`settled` is the same conversation), and until then the
 * conversation on screen is kept, so a key held down builds nothing on the way and a
 * conversation passed over is dropped.
 */
export function selectionToShow(
  selected: ReaderTarget | null,
  settled: ReaderTarget | null,
  layers: ReaderLayers,
  heldKeys: ReadonlySet<string>,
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
    heldKeys.has(selected.key)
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

/** The items within `radius` places of `index`, nearest first, without the one at `index`. */
export function around<T>(items: readonly T[], index: number, radius: number): T[] {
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

/**
 * Whether the selection is shown from the list's own data until its conversation is on screen:
 * it is not the conversation on screen, and it was not built ahead, so it is not about to
 * replace that one at once.
 */
export function previewing(
  selected: ReaderTarget | null,
  layers: ReaderLayers,
  builtAhead: readonly ReaderTarget[],
): boolean {
  return (
    selected !== null &&
    layers.committed !== null &&
    layers.committed.key !== selected.key &&
    !builtAhead.some((target) => target.key === selected.key)
  );
}

/** Which way the selection last moved through the list. */
export type StepDirection = "forward" | "backward";

/** The next `count` items from `index` in `direction`, nearest first, without the one at `index`. */
export function ahead<T>(
  items: readonly T[],
  index: number,
  direction: StepDirection,
  count: number,
): T[] {
  if (index < 0) {
    return [];
  }
  const step = direction === "forward" ? 1 : -1;
  const found: T[] = [];
  for (let distance = 1; distance <= count; distance++) {
    const item = items[index + step * distance];
    if (item === undefined) {
      break;
    }
    found.push(item);
  }
  return found;
}

/**
 * The neighbours to hold. While a conversation is being built for the screen, the ones held
 * until now stay, whether or not they are still near the selection, and no new one starts, so
 * the conversation the person asked for does not compete with the ones built ahead for the
 * network and the main thread.
 */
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
