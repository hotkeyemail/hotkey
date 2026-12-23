import { describeError } from "../../../lib/error";
import type {
  OrganizeRequest,
  RestoreReminderRequest,
} from "../../../lib/tauri/generated/bindings";
import type { UndoOffer } from "../../../lib/undo-offer";
import type { InboxPorts } from "./conversation-actions";
import { selectOnly } from "./landing";

/** What an undo asks of the engine, and what it changes on the screen. */
export type UndoPorts = Pick<InboxPorts, "report" | "select"> & {
  /** Reverses one recorded message change. */
  organizeMessage: (request: OrganizeRequest) => Promise<unknown>;
  restoreReminder: (request: RestoreReminderRequest) => Promise<unknown>;
  startUndo: UndoOffer["startUndo"];
};

/**
 * Undoes the latest change and selects its conversation again. Every reversal is tried; the
 * refused ones are reported and kept for another attempt. A change made meanwhile is newer, so it
 * keeps its Undo and the selection stays. Does nothing without a change to undo, or while its Undo
 * runs.
 */
export async function undoChange(ports: UndoPorts): Promise<void> {
  const running = ports.startUndo();
  if (!running) {
    return;
  }
  const { change } = running;
  ports.report("");
  const { remaining, problem } = change.reminder
    ? await undoReminder(ports, change.reminder)
    : await undoMessages(ports, change.undo);
  if (problem !== undefined) {
    ports.report(problem);
    running.finish({ ...change, undo: remaining });
    return;
  }
  if (running.finish() === "latest") {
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
