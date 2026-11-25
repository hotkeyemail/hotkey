import { createToastManager } from "@hotkey/ui";
import { type QueryClient, queryOptions, useQuery, useQueryClient } from "@tanstack/react-query";
import type { OrganizeRequest } from "../tauri/generated/bindings";

/**
 * The latest organizing change that can still be undone.
 *
 * The undo itself is the request Rust returned when it recorded the change, naming the durable
 * operation to reverse, so Rust stays the authority: if the change was synced, replaced or
 * discarded meanwhile, Rust refuses the undo and the person is told. What lives here is only the
 * reminder that offers it, held in the query cache so it survives the inbox remounting when the
 * person switches mailbox or account, and is not tied to an account's mail snapshots.
 */
export type LastChange = {
  summary: string;
  /**
   * One request for each message operation the change recorded. A change to a conversation
   * records one per message; undoing it sends them all.
   */
  undo: OrganizeRequest[];
  /** The conversation to select again once the change is undone. */
  threadKey: string;
};

const lastChangeQuery = queryOptions<LastChange | null>({
  queryKey: ["organize-undo"],
  // Never fetched: it only holds what a recorded change left behind.
  queryFn: () => null,
  enabled: false,
  initialData: null,
  staleTime: Number.POSITIVE_INFINITY,
  gcTime: Number.POSITIVE_INFINITY,
});

type ScheduleExpiry = (callback: () => void) => () => void;
const cancellations = new WeakMap<QueryClient, () => void>();
const generations = new WeakMap<QueryClient, object>();
const expiredChanges = new WeakMap<QueryClient, LastChange>();
const scheduleExpiry: ScheduleExpiry = (callback) => {
  const timer = setTimeout(callback, 8000);
  return () => clearTimeout(timer);
};

export function rememberLastChange(
  queryClient: QueryClient,
  change: LastChange | null,
  schedule: ScheduleExpiry = scheduleExpiry,
  onExpire?: () => void,
): (() => boolean) | undefined {
  cancellations.get(queryClient)?.();
  cancellations.delete(queryClient);
  generations.delete(queryClient);
  expiredChanges.delete(queryClient);
  queryClient.setQueryData(lastChangeQuery.queryKey, change);
  if (!change) {
    return undefined;
  }

  const generation = {};
  generations.set(queryClient, generation);
  function clearIfCurrent(): boolean {
    if (generations.get(queryClient) !== generation) {
      return false;
    }
    rememberLastChange(queryClient, null);
    return true;
  }

  cancellations.set(
    queryClient,
    schedule(() => {
      const expiring = readLastChange(queryClient);
      if (expiring && clearIfCurrent()) {
        expiredChanges.set(queryClient, expiring);
        onExpire?.();
      }
    }),
  );
  return clearIfCurrent;
}

export function readLastChange(queryClient: QueryClient): LastChange | null {
  return queryClient.getQueryData(lastChangeQuery.queryKey) ?? null;
}

export function canUpdateLastChange(queryClient: QueryClient, expected: LastChange): boolean {
  return readLastChange(queryClient) === expected || expiredChanges.get(queryClient) === expected;
}

export type OrganizeToastData = {
  canUndo: (change: LastChange | null) => boolean;
};

export const organizeToasts = createToastManager<OrganizeToastData>();
const organizeToastId = "organize-undo";

export function useLastChange(): {
  lastChange: LastChange | null;
  setLastChange: (change: LastChange | null, expected?: LastChange) => void;
} {
  const queryClient = useQueryClient();
  const { data } = useQuery(lastChangeQuery);
  return {
    lastChange: data ?? null,
    setLastChange: (change, expected) => {
      if (expected && !canUpdateLastChange(queryClient, expected)) {
        return;
      }
      const clearIfCurrent = rememberLastChange(queryClient, change, scheduleExpiry, () =>
        organizeToasts.close(organizeToastId),
      );
      if (change) {
        const recordedChange = readLastChange(queryClient);
        organizeToasts.add({
          id: organizeToastId,
          title: change.summary,
          timeout: 0,
          actionProps: { children: "Undo" },
          data: {
            canUndo: (candidate) =>
              candidate !== null &&
              candidate === recordedChange &&
              readLastChange(queryClient) === candidate,
          },
          onClose: clearIfCurrent,
        });
      } else {
        organizeToasts.close(organizeToastId);
      }
    },
  };
}
