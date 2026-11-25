import { useQueryClient } from "@tanstack/react-query";
import { type RefObject, useEffect } from "react";
import { type ListEntry, threadQuery } from "../../../lib/conversations";

/** A row must stay in view this long before its conversation is read, so a fast scroll costs nothing. */
const DWELL_MS = 150;
/** Rows just outside the list's edge are read too, so the next step of a scroll is ready. */
const VIEWPORT_MARGIN = "120px 0px";

/**
 * Reads the conversation of every row in view into the cache, so opening one shows its text at
 * once instead of a placeholder that fills in. A fresh conversation is not read again, so a
 * list that refreshes costs nothing.
 */
export function usePrefetchVisibleThreads(
  list: RefObject<HTMLElement | null>,
  entries: readonly ListEntry[],
): void {
  const queryClient = useQueryClient();

  useEffect(() => {
    const root = list.current;
    if (!root) {
      return;
    }
    const byKey = new Map(entries.map((entry) => [entry.key, entry]));
    const timers = new Map<Element, number>();
    const observer = new IntersectionObserver(
      (changes) => {
        for (const { target, isIntersecting } of changes) {
          const pending = timers.get(target);
          if (pending !== undefined) {
            window.clearTimeout(pending);
            timers.delete(target);
          }
          const entry = byKey.get((target as HTMLElement).dataset.message ?? "");
          if (!isIntersecting || !entry) {
            continue;
          }
          timers.set(
            target,
            window.setTimeout(() => {
              timers.delete(target);
              void queryClient.prefetchQuery(threadQuery(entry.accountId, entry.message.threadId));
            }, DWELL_MS),
          );
        }
      },
      { root, rootMargin: VIEWPORT_MARGIN },
    );
    for (const row of root.querySelectorAll("[data-message]")) {
      observer.observe(row);
    }
    return () => {
      observer.disconnect();
      for (const timer of timers.values()) {
        window.clearTimeout(timer);
      }
    };
  }, [list, entries, queryClient]);
}
