/**
 * Which conversations of a list are selected, apart from the cursor row the reader shows.
 *
 * `picked` is `null` outside select mode, where the cursor row alone is selected. The anchor is
 * the row a range grows from; outside select mode it follows the cursor.
 */
export type ListSelection = {
  anchor: string | null;
  picked: ReadonlySet<string> | null;
};

export const unselected: ListSelection = { anchor: null, picked: null };

export function collapsed(anchor: string | null): ListSelection {
  return { anchor, picked: null };
}

export function isSelecting(selection: ListSelection): boolean {
  return selection.picked !== null;
}

/** The selected keys in list order. Rows that left the list are not selected any more. */
export function selectedKeys(
  selection: ListSelection,
  order: readonly string[],
  cursor: string | undefined,
): string[] {
  const { picked } = selection;
  if (picked === null) {
    return cursor === undefined ? [] : [cursor];
  }
  return order.filter((key) => picked.has(key));
}

function between(order: readonly string[], from: string, to: string): Set<string> {
  const start = order.indexOf(from);
  const end = order.indexOf(to);
  if (start < 0 || end < 0) {
    return new Set([to]);
  }
  return new Set(order.slice(Math.min(start, end), Math.max(start, end) + 1));
}

/** Starts select mode on the cursor row, or leaves it. */
export function toggleMode(selection: ListSelection, cursor: string | undefined): ListSelection {
  if (isSelecting(selection) || cursor === undefined) {
    return collapsed(cursor ?? null);
  }
  return { anchor: cursor, picked: new Set([cursor]) };
}

/**
 * What a row taking focus does to the selection. Moving the cursor focuses its row in the same
 * key press that extended a range, so focus keeps a range and only a plain focus collapses.
 */
export function afterFocus(selection: ListSelection, key: string): ListSelection {
  return isSelecting(selection) ? selection : collapsed(key);
}

/** Selects the range from the anchor to `target`, replacing the rest of the selection. */
export function extendTo(
  selection: ListSelection,
  order: readonly string[],
  cursor: string | undefined,
  target: string,
): ListSelection {
  const kept =
    selection.anchor !== null && order.includes(selection.anchor) ? selection.anchor : null;
  const anchor = kept ?? cursor ?? target;
  return { anchor, picked: between(order, anchor, target) };
}

/** Adds the row to the selection, or removes it, and makes it the anchor. */
export function toggleKey(
  selection: ListSelection,
  order: readonly string[],
  cursor: string | undefined,
  key: string,
): ListSelection {
  const picked = new Set(selectedKeys(selection, order, cursor));
  if (!picked.delete(key)) {
    picked.add(key);
  }
  return picked.size === 0 ? collapsed(null) : { anchor: key, picked };
}

export function selectAll(
  selection: ListSelection,
  order: readonly string[],
  cursor: string | undefined,
): ListSelection {
  return { anchor: selection.anchor ?? cursor ?? order[0] ?? null, picked: new Set(order) };
}

/**
 * The row to continue from once `removed` rows leave the list: the one below the selection, or
 * the one above when nothing is below.
 */
export function landingAfterRemoval(
  order: readonly string[],
  removed: readonly string[],
): string | undefined {
  const indexes = removed.map((key) => order.indexOf(key)).filter((index) => index >= 0);
  if (indexes.length === 0) {
    return undefined;
  }
  const gone = new Set(removed);
  return (
    order[Math.max(...indexes) + 1] ??
    order[Math.min(...indexes) - 1] ??
    order.find((key) => !gone.has(key))
  );
}

/**
 * Whether every selected conversation already has the state, so a toggle flips them all back
 * instead of setting the state on the ones that lack it.
 */
export function allHave(states: readonly boolean[]): boolean {
  return states.length > 0 && states.every(Boolean);
}
