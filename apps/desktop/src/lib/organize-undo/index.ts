import { type QueryClient, queryOptions, useQuery, useQueryClient } from "@tanstack/react-query";
import type { Change, OrganizeRequest } from "../tauri/generated/bindings";
import { appToasts, type ToastIconName } from "../toasts";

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
  id: number;
  /** Past-tense description, the title of the Undo reminder. */
  summary: string;
  icon: ToastIconName;
  /**
   * One request for each message operation the change recorded. A change to a conversation
   * records one per message; undoing it sends them all.
   */
  undo: OrganizeRequest[];
  reminder?: { accountId: number; threadId: number; previousDueAt: string | null };
  /** The conversation to select again once the change is undone. */
  threadKey: string;
};

export type RecordedChange = Omit<LastChange, "id">;

let lastChangeId = 0;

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
  change: RecordedChange | null,
  schedule: ScheduleExpiry = scheduleExpiry,
  onExpire?: () => void,
): (() => boolean) | undefined {
  cancellations.get(queryClient)?.();
  cancellations.delete(queryClient);
  generations.delete(queryClient);
  queryClient.setQueryData(lastChangeQuery.queryKey, change && { ...change, id: ++lastChangeId });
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
      if (clearIfCurrent()) {
        onExpire?.();
      }
    }),
  );
  return clearIfCurrent;
}

const pendingUndos = new Set<number>();

/** Claims a record for one reversal at a time. Returns the release, or nothing if claimed. */
export function beginLastChangeUndo({ id }: LastChange): (() => void) | undefined {
  if (pendingUndos.has(id)) {
    return undefined;
  }
  pendingUndos.add(id);
  return () => {
    pendingUndos.delete(id);
  };
}

export type UndoSettlement = "superseded" | "retry" | "done";

export function settleUndo(attempted: LastChange, remaining: number): UndoSettlement {
  if (lastChangeId !== attempted.id) {
    return "superseded";
  }
  return remaining > 0 ? "retry" : "done";
}

export function readLastChange(queryClient: QueryClient): LastChange | null {
  return queryClient.getQueryData(lastChangeQuery.queryKey) ?? null;
}

export function organizeIcon(change: Change): ToastIconName {
  switch (change.kind) {
    case "move":
      return change.folder;
    case "setUnread":
      return change.unread ? "unread" : "read";
    case "setStarred":
      return "star";
    default:
      return "folder";
  }
}

const activeToastIds = new WeakMap<QueryClient, string>();
const UNDONE_TOAST_ID = "organize-undone";
const relocatingIcons: ReadonlySet<ToastIconName> = new Set(["archive", "trash", "spam", "folder"]);
let nextToastId = 0;

/** Confirms a completed undo, which otherwise only takes the reminder away. */
export function announceUndone({ icon, summary }: RecordedChange): void {
  appToasts.add({
    id: UNDONE_TOAST_ID,
    title: relocatingIcons.has(icon) ? "Restored" : "Change undone",
    description: `Undone: ${summary}`,
    timeout: 5000,
    data: { icon: "undo" },
  });
}

export function useLastChange(): {
  lastChange: LastChange | null;
  setLastChange: (change: RecordedChange | null) => void;
} {
  const queryClient = useQueryClient();
  const { data } = useQuery(lastChangeQuery);
  return {
    lastChange: data ?? null,
    setLastChange: (change) => {
      const previousToastId = activeToastIds.get(queryClient);
      const toastId = `organize-undo-${++nextToastId}`;
      const clearIfCurrent = rememberLastChange(queryClient, change, scheduleExpiry, () =>
        appToasts.close(toastId),
      );
      if (previousToastId) {
        activeToastIds.delete(queryClient);
        appToasts.close(previousToastId);
      }
      if (change) {
        appToasts.close(UNDONE_TOAST_ID);
        const recordedChange = readLastChange(queryClient);
        activeToastIds.set(queryClient, toastId);
        appToasts.add({
          id: toastId,
          title: change.summary,
          timeout: 0,
          actionProps: { children: "Undo" },
          data: {
            icon: change.icon,
            canUndo: (candidate) =>
              candidate !== null &&
              candidate.id === recordedChange?.id &&
              readLastChange(queryClient)?.id === candidate.id,
          },
          onClose: () => {
            if (activeToastIds.get(queryClient) === toastId) {
              activeToastIds.delete(queryClient);
            }
            clearIfCurrent?.();
          },
        });
      }
    },
  };
}
