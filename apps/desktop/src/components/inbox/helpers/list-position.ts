import type { ListEntry } from "../../../lib/conversations";
import { isSelecting, selectedKeys, unselected } from "../../../lib/list-selection";
import {
  type Arrival,
  chosen,
  neighbourhood,
  type ReaderTarget,
  readerTarget,
  sameTargets,
} from "../../../lib/reader-swap";
import { type ListStep, stepList } from "../../list-navigation/helpers/list-step";
import type { ListMove } from "../../list-navigation/helpers/row-after-move";
import { type InboxSelection, selectOnly } from "./landing";

/** Older mail is needed when the open conversation is this close to the loaded end. */
const LOAD_AHEAD_ROWS = 10;

/** What narrows the list. Changing it ends a selection. */
export type InboxView = { searchText: string | undefined; unreadOnly: boolean };

/** The conversations on screen, in order, and the view they belong to. */
export type InboxListing = { view: InboxView; rows: readonly ListEntry[] };

/** What the last listing had open for the current selection. */
type LastOpen =
  /** This selection has not met a listing yet. */
  | { kind: "unread" }
  /** Nothing is open until the person opens something. */
  | { kind: "nothing" }
  /**
   * `reached` once the selection's own conversation was listed. From then on, another one
   * standing in for it stays open even if it comes back.
   */
  | { kind: "conversation"; key: string; reached: boolean };

/**
 * What the Inbox remembers of its list position. Read it with `readPosition`. Only `selection`
 * changes identity when the person makes a choice, so an action can tell a newer one apart.
 */
export type InboxPosition = {
  selection: InboxSelection;
  lastOpen: LastOpen;
  neighbours: readonly ReaderTarget[];
};

/** Something that moves the list position. */
export type PositionStep = ListStep | { kind: "endSelection" } | { kind: "openNothing" };

/** The list position as one listing shows it. */
export type PositionAnswers = {
  /**
   * The position to keep for the next listing: the same object when there is nothing new to
   * remember.
   */
  position: InboxPosition;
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
};

/** The position of a list just opened: its first conversation is open. */
export function startPosition(view: InboxView): InboxPosition {
  return {
    selection: { key: null, arrival: chosen, list: unselected, view: viewKey(view) },
    lastOpen: { kind: "unread" },
    neighbours: [],
  };
}

/** Answers for one listing. Reading the returned position with the same listing gives it back. */
export function readPosition(previous: InboxPosition, listing: InboxListing): PositionAnswers {
  const { rows } = listing;
  const { selection, lastOpen } = inView(previous, listing.view);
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
      neighbours,
    }),
    open,
    targets,
    selecting,
    stepping: selection.arrival.kind === "stepped",
    neighbours,
    needsOlder: index >= 0 && index >= rows.length - LOAD_AHEAD_ROWS,
  };
}

/** The position after a step made on `listing`. */
export function stepPosition(
  previous: InboxPosition,
  listing: InboxListing,
  step: PositionStep,
): InboxPosition {
  const { position, open } = readPosition(previous, listing);
  const next = selectionAfter(position.selection, listing, open, step);
  if (next === position.selection) {
    return position;
  }
  const staysClosed =
    step.kind === "openNothing" || (next.key === null && position.lastOpen.kind === "nothing");
  return readPosition(
    { ...position, selection: next, lastOpen: { kind: staysClosed ? "nothing" : "unread" } },
    listing,
  ).position;
}

/** Changes the selection from outside the list, as landing after an action and Undo do. */
export function changeSelection(
  position: InboxPosition,
  update: (current: InboxSelection) => InboxSelection,
): InboxPosition {
  const selection = update(position.selection);
  return selection === position.selection
    ? position
    : { ...position, selection, lastOpen: { kind: "unread" } };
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
    lastOpen: lastOpen.kind === "nothing" ? lastOpen : { kind: "unread" },
  };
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
  { key }: InboxSelection,
  last: LastOpen,
  open: ListEntry | undefined,
): LastOpen {
  if (last.kind === "nothing" || !open) {
    return last;
  }
  const reached = (last.kind === "conversation" && last.reached) || find(rows, key) !== undefined;
  return last.kind === "conversation" && last.key === open.key && last.reached === reached
    ? last
    : { kind: "conversation", key: open.key, reached };
}

/** `previous` itself when `next` remembers the same. */
function keep(previous: InboxPosition, next: InboxPosition): InboxPosition {
  return next.selection === previous.selection &&
    next.lastOpen === previous.lastOpen &&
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

function selectionAfter(
  selection: InboxSelection,
  { rows }: InboxListing,
  open: ListEntry | undefined,
  step: PositionStep,
): InboxSelection {
  if (step.kind === "openNothing") {
    return selectOnly(null, selection.view);
  }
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
    return selection;
  }
  return {
    ...next,
    arrival: step.kind === "move" ? arrivals[step.move] : chosen,
    view: selection.view,
  };
}
