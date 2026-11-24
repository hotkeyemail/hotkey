import { useCallback, useEffect, useRef, useState } from "react";

/**
 * How long the selection must rest before the reader builds it. Moving through the list with
 * the keyboard selects every conversation in passing; without a delay each would be built.
 */
export const SETTLE_MS = 120;

/**
 * The longest the reader keeps the previous conversation while the next one gets ready. It is
 * long enough for a remote image to arrive, because a swap before then lets the image push the
 * page down once it is on screen.
 */
export const SWAP_CAP_MS = 800;

/**
 * How long the selection must rest before neighbours are built. A held key repeats every 30 to
 * 90 ms, so it never gets here and builds nothing; a person stepping through the list does.
 */
export const WARM_SETTLE_MS = 110;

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

/**
 * Records how a conversation reaches the screen as `performance.measure` entries, so the slow
 * stage can be found in the real app: read `performance.getEntriesByType("measure")` in the Web
 * Inspector. `reader swap` runs from selection to the swap and `reader frame` from a frame's
 * mount. Entries carry durations and flags only, never message content or addresses.
 */
export function recordReaderTiming(
  name: "swap" | "frame",
  start: number,
  detail: Record<string, number | boolean | string>,
): void {
  performance.measure(`reader ${name}`, { start, end: performance.now(), detail });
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

/**
 * Every conversation the reader holds, once each, in an order that depends only on the
 * conversations. React moves a node whose place among its siblings changes, and moving an
 * iframe reloads it, so an order that followed each conversation's role would reload frames
 * with every selection.
 */
export function builtConversations(
  layers: ReaderLayers,
  warm: readonly ReaderTarget[],
): ReaderTarget[] {
  const all = [layers.committed, layers.incoming, ...warm].filter(
    (layer): layer is ReaderTarget => layer !== null,
  );
  return all
    .filter((layer, position) => all.findIndex((other) => other.key === layer.key) === position)
    .sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
}

/** What a thread needs to be loaded before it is shown without moving afterwards. */
export type ThreadReadiness = {
  /** The messages are loaded. */
  loaded: boolean;
  /** The open messages, with whether their HTML frame has loaded and been sized. */
  frames: { open: boolean; needsFrame: boolean; sized: boolean; attachmentsLoaded: boolean }[];
};

/**
 * Whether a thread can be shown without content arriving below or inside it: its messages are
 * loaded, and every open message has its HTML frame loaded and its attachment list known.
 */
export function isThreadReady({ loaded, frames }: ThreadReadiness): boolean {
  return (
    loaded &&
    frames.every(
      (frame) => !frame.open || ((!frame.needsFrame || frame.sized) && frame.attachmentsLoaded),
    )
  );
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
 * is dropped. A conversation in `built` is already on its way, so it need not settle first.
 * `target` must keep its identity while its fields are unchanged.
 */
export function useReaderLayers(target: ReaderTarget | null, built: ReadonlySet<string>) {
  const settled = useSettled(target, SETTLE_MS);
  const [layers, setLayers] = useState(noLayers);
  // With nothing on screen there is nothing to keep, so the first conversation need not settle.
  const wanted =
    target === null ? null : layers.committed === null || built.has(target.key) ? target : settled;
  const next = layersFor(layers, wanted);
  if (next !== layers) {
    // Adjusted while rendering, so the first conversation never shows an empty frame.
    setLayers(next);
  }
  const selectionKey = target?.key;
  const selection = useRef({ at: 0, wasBuilt: false });
  const reason = useRef<"ready" | "cap">("ready");
  const builtNow = built;
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a change of selection starts a timing.
  useEffect(() => {
    selection.current = {
      at: performance.now(),
      wasBuilt: selectionKey !== undefined && builtNow.has(selectionKey),
    };
  }, [selectionKey]);
  const committedKey = layers.committed?.key;
  useEffect(() => {
    if (committedKey !== undefined && committedKey === selectionKey) {
      recordReaderTiming("swap", selection.current.at, {
        wasBuiltBeforeSelection: selection.current.wasBuilt,
        committedBy: reason.current,
      });
    }
  }, [committedKey, selectionKey]);
  const incomingKey = layers.incoming?.key;
  useEffect(() => {
    if (incomingKey === undefined) {
      return;
    }
    const timer = setTimeout(() => {
      reason.current = "cap";
      setLayers((now) => commitIncoming(now, incomingKey));
    }, SWAP_CAP_MS);
    return () => clearTimeout(timer);
  }, [incomingKey]);
  const ready = useCallback((key: string) => {
    reason.current = "ready";
    setLayers((now) => commitIncoming(now, key));
  }, []);
  return { layers: next, ready };
}
