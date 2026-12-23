import {
  afterFocus,
  collapsed,
  extendTo,
  isSelecting,
  type ListSelection,
  selectAll,
  selectedKeys,
  toggleKey,
  toggleMode,
} from "../list-selection";
import { type ListMove, rowAfterMove } from "./row-after-move";

export { type ListMove, rowAfterMove };

/** The row a person is on, and the rows selected around it. */
export type ListPosition = { key: string | null; list: ListSelection };

export type RowModifiers = { extend: boolean; toggle: boolean };

/** Something a person does in a list, by keyboard or pointer. */
export type ListStep =
  /** While a selection is on, every move extends it. */
  | { kind: "move"; move: ListMove; extend: boolean }
  | { kind: "focus"; key: string }
  | { kind: "choose"; key: string; modifiers: RowModifiers }
  | { kind: "toggleMode" }
  | { kind: "selectAll" };

/** The list as the person sees it when they act. */
export type ShownList = {
  keys: readonly string[];
  cursor: string | undefined;
  selection: ListSelection;
};

/** Where a step leads. Returns `previous` itself when it changes nothing. */
export function stepList(previous: ListPosition, shown: ShownList, step: ListStep): ListPosition {
  const { keys, cursor, selection } = shown;
  switch (step.kind) {
    case "move": {
      const target = rowAfterMove(keys, cursor, step.move);
      if (target === undefined) {
        return previous;
      }
      return {
        key: target,
        list:
          step.extend || isSelecting(selection)
            ? extendTo(selection, keys, cursor, target)
            : collapsed(target),
      };
    }
    case "focus": {
      const list = afterFocus(previous.list, step.key);
      return list === previous.list && previous.key === step.key
        ? previous
        : { key: step.key, list };
    }
    case "choose":
      return chooseRow(shown, step.key, step.modifiers);
    case "toggleMode":
      return { key: cursor ?? previous.key, list: toggleMode(selection, cursor) };
    case "selectAll":
      return { key: cursor ?? previous.key, list: selectAll(selection, keys, cursor) };
  }
}

function chooseRow(
  { keys, cursor, selection }: ShownList,
  key: string,
  modifiers: RowModifiers,
): ListPosition {
  if (modifiers.extend) {
    return { key, list: extendTo(selection, keys, cursor, key) };
  }
  if (!modifiers.toggle) {
    return { key, list: collapsed(key) };
  }
  const list = toggleKey(selection, keys, cursor, key);
  const remaining = selectedKeys(list, keys, key);
  const next = remaining.includes(key) ? key : (remaining[0] ?? key);
  return { key: next, list: isSelecting(list) ? list : collapsed(next) };
}
