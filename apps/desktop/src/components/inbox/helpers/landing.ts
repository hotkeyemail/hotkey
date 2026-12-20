import { collapsed, type ListSelection } from "../../../lib/list-selection";
import { type Arrival, chosen } from "../../../lib/reader-swap";

/** The Inbox list's cursor, how it got there, and the rows selected around it. */
export type InboxSelection = {
  key: string | null;
  arrival: Arrival;
  list: ListSelection;
  view: string;
};

/** The selection of one conversation, or of none with `null`. */
export function selectOnly(key: string | null, view: string): InboxSelection {
  return { key, arrival: chosen, list: collapsed(key), view };
}

/**
 * Where the selection lands once an action that began at `started` finishes. A selection made
 * while the action ran is a newer choice and stays, even when it is on the same conversation.
 */
export function landIfCurrent(
  current: InboxSelection,
  started: InboxSelection,
  key: string | null,
): InboxSelection {
  return current === started ? selectOnly(key, started.view) : current;
}
