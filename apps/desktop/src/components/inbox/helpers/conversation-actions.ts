import { type ListEntry, type OrganizedThreads, threadKey } from "../../../lib/conversations";
import { describeCommandError, describeError } from "../../../lib/error";
import {
  collapsed,
  isSelecting,
  keysKeptUnread,
  landingAfterRemoval,
} from "../../../lib/list-selection";
import { organizeIcon, type RecordedChange } from "../../../lib/organize-undo";
import type { ReminderUndo } from "../../../lib/reminders";
import type {
  Change,
  Folder,
  OrganizeThreadOutcome,
  ThreadRequest,
} from "../../../lib/tauri/generated/bindings";
import { type InboxSelection, landIfCurrent } from "./landing";

/** Something a person does to the conversations they chose. */
export type ConversationAction =
  /** One conversation, or every conversation of a selection. `summary` is what Undo will say. */
  | { kind: "organize"; entries: readonly ListEntry[]; change: Change; summary: string }
  | { kind: "remind"; entry: ListEntry; at: Date; summary: string }
  | { kind: "clearReminder"; entry: ListEntry };

/** The Inbox as it was when the action began. */
export type InboxSnapshot = {
  /** Every listed conversation, in order. */
  order: readonly string[];
  /** The conversation the reader shows. */
  cursor: string | null;
  selection: InboxSelection;
  inReminders: boolean;
  unreadOnly: boolean;
  /** The folder a move takes a conversation out of, when this list loses it. */
  moveSource: Folder | undefined;
};

/** What an action asks of the engine, and what it changes on the screen. */
export type InboxPorts = {
  organizeThread: (request: ThreadRequest & { change: Change }) => Promise<OrganizeThreadOutcome>;
  organizeThreads: (request: {
    threads: ThreadRequest[];
    change: Change;
  }) => Promise<OrganizedThreads>;
  setReminder: (thread: ThreadRequest, at: Date) => Promise<ReminderUndo>;
  clearReminder: (thread: ThreadRequest) => Promise<ReminderUndo>;
  /** Shows a problem, or takes the last one away with an empty text. */
  report: (problem: string) => void;
  /** Offers Undo for a change. */
  record: (change: RecordedChange) => void;
  /** Keeps opening a conversation from marking it read again. */
  keepUnread: (key: string) => void;
  /** Stops holding an opened conversation in the list: the named one, or any with no key. */
  releaseOpened: (key?: string) => void;
  select: (update: (current: InboxSelection) => InboxSelection) => void;
  leaveReminders: () => void;
};

/**
 * Runs an action: changes the mail, offers Undo, reports what failed and moves the selection to
 * a conversation that is still listed. A selection made while it ran stays. Resolves to whether
 * the action went through, at least for some of its conversations.
 */
export function runConversationAction(
  ports: InboxPorts,
  inbox: InboxSnapshot,
  action: ConversationAction,
): Promise<boolean> {
  switch (action.kind) {
    case "organize": {
      const [entry, ...others] = action.entries;
      if (entry === undefined) {
        return Promise.resolve(false);
      }
      return others.length === 0
        ? organizeOne(ports, inbox, entry, action.change, action.summary)
        : organizeMany(ports, inbox, action.entries, action.change, action.summary);
    }
    case "remind":
      return remind(ports, inbox, action);
    case "clearReminder":
      return clearReminder(ports, inbox, action.entry);
  }
}

function threadOf(entry: ListEntry): ThreadRequest {
  return { accountId: entry.accountId, threadId: entry.message.threadId };
}

/** Clears the last problem and makes the change, or reports why it failed. */
async function attempt<T extends object>(
  ports: InboxPorts,
  send: () => Promise<T>,
): Promise<T | null> {
  ports.report("");
  try {
    return await send();
  } catch (error) {
    ports.report(describeError(error));
    return null;
  }
}

/** Whether the list on screen loses a conversation to this change. */
function leavesList({ unreadOnly, moveSource }: InboxSnapshot, change: Change): boolean {
  switch (change.kind) {
    case "move":
      return moveSource !== undefined && change.folder !== moveSource;
    case "moveToMailbox":
      return moveSource !== undefined;
    case "setUnread":
      return unreadOnly && !change.unread;
    case "setStarred":
    case "addLabel":
    case "removeLabel":
    case "undo":
      return false;
  }
}

async function organizeOne(
  ports: InboxPorts,
  inbox: InboxSnapshot,
  entry: ListEntry,
  change: Change,
  summary: string,
): Promise<boolean> {
  const outcome = await attempt(ports, () => ports.organizeThread({ ...threadOf(entry), change }));
  if (outcome === null) {
    return false;
  }
  for (const key of keysKeptUnread(change, [entry.key])) {
    ports.keepUnread(key);
  }
  const recorded = outcome.kind === "recorded";
  if (recorded) {
    ports.record({
      summary,
      icon: organizeIcon(change),
      undo: outcome.undo,
      threadKey: entry.key,
    });
  }
  // A row menu can act on a conversation the reader does not show; the selection stays.
  if (entry.key !== inbox.cursor) {
    return true;
  }
  let landing: string | undefined;
  if (recorded && leavesList(inbox, change)) {
    landing = landingAfterRemoval(inbox.order, [entry.key]);
    ports.releaseOpened(entry.key);
    if (inbox.inReminders && landing === undefined) {
      ports.leaveReminders();
    }
  }
  ports.select((current) => {
    if (landing !== undefined) {
      return landIfCurrent(current, inbox.selection, landing);
    }
    return current === inbox.selection && isSelecting(current.list)
      ? { ...current, key: entry.key, list: collapsed(entry.key) }
      : current;
  });
  return true;
}

async function organizeMany(
  ports: InboxPorts,
  inbox: InboxSnapshot,
  entries: readonly ListEntry[],
  change: Change,
  summary: string,
): Promise<boolean> {
  const outcome = await attempt(ports, () =>
    ports.organizeThreads({ threads: entries.map(threadOf), change }),
  );
  if (outcome === null) {
    return false;
  }
  const problem = describeProblems(outcome, entries.length);
  if (problem !== "") {
    ports.report(problem);
  }
  const unchanged = new Set(
    [
      ...outcome.failed,
      ...(outcome.interrupted?.uncertain ?? []),
      ...(outcome.interrupted?.unsent ?? []),
    ].map((thread) => threadKey(thread.accountId, thread.threadId)),
  );
  const changed = entries.map((entry) => entry.key).filter((key) => !unchanged.has(key));
  const target = inbox.cursor ?? entries[0]?.key;
  if (outcome.undo.length > 0 && target !== undefined) {
    ports.record({
      summary: `${summary} (${changed.length} conversations)`,
      icon: organizeIcon(change),
      undo: outcome.undo,
      threadKey: target,
    });
  }
  for (const key of keysKeptUnread(change, changed)) {
    ports.keepUnread(key);
  }
  let landing = inbox.cursor;
  if (changed.length > 0 && leavesList(inbox, change)) {
    landing = landingAfterRemoval(inbox.order, changed) ?? null;
    ports.releaseOpened();
    if (inbox.inReminders && landing === null) {
      ports.leaveReminders();
    }
  }
  ports.select((current) => landIfCurrent(current, inbox.selection, landing));
  return true;
}

/** What went wrong in a batch of `total` conversations, or an empty text. */
function describeProblems({ failed, interrupted }: OrganizedThreads, total: number): string {
  const problems: string[] = [];
  if (interrupted) {
    const { uncertain, unsent, error } = interrupted;
    const clauses: string[] = [];
    if (uncertain.length > 0) {
      clauses.push(`${uncertain.length} may not have changed because their request failed`);
    }
    if (unsent.length > 0) {
      clauses.push(`${unsent.length} were not changed`);
    }
    problems.push(`Of ${total} conversations, ${clauses.join(" and ")}. ${describeError(error)}`);
  }
  const [firstFailure] = failed;
  if (firstFailure) {
    problems.push(
      `${failed.length} conversations could not be changed. ${describeCommandError(firstFailure.error)}`,
    );
  }
  return problems.join(" ");
}

/** Makes a reminder change and offers Undo for it. */
async function changeReminder(
  ports: InboxPorts,
  entry: ListEntry,
  summary: string,
  send: () => Promise<ReminderUndo>,
): Promise<boolean> {
  const undo = await attempt(ports, send);
  if (undo === null) {
    return false;
  }
  ports.record({
    summary,
    icon: "reminder",
    undo: [],
    reminder: { ...threadOf(entry), previousDueAt: undo.previousDueAt ?? null },
    threadKey: entry.key,
  });
  return true;
}

async function remind(
  ports: InboxPorts,
  inbox: InboxSnapshot,
  { entry, at, summary }: Extract<ConversationAction, { kind: "remind" }>,
): Promise<boolean> {
  const set = await changeReminder(ports, entry, summary, () =>
    ports.setReminder(threadOf(entry), at),
  );
  // The conversation leaves the Inbox until it is due. Reminders keeps it, at its new time.
  if (set && inbox.moveSource === "inbox" && !inbox.inReminders) {
    ports.releaseOpened(entry.key);
    landNextTo(ports, inbox, entry);
  }
  return set;
}

async function clearReminder(
  ports: InboxPorts,
  inbox: InboxSnapshot,
  entry: ListEntry,
): Promise<boolean> {
  const cleared = await changeReminder(
    ports,
    entry,
    "Reminder removed and conversation moved to the Inbox",
    () => ports.clearReminder(threadOf(entry)),
  );
  if (cleared && inbox.inReminders && !landNextTo(ports, inbox, entry)) {
    ports.leaveReminders();
  }
  return cleared;
}

/** Selects the conversation next to one that left the list. Returns whether there is one. */
function landNextTo(ports: InboxPorts, inbox: InboxSnapshot, entry: ListEntry): boolean {
  const landing = landingAfterRemoval(inbox.order, [entry.key]);
  if (landing === undefined) {
    return false;
  }
  ports.select((current) => landIfCurrent(current, inbox.selection, landing));
  return true;
}
