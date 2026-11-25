import { createToastManager } from "@hotkey/ui";
import { type QueryClient, queryOptions, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ComponentPropsWithoutRef } from "react";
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
const scheduleExpiry: ScheduleExpiry = (callback) => {
  const timer = setTimeout(callback, 8000);
  return () => clearTimeout(timer);
};

export function rememberLastChange(
  queryClient: QueryClient,
  change: LastChange | null,
  schedule: ScheduleExpiry = scheduleExpiry,
  onExpire?: () => void,
): void {
  cancellations.get(queryClient)?.();
  cancellations.delete(queryClient);
  generations.delete(queryClient);
  queryClient.setQueryData(lastChangeQuery.queryKey, change);
  if (change) {
    const generation = {};
    generations.set(queryClient, generation);
    cancellations.set(
      queryClient,
      schedule(() => {
        if (generations.get(queryClient) === generation) {
          rememberLastChange(queryClient, null);
          onExpire?.();
        }
      }),
    );
  }
}

export function readLastChange(queryClient: QueryClient): LastChange | null {
  return queryClient.getQueryData(lastChangeQuery.queryKey) ?? null;
}

export const organizeToasts = createToastManager();
const organizeToastId = "organize-undo";

export function useLastChange(actionProps: ComponentPropsWithoutRef<"button">): {
  lastChange: LastChange | null;
  setLastChange: (change: LastChange | null) => void;
} {
  const queryClient = useQueryClient();
  const { data } = useQuery(lastChangeQuery);
  return {
    lastChange: data ?? null,
    setLastChange: (change) => {
      rememberLastChange(queryClient, change, scheduleExpiry, () =>
        organizeToasts.close(organizeToastId),
      );
      if (change) {
        organizeToasts.add({
          id: organizeToastId,
          title: change.summary,
          timeout: 0,
          actionProps,
          onClose: () => rememberLastChange(queryClient, null),
        });
      } else {
        organizeToasts.close(organizeToastId);
      }
    },
  };
}
