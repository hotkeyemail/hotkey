import { type ListEntry, type OrganizedThreads, threadKey } from "../../../lib/conversations";
import { describeCommandError, describeError } from "../../../lib/error";
import { hasStar, starColorOf, starColors } from "../../../lib/folders";
import {
  allHave,
  collapsed,
  isSelecting,
  keysKeptUnread,
  landingAfterRemoval,
} from "../../../lib/list-selection";
import type { ReminderUndo } from "../../../lib/reminders";
import type {
  Account_Serialize,
  Change,
  Folder,
  Mailbox_Serialize,
  OrganizeThreadOutcome,
  ThreadRequest,
} from "../../../lib/tauri/generated/bindings";
import { organizeIcon, type RecordedChange } from "../../../lib/undo-offer";
import { type InboxSelection, landIfCurrent } from "./landing";

/** Something a person does to the conversations they chose. */
export type ConversationAction =
  /** One conversation, or every conversation of a selection. `summary` is what Undo will say. */
  | { kind: "organize"; entries: readonly ListEntry[]; change: Change; summary: string }
  | { kind: "remind"; entry: ListEntry; at: Date; summary: string }
  | { kind: "clearReminder"; entry: ListEntry };

const reminderTime = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  hour: "numeric",
  minute: "2-digit",
});

/** Sets a reminder, which Undo names by its time. */
export function remindAction(entry: ListEntry, at: Date): ConversationAction {
  return { kind: "remind", entry, at, summary: `Reminder set for ${reminderTime.format(at)}` };
}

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

/** The facts that decide what can be done to the chosen conversations. */
export type ActionFacts = {
  /** The conversations an action would change. */
  targets: readonly ListEntry[];
  /** A persistent selection is on, even if none of its conversations is listed any more. */
  selecting: boolean;
  accounts: readonly Pick<Account_Serialize, "id" | "canOrganize" | "supportsStars">[];
  /** The mailboxes of each chosen conversation's account, by account id. */
  mailboxes: ReadonlyMap<number, readonly Mailbox_Serialize[]>;
  /** A reply is being written. */
  replying: boolean;
  undoRunning: boolean;
  /** A change is still being saved. */
  saving: boolean;
  /**
   * The surface is unavailable while a change is still being saved. The row menu and selection
   * panel wait; keys, the palette and the reader do not, so quick repeated keys are not lost.
   */
  waitsForSave: boolean;
};

/** One action as a person sees it, and what running it asks for. */
export type DescribedAction = {
  title: string;
  /** What every surface runs for it. */
  action: Extract<ConversationAction, { kind: "organize" }>;
  /** Why it cannot run, or nothing when it can. */
  unavailable: string | undefined;
};

export type ActionDescriptions = Record<
  "archive" | "trash" | "markRead" | "markUnread" | "star" | "spam",
  DescribedAction
> & {
  /** `direction` names which of `markRead` and `markUnread` the toggle would run now. */
  toggleRead: DescribedAction & { direction: "markRead" | "markUnread" };
  /** Moving to a folder, which keeps its own destination and summary. */
  move: Pick<DescribedAction, "unavailable">;
  /** Setting or removing a reminder, which keeps its own time and summary. */
  remind: Pick<DescribedAction, "unavailable">;
};

/** Why nothing else can be done, including a second Undo, while an Undo runs. */
export const UNDO_RUNNING = "Wait for the undo to finish.";

/**
 * Describes every action on the chosen conversations. A toggle reverses a state only when every
 * one of them already has it.
 */
export function describeConversationActions(facts: ActionFacts): ActionDescriptions {
  const { targets } = facts;
  const mailboxesOf = (entry: ListEntry) => facts.mailboxes.get(entry.accountId) ?? [];
  const isStarred = (entry: ListEntry) =>
    hasStar(
      entry.message.starred,
      starColorOf(entry.message.mailboxIds, starColors(mailboxesOf(entry))),
    );
  const isInSpam = (entry: ListEntry) => {
    const spam = mailboxesOf(entry).find((mailbox) => mailbox.role === "spam");
    return spam !== undefined && entry.message.mailboxIds.includes(spam.id);
  };
  const organize = organizeUnavailable(facts);
  const described = (
    title: string,
    change: Change,
    summary: string,
    unavailable = organize,
  ): DescribedAction => ({
    title,
    action: { kind: "organize", entries: targets, change, summary },
    unavailable,
  });

  const markRead = described(
    "Mark as read",
    { kind: "setUnread", unread: false },
    "Marked as read",
  );
  const markUnread = described(
    "Mark as unread",
    { kind: "setUnread", unread: true },
    "Marked as unread",
  );
  const starred = allHave(targets.map(isStarred));
  const supportsStars = (entry: ListEntry) =>
    facts.accounts.find((account) => account.id === entry.accountId)?.supportsStars === true;
  const starUnavailable =
    organize ??
    (targets.every(supportsStars) ? undefined : "Stars are not available for this account yet.");
  let spamUnavailable = organize;
  if (
    spamUnavailable === undefined &&
    !targets.every((entry) => mailboxesOf(entry).some((mailbox) => mailbox.role === "spam"))
  ) {
    spamUnavailable =
      targets.length > 1
        ? "An account of the selected conversations has no Spam mailbox."
        : "This account has no Spam mailbox.";
  }
  const [first] = targets;
  const inInbox =
    first !== undefined &&
    mailboxesOf(first).some(
      (mailbox) => mailbox.role === "inbox" && first.message.mailboxIds.includes(mailbox.id),
    );
  return {
    archive: described("Archive", { kind: "move", folder: "archive" }, "Archived"),
    trash: described("Move to trash", { kind: "move", folder: "trash" }, "Moved to trash"),
    markRead,
    markUnread,
    toggleRead: targets.some((entry) => entry.unreadCount > 0)
      ? { ...markRead, direction: "markRead" }
      : { ...markUnread, direction: "markUnread" },
    star: described(
      starred ? "Unstar" : "Star",
      { kind: "setStarred", starred: !starred },
      starred ? "Removed the star" : "Starred",
      starUnavailable,
    ),
    spam: allHave(targets.map(isInSpam))
      ? described(
          "Not spam",
          { kind: "move", folder: "inbox" },
          "Marked as not spam",
          spamUnavailable,
        )
      : described(
          "Report spam",
          { kind: "move", folder: "spam" },
          "Reported as spam",
          spamUnavailable,
        ),
    move: { unavailable: organize },
    remind: { unavailable: remindUnavailable(facts, inInbox) },
  };
}

/** The panel shown while several conversations are selected. */
export type SelectionPanel = {
  actions: Pick<ActionDescriptions, "archive" | "trash" | "spam" | "toggleRead">;
  /** Why none of the actions can be used, when that is worth spelling out. */
  note: string | undefined;
  /** Why Report spam cannot be used, when that is worth spelling out. */
  spamNote: string | undefined;
};

/** A change still being saved disables the panel without a note: it passes by itself. */
export function describeSelectionPanel(facts: ActionFacts): SelectionPanel {
  const actions = describeConversationActions({ ...facts, waitsForSave: true });
  const lasting = describeConversationActions({ ...facts, waitsForSave: false });
  return { actions, note: lasting.archive.unavailable, spamNote: lasting.spam.unavailable };
}

/** The actions a row menu offers: those that need no folder or time. */
export type RowAction = Exclude<keyof ActionDescriptions, "move" | "remind">;

export type RowMenu = {
  actions: ActionDescriptions;
  /** What to run for the chosen item, or nothing if it is no longer available. */
  choose: (name: RowAction) => ConversationAction | null;
};

/**
 * A row menu opened on a conversation. It acts on the selection when the row is part of it, and on
 * that row alone otherwise. A native menu can stay open while things change, so `choose` checks the
 * latest facts and gives nothing to run if the action is no longer available. What it gives does
 * what the item said, on the conversations the menu was opened on.
 */
export function describeRowMenu(entry: ListEntry, latest: () => ActionFacts): RowMenu {
  const facts = latest();
  const selected = facts.targets.some((target) => target.key === entry.key);
  const targets = selected && facts.targets.length > 1 ? facts.targets : [entry];
  const describe = (current: ActionFacts) =>
    describeConversationActions({ ...current, targets, waitsForSave: true });
  const actions = describe(facts);
  return {
    actions,
    choose(name) {
      return describe(latest())[name].unavailable === undefined ? actions[name].action : null;
    },
  };
}

/** Why no action can run whatever it is, or nothing. */
function blocked({ replying, undoRunning, saving, waitsForSave }: ActionFacts): string | undefined {
  if (undoRunning) {
    return UNDO_RUNNING;
  }
  if (saving && waitsForSave) {
    return "A message change is in progress.";
  }
  return replying ? "Close the message you are writing first." : undefined;
}

function organizeUnavailable(facts: ActionFacts): string | undefined {
  const { targets, selecting, accounts } = facts;
  const canOrganize = (entry: ListEntry) =>
    accounts.find((account) => account.id === entry.accountId)?.canOrganize === true;
  const reason = blocked(facts);
  if (reason !== undefined) {
    return reason;
  }
  if (targets.length === 0) {
    return selecting
      ? "None of the selected conversations is listed any more."
      : "No conversation is selected.";
  }
  if (targets.every(canOrganize)) {
    return undefined;
  }
  return targets.length > 1
    ? "An account of the selected conversations cannot be organized."
    : "This account does not support organizing messages.";
}

/** A reminder is kept on this device, so it asks nothing of the account's abilities. */
function remindUnavailable(facts: ActionFacts, inInbox: boolean): string | undefined {
  const reason = blocked(facts);
  if (reason !== undefined) {
    return reason;
  }
  if (facts.targets.length > 1) {
    return "Remind me works on one conversation at a time.";
  }
  if (facts.targets.length === 0) {
    return "No conversation is selected.";
  }
  return inInbox ? undefined : "Only Inbox conversations can be reminded.";
}

/** What an action asks of the engine, and what it changes on the screen. */
export type InboxPorts = {
  /** Read as an action starts: a surface can be older than the undo. */
  undoRunning: () => boolean;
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
 * Runs an action, unless an undo is running: changes the mail, offers Undo, reports what failed
 * and moves the selection to a conversation that is still listed. A selection made while it ran
 * stays. Resolves to whether the action went through, at least for some of its conversations.
 */
export function runConversationAction(
  ports: InboxPorts,
  inbox: InboxSnapshot,
  action: ConversationAction,
): Promise<boolean> {
  if (ports.undoRunning()) {
    ports.report(UNDO_RUNNING);
    return Promise.resolve(false);
  }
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
