import { useCallback, useEffect, useRef } from "react";

/** Older conversations are requested when the list has this much left below the viewport. */
const NEAR_END_PX = 600;

/**
 * Asks for older conversations while the list is scrolled near its end, and when it is too
 * short to scroll at all, which never fires a scroll event. `loadOlder` is absent when there is
 * nothing to load or a load is already running; the check runs again once it returns.
 */
export function useLoadOlderNearEnd(loadOlder: (() => void) | undefined, rowCount: number) {
  const listRef = useRef<HTMLDivElement>(null);
  const loadIfNearEnd = useCallback(() => {
    const list = listRef.current;
    if (loadOlder && list && list.scrollHeight - list.scrollTop - list.clientHeight < NEAR_END_PX) {
      loadOlder();
    }
  }, [loadOlder]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the row count is what changes the height
  useEffect(loadIfNearEnd, [loadIfNearEnd, rowCount]);
  return { listRef, onScroll: loadIfNearEnd };
}
