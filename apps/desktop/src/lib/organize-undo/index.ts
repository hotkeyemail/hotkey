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
  /** Past-tense description, shown as "<summary> locally." */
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

export function rememberLastChange(queryClient: QueryClient, change: LastChange | null): void {
  queryClient.setQueryData(lastChangeQuery.queryKey, change);
}

export function readLastChange(queryClient: QueryClient): LastChange | null {
  return queryClient.getQueryData(lastChangeQuery.queryKey) ?? null;
}

export function useLastChange(): {
  lastChange: LastChange | null;
  setLastChange: (change: LastChange | null) => void;
} {
  const queryClient = useQueryClient();
  const { data } = useQuery(lastChangeQuery);
  return {
    lastChange: data ?? null,
    setLastChange: (change) => rememberLastChange(queryClient, change),
  };
}
