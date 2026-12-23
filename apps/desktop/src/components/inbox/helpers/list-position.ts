import type { ListEntry } from "../../../lib/conversations";
import {
  collapsed,
  isSelecting,
  type ListSelection,
  landingAfterRemoval,
  selectedKeys,
  unselected,
} from "../../../lib/list-selection";
import { type ListMove, type ListStep, stepList } from "../../../lib/list-step";
import {
  type Arrival,
  chosen,
  neighbourhood,
  type ReaderTarget,
  readerTarget,
  sameTargets,
} from "../../../lib/reader-swap";

/** Older mail is needed when the open conversation is this close to the loaded end. */
const LOAD_AHEAD_ROWS = 10;

/** What narrows the list. Changing it ends a selection. */
export type InboxView = { searchText: string | undefined; unreadOnly: boolean };

/** A conversation someone asked to be reminded of, and when, in milliseconds since 1970. */
export type InboxReminder = { entry: ListEntry; dueAt: number };

/** A clicked notification about one conversation. Every click has its own `requestId`. */
export type InboxAlert = { accountId: number; key: string; requestId: string };

/** What there is to list, and the alert that led here, if any. */
export type InboxListing = {
  view: InboxView;
  /** The account whose Inbox this is, or every account's. Any other list is no one's Inbox. */
  inboxOf: number | "everyAccount" | undefined;
  /** This is the Reminders list, which a person leaves once it is empty. */
  isReminders: boolean;
  /** The loaded conversations, in order, or nothing before the list has loaded. */
  loaded: readonly ListEntry[] | undefined;
  /** Every reminder, whether due or not, soonest first. */
  reminders: readonly InboxReminder[];
  alert: InboxAlert | undefined;
  /** The current time, in milliseconds since 1970. */
  now: number;
};

/** The list's cursor, how it got there, and the rows selected around it, in one view. */
type InboxSelection = {
  key: string | null;
  arrival: Arrival;
  list: ListSelection;
  view: string;
};

/** What the last listing had open for the current selection. */
type LastOpen =
  /** This selection has not met a listing yet. */
  | { kind: "awaitingListing" }
  /** Nothing is open until the person opens something. */
  | { kind: "nothing" }
  /**
   * `reached` once the selection's own conversation was listed. From then on, another one
   * standing in for it stays open even if it comes back. `anchor` is where a range extends
   * from: the selection's own anchor, until the list loses it or opens another conversation.
   */
  | { kind: "conversation"; key: string; reached: boolean; anchor: string };

/**
 * What the Inbox remembers of its list position. Read it with `readPosition`. Only `selection`
 * changes identity when the person makes a choice, so an action can tell a newer one apart.
 */
export type InboxPosition = {
  selection: InboxSelection;
  lastOpen: LastOpen;
  /** The due reminder opened last. Opening it ends the reminder, so only this keeps it listed. */
  openedReminder: ListEntry | undefined;
  /** The last alert this position acted on, by its `requestId`. */
  usedAlert: string | undefined;
  /** An action took every conversation out of the list. */
  emptied: boolean;
  neighbours: readonly ReaderTarget[];
};

/** Something that moves the list position. */
export type PositionStep = ListStep | { kind: "endSelection" };

/** What became of the conversations an action was for, by key. */
export type ActionOutcome = {
  /** Every conversation the action was for. */
  acted: readonly string[];
  /** Those the list lost to it. */
  left: readonly string[];
};

/** The list position as one listing shows it. */
export type PositionAnswers = {
  /**
   * The position to keep for the next listing: the same object when there is nothing new to
   * remember.
   */
  position: InboxPosition;
  /**
   * The listed conversations: due reminders, an opened one while it is open, then the loaded
   * list. The same array while its contents are unchanged.
   */
  rows: readonly ListEntry[];
  /** The due reminders at the top of `rows`. */
  due: readonly ListEntry[];
  /** Set only in the answers in which an alert acts: whether its conversation was listed. */
  alertOutcome: "opened" | "notListed" | undefined;
  /** The conversation the reader shows. */
  open: ListEntry | undefined;
  /** The conversations an action would change. */
  targets: readonly ListEntry[];
  /** A persistent selection is on, even if none of its conversations is listed any more. */
  selecting: boolean;
  /** The open conversation was reached by stepping, so it may be one of a run. */
  stepping: boolean;
  /** The conversations to prepare next. The same array while its contents are unchanged. */
  neighbours: readonly ReaderTarget[];
  /** The open conversation is near the end of what is loaded. */
  needsOlder: boolean;
  /** An action emptied Reminders, so the person goes back to the Inbox. */
  returnsToInbox: boolean;
};

/** The position of a list just opened: its first conversation is open. */
export function startPosition(view: InboxView): InboxPosition {
  return {
    selection: { key: null, arrival: chosen, list: unselected, view: viewKey(view) },
    lastOpen: { kind: "awaitingListing" },
    openedReminder: undefined,
    usedAlert: undefined,
    emptied: false,
    neighbours: [],
  };
}

/** Answers for one listing. Reading the returned position with the same listing gives it back. */
export function readPosition(previous: InboxPosition, listing: InboxListing): PositionAnswers {
  const due = dueReminders(listing);
  const { position, alertOutcome } = afterAlert(inView(previous, listing.view), listing, due);
  const { selection, lastOpen, openedReminder, usedAlert, emptied } = position;
  const rows = listedRows(listing, due, selection.key, openedReminder);
  const selecting = isSelecting(selection.list);
  const cursor = cursorIn(rows, selection, lastOpen);
  const keys = new Set(
    selectedKeys(
      selection.list,
      rows.map((entry) => entry.key),
      cursor?.key,
    ),
  );
  const targets = rows.filter((entry) => keys.has(entry.key));
  const open = selecting && targets.length === 1 ? targets[0] : cursor;
  const index = open ? rows.indexOf(open) : -1;
  const around = neighbourhood(rows, index, selection.arrival).map((entry) =>
    readerTarget(entry.accountId, entry.message.threadId, entry.message.subject),
  );
  const neighbours = sameTargets(around, previous.neighbours) ? previous.neighbours : around;
  return {
    position: keep(previous, {
      selection,
      lastOpen: openedIn(rows, selection, lastOpen, open),
      openedReminder,
      usedAlert,
      emptied,
      neighbours,
    }),
    rows,
    due,
    alertOutcome,
    open,
    targets,
    selecting,
    stepping: selection.arrival.kind === "stepped",
    neighbours,
    needsOlder: index >= 0 && index >= rows.length - LOAD_AHEAD_ROWS,
    returnsToInbox: listing.isReminders && emptied,
  };
}

/** The position after a step made on `listing`. */
export function stepPosition(
  previous: InboxPosition,
  listing: InboxListing,
  step: PositionStep,
): InboxPosition {
  const { position, rows, due, open } = readPosition(previous, listing);
  const next = selectionAfter(position, rows, open, step);
  if (next === position.selection) {
    return position;
  }
  const staysClosed = next.key === null && position.lastOpen.kind === "nothing";
  return readPosition(
    {
      ...position,
      selection: next,
      lastOpen: { kind: staysClosed ? "nothing" : "awaitingListing" },
      openedReminder: reminderOpenedBy(step, due) ?? position.openedReminder,
    },
    listing,
  ).position;
}

/**
 * The position once an action that `began` on these answers has gone through. The person lands
 * beside the conversations that left. Acting on one row that is not open leaves the rest alone.
 */
export function landAfterAction(
  position: InboxPosition,
  began: PositionAnswers,
  { acted, left }: ActionOutcome,
): InboxPosition {
  const { openedReminder } = position;
  const kept =
    openedReminder && left.includes(openedReminder.key)
      ? { ...position, openedReminder: undefined }
      : position;
  const order = began.rows.map((entry) => entry.key);
  const emptied = order.length > 0 && order.every((key) => left.includes(key));
  if (emptied && !hasMovedOn(position, began, left)) {
    return land({ ...kept, emptied: true }, began, null);
  }
  const onOpenOrSelection =
    acted.length > 1 || (began.open !== undefined && acted.includes(began.open.key));
  if (!onOpenOrSelection) {
    return kept;
  }
  if (left.length > 0) {
    return land(kept, began, landingAfterRemoval(order, left) ?? null);
  }
  return began.selecting ? land(kept, began, began.open?.key ?? null) : kept;
}

/** The position once an Undo that `began` on these answers has brought a conversation back. */
export function landAfterUndo(
  position: InboxPosition,
  began: PositionAnswers,
  key: string,
): InboxPosition {
  return land(position, began, key);
}

/** Whether the person made a choice after `began`, even of the same conversation or view. */
function hasNewerChoice(position: InboxPosition, began: PositionAnswers): boolean {
  return position.selection !== began.position.selection;
}

/** Whether a newer choice is somewhere that an emptied list does not take away. */
function hasMovedOn(
  position: InboxPosition,
  began: PositionAnswers,
  left: readonly string[],
): boolean {
  const { key, view } = position.selection;
  return (
    hasNewerChoice(position, began) &&
    (view !== began.position.selection.view || (key !== null && !left.includes(key)))
  );
}

/** Opens a conversation, or whichever is first with `null`, unless there is a newer choice. */
function land(position: InboxPosition, began: PositionAnswers, key: string | null): InboxPosition {
  return hasNewerChoice(position, began)
    ? position
    : {
        ...position,
        selection: selectOnly(key, position.selection.view),
        lastOpen: { kind: "awaitingListing" },
      };
}

/** The selection of one conversation, or of none with `null`. */
function selectOnly(key: string | null, view: string): InboxSelection {
  return { key, arrival: chosen, list: collapsed(key), view };
}

/** The alerts used by every position so far: opening another list starts a new position. */
const usedAlerts = new Set<string>();

/** Keeps later positions from acting on this one's alert again. Call it once it is on screen. */
export function rememberAlert({ usedAlert }: InboxPosition): void {
  if (usedAlert !== undefined) {
    usedAlerts.add(usedAlert);
  }
}

function viewKey({ searchText, unreadOnly }: InboxView): string {
  return `${searchText ?? ""}/${unreadOnly}`;
}

function inView(position: InboxPosition, view: InboxView): InboxPosition {
  const { selection, lastOpen } = position;
  const current = viewKey(view);
  if (selection.view === current) {
    return position;
  }
  return {
    ...position,
    selection: { ...selection, list: unselected, view: current },
    lastOpen: lastOpen.kind === "nothing" ? lastOpen : { kind: "awaitingListing" },
  };
}

/** Whether this is an Inbox that no search or filter narrows, as reminders and alerts need. */
function isWholeInbox({ view, inboxOf }: InboxListing): boolean {
  return inboxOf !== undefined && view.searchText === undefined && !view.unreadOnly;
}

/**
 * The position once a new alert has opened its conversation, or nothing. An alert can arrive
 * while the list it left is still on screen, so it waits for its own account's Inbox.
 */
function afterAlert(
  position: InboxPosition,
  listing: InboxListing,
  due: readonly ListEntry[],
): Pick<PositionAnswers, "position" | "alertOutcome"> {
  const { alert, loaded, inboxOf } = listing;
  if (
    !alert ||
    !loaded ||
    !isWholeInbox(listing) ||
    alert.accountId !== inboxOf ||
    alert.requestId === position.usedAlert ||
    usedAlerts.has(alert.requestId)
  ) {
    return { position, alertOutcome: undefined };
  }
  const { selection, openedReminder } = position;
  const found = find(listedRows(listing, due, selection.key, openedReminder), alert.key);
  return {
    position: {
      ...position,
      selection: selectOnly(found?.key ?? null, selection.view),
      lastOpen: { kind: found ? "awaitingListing" : "nothing" },
      usedAlert: alert.requestId,
    },
    alertOutcome: found ? "opened" : "notListed",
  };
}

function dueReminders(listing: InboxListing): readonly ListEntry[] {
  if (!isWholeInbox(listing)) {
    return [];
  }
  const { inboxOf, reminders, now } = listing;
  return reminders
    .filter(
      ({ entry, dueAt }) =>
        dueAt <= now && (inboxOf === "everyAccount" || entry.accountId === inboxOf),
    )
    .map(({ entry }) => entry);
}

/** The due reminder a step opens. Choosing one row opens it; passing over it does not. */
function reminderOpenedBy(step: PositionStep, due: readonly ListEntry[]): ListEntry | undefined {
  return step.kind === "choose" && !step.modifiers.extend && !step.modifiers.toggle
    ? find(due, step.key)
    : undefined;
}

const noRows: readonly ListEntry[] = [];

/** The last rows built for each loaded list, so that equal rows are the same array. */
const builtRows = new WeakMap<
  readonly ListEntry[],
  { above: readonly ListEntry[]; rows: readonly ListEntry[] }
>();

function listedRows(
  listing: InboxListing,
  due: readonly ListEntry[],
  chosenKey: string | null,
  opened: ListEntry | undefined,
): readonly ListEntry[] {
  const loaded = listing.loaded ?? noRows;
  const kept =
    opened !== undefined &&
    opened.key === chosenKey &&
    isWholeInbox(listing) &&
    !find(due, opened.key) &&
    !find(loaded, opened.key);
  const above = kept ? [...due, opened] : due;
  if (above.length === 0) {
    return loaded;
  }
  const built = builtRows.get(loaded);
  if (
    built?.above.length === above.length &&
    built.above.every((entry, index) => entry === above[index])
  ) {
    return built.rows;
  }
  const rows = [...above, ...loaded.filter((entry) => !find(above, entry.key))];
  builtRows.set(loaded, { above, rows });
  return rows;
}

function find(rows: readonly ListEntry[], key: string | null): ListEntry | undefined {
  return rows.find((entry) => entry.key === key);
}

/** The row the person is on, before a selection reduced to one conversation has its say. */
function cursorIn(
  rows: readonly ListEntry[],
  { key }: InboxSelection,
  lastOpen: LastOpen,
): ListEntry | undefined {
  if (lastOpen.kind === "nothing") {
    return undefined;
  }
  const own = find(rows, key);
  const last = lastOpen.kind === "conversation" ? lastOpen : undefined;
  const held = last && (last.reached || !own) ? find(rows, last.key) : undefined;
  return held ?? own ?? rows[0];
}

function openedIn(
  rows: readonly ListEntry[],
  { key, list }: InboxSelection,
  last: LastOpen,
  open: ListEntry | undefined,
): LastOpen {
  if (last.kind === "nothing" || !open) {
    return last;
  }
  const seen = last.kind === "conversation" ? last : undefined;
  const reached = seen?.reached || find(rows, key) !== undefined;
  const replaced = seen !== undefined && seen.key !== open.key;
  const kept = replaced ? undefined : find(rows, seen ? seen.anchor : list.anchor);
  const anchor = kept?.key ?? open.key;
  return seen?.key === open.key && seen.reached === reached && seen.anchor === anchor
    ? seen
    : { kind: "conversation", key: open.key, reached, anchor };
}

/** `previous` itself when `next` remembers the same. */
function keep(previous: InboxPosition, next: InboxPosition): InboxPosition {
  return next.selection === previous.selection &&
    next.lastOpen === previous.lastOpen &&
    next.openedReminder === previous.openedReminder &&
    next.usedAlert === previous.usedAlert &&
    next.emptied === previous.emptied &&
    next.neighbours === previous.neighbours
    ? previous
    : next;
}

/** Stepping prepares the way the key moves; a jump prepares the way the list continues. */
const arrivals: Record<ListMove, Arrival> = {
  next: { kind: "stepped", direction: "forward" },
  previous: { kind: "stepped", direction: "backward" },
  first: { kind: "jumped", direction: "forward" },
  last: { kind: "jumped", direction: "backward" },
};

/** The selection with its range extending from where the last listing left the person. */
function anchored({ selection, lastOpen }: InboxPosition): InboxSelection {
  return lastOpen.kind !== "conversation" || lastOpen.anchor === selection.list.anchor
    ? selection
    : { ...selection, list: { ...selection.list, anchor: lastOpen.anchor } };
}

/** The selection after a step, or the position's own when the step changes nothing. */
function selectionAfter(
  position: InboxPosition,
  rows: readonly ListEntry[],
  open: ListEntry | undefined,
  step: PositionStep,
): InboxSelection {
  const selection = anchored(position);
  if (step.kind === "endSelection") {
    return selectOnly(open?.key ?? null, selection.view);
  }
  const shown = {
    keys: rows.map((entry) => entry.key),
    cursor: open?.key,
    selection: selection.list,
  };
  const next = stepList(selection, shown, step);
  if (next === selection) {
    return position.selection;
  }
  return {
    ...next,
    arrival: step.kind === "move" ? arrivals[step.move] : chosen,
    view: selection.view,
  };
}
