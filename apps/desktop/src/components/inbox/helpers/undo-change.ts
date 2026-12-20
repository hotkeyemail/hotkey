import { describeError } from "../../../lib/error";
import {
  announceUndone,
  beginLastChangeUndo,
  type LastChange,
  type RecordedChange,
  settleUndo,
} from "../../../lib/organize-undo";
import type {
  OrganizeRequest,
  RestoreReminderRequest,
} from "../../../lib/tauri/generated/bindings";
import type { InboxPorts } from "./conversation-actions";
import { selectOnly } from "./landing";

/** What an undo asks of the engine, and what it changes on the screen. */
export type UndoPorts = Pick<InboxPorts, "report" | "select"> & {
  /** Reverses one recorded message change. */
  organizeMessage: (request: OrganizeRequest) => Promise<unknown>;
  restoreReminder: (request: RestoreReminderRequest) => Promise<unknown>;
  /** Offers Undo for a change, or for nothing with `null`. */
  record: (change: RecordedChange | null) => void;
};

/**
 * Undoes a change and selects its conversation again. Every reversal is tried; the refused ones
 * are reported and kept for another attempt. A change made meanwhile is newer, so it keeps its
 * Undo and the selection stays. Does nothing while the same change is already being undone.
 */
export async function undoChange(ports: UndoPorts, change: LastChange): Promise<void> {
  const finish = beginLastChangeUndo(change);
  if (!finish) {
    return;
  }
  let attempt: Attempt;
  try {
    ports.report("");
    attempt = change.reminder
      ? await undoReminder(ports, change.reminder)
      : await undoMessages(ports, change.undo);
  } finally {
    finish();
  }
  const { remaining, problem } = attempt;
  if (problem !== undefined) {
    ports.report(problem);
  } else if (!change.reminder) {
    announceUndone(change);
  }
  switch (settleUndo(change, problem === undefined ? 0 : 1)) {
    case "superseded":
      return;
    case "retry":
      ports.record({ ...change, undo: remaining });
      return;
    case "done":
      ports.record(null);
      ports.select((current) => selectOnly(change.threadKey, current.view));
  }
}

/** The message reversals still to make, and why they were refused, if any were. */
type Attempt = { remaining: OrganizeRequest[]; problem: string | undefined };

async function undoReminder(ports: UndoPorts, request: RestoreReminderRequest): Promise<Attempt> {
  try {
    await ports.restoreReminder(request);
    return { remaining: [], problem: undefined };
  } catch (error) {
    return { remaining: [], problem: describeError(error) };
  }
}

async function undoMessages(
  ports: UndoPorts,
  requests: readonly OrganizeRequest[],
): Promise<Attempt> {
  const remaining: OrganizeRequest[] = [];
  let firstError: unknown;
  for (const request of requests) {
    try {
      await ports.organizeMessage(request);
    } catch (error) {
      firstError ??= error;
      remaining.push(request);
    }
  }
  return {
    remaining,
    problem:
      remaining.length === 0
        ? undefined
        : `${remaining.length} of ${requests.length} changes could not be undone. ${describeError(firstError)}`,
  };
}
