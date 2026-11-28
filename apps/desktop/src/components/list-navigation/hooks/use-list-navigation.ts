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
} from "../../../lib/list-selection";
import { motionAllowed } from "../../../lib/motion";
import type { CommandId } from "../../../lib/shortcuts";
import { useShortcutActions } from "../../shortcuts/hooks/use-shortcut-actions";
import { type ListMove, rowAfterMove } from "../helpers/row-after-move";
import { scrollRowIntoView } from "../helpers/scroll";

export type ListPosition = { key: string | null; list: ListSelection };

export type RowModifiers = { extend: boolean; toggle: boolean };

type ListNavigationOptions = {
  keys: readonly string[];
  cursor: string | undefined;
  selection: ListSelection;
  update: (apply: (previous: ListPosition) => ListPosition, move?: ListMove) => void;
  rowSelector: (key: string) => string;
  emptyReason: string;
  titles?: Partial<Record<CommandId, string>>;
};

export function useListNavigation({
  keys,
  cursor,
  selection,
  update,
  rowSelector,
  emptyReason,
  titles,
}: ListNavigationOptions) {
  const selecting = isSelecting(selection);

  // Focusing a row would scroll it into view with an instant jump, so focus without scrolling
  // and animate the scroll ourselves.
  function reveal(key: string) {
    const row = document.querySelector<HTMLElement>(rowSelector(key));
    const list = row?.closest<HTMLElement>(".inbox-list");
    if (!row || !list) {
      return;
    }
    row.focus({ preventScroll: true });
    scrollRowIntoView(list, row, motionAllowed());
  }

  function move(direction: ListMove, extend = selecting) {
    const target = rowAfterMove(keys, cursor, direction);
    if (target === undefined) {
      return;
    }
    const list = extend ? extendTo(selection, keys, cursor, target) : collapsed(target);
    update(() => ({ key: target, list }), direction);
    reveal(target);
  }

  function moveToTop() {
    const list = document.querySelector<HTMLElement>(".inbox-list");
    if (list) {
      list.scrollTop = 0;
    }
    move("first");
  }

  function changeSelection(list: ListSelection) {
    update((previous) => ({ key: cursor ?? previous.key, list }));
  }

  function focusRow(key: string) {
    update((previous) => {
      const list = afterFocus(previous.list, key);
      return list === previous.list && previous.key === key ? previous : { key, list };
    });
  }

  function chooseRow(key: string, modifiers: RowModifiers) {
    if (modifiers.extend) {
      const list = extendTo(selection, keys, cursor, key);
      update(() => ({ key, list }));
    } else if (modifiers.toggle) {
      const list = toggleKey(selection, keys, cursor, key);
      const remaining = selectedKeys(list, keys, key);
      const next = remaining.includes(key) ? key : (remaining[0] ?? key);
      update(() => ({ key: next, list: isSelecting(list) ? list : collapsed(next) }));
    } else {
      update(() => ({ key, list: collapsed(key) }));
    }
  }

  const commands: [CommandId, () => void][] = [
    ["listTop", moveToTop],
    ["next", () => move("next")],
    ["previous", () => move("previous")],
    ["first", () => move("first")],
    ["last", () => move("last")],
    ["extendNext", () => move("next", true)],
    ["extendPrevious", () => move("previous", true)],
    ["toggleSelect", () => changeSelection(toggleMode(selection, cursor))],
    ["selectAll", () => changeSelection(selectAll(selection, keys, cursor))],
  ];
  const unavailable = keys.length === 0 ? emptyReason : undefined;
  useShortcutActions(
    commands.map(([id, run]) => [id, { run, unavailable, title: titles?.[id] }] as const),
  );

  return { focusRow, chooseRow };
}
