import { type QueryClient, queryOptions } from "@tanstack/react-query";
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

export const lastChangeQuery = queryOptions<LastChange | null>({
  queryKey: ["organize-undo"],
  queryFn: () => null,
  enabled: false,
  initialData: null,
  staleTime: Number.POSITIVE_INFINITY,
  gcTime: Number.POSITIVE_INFINITY,
});

type ScheduleExpiry = (callback: () => void) => () => void;
const cancellations = new WeakMap<QueryClient, () => void>();
const generations = new WeakMap<QueryClient, object>();
export const scheduleExpiry: ScheduleExpiry = (callback) => {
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
const pendingUndoListeners = new Set<() => void>();

export function hasPendingUndo(): boolean {
  return pendingUndos.size > 0;
}

/** Calls `listener` whenever an undo starts or finishes. Returns the way to stop. */
export function subscribePendingUndo(listener: () => void): () => void {
  pendingUndoListeners.add(listener);
  return () => {
    pendingUndoListeners.delete(listener);
  };
}

function announcePendingUndo(): void {
  for (const listener of pendingUndoListeners) {
    listener();
  }
}

/** Claims a record for one reversal at a time. Returns the release, or nothing if claimed. */
export function beginLastChangeUndo({ id }: LastChange): (() => void) | undefined {
  if (pendingUndos.has(id)) {
    return undefined;
  }
  pendingUndos.add(id);
  announcePendingUndo();
  return () => {
    pendingUndos.delete(id);
    announcePendingUndo();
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

export const UNDONE_TOAST_ID = "organize-undone";
const relocatingIcons: ReadonlySet<ToastIconName> = new Set(["archive", "trash", "spam", "folder"]);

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
