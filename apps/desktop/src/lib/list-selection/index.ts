export type ListSelection = {
  anchor: string | null;
  picked: ReadonlySet<string> | null;
};

import type { Change } from "../tauri/generated/bindings";

export const unselected: ListSelection = { anchor: null, picked: null };

export function collapsed(anchor: string | null): ListSelection {
  return { anchor, picked: null };
}

export function isSelecting(selection: ListSelection): boolean {
  return selection.picked !== null;
}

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

export function toggleMode(selection: ListSelection, cursor: string | undefined): ListSelection {
  if (isSelecting(selection) || cursor === undefined) {
    return collapsed(cursor ?? null);
  }
  return { anchor: cursor, picked: new Set([cursor]) };
}

export function afterFocus(selection: ListSelection, key: string): ListSelection {
  return isSelecting(selection) || selection.anchor === key ? selection : collapsed(key);
}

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

export function allHave(states: readonly boolean[]): boolean {
  return states.length > 0 && states.every(Boolean);
}

export function keysKeptUnread(change: Change, keys: readonly string[]): readonly string[] {
  return change.kind === "setUnread" && change.unread ? keys : [];
}
