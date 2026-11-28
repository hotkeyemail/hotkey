import { useRef, useState } from "react";
import {
  afterFocus,
  collapsed,
  extendTo,
  isSelecting,
  selectAll,
  selectedKeys,
  toggleKey,
  toggleMode,
  unselected,
} from "../../../lib/list-selection";
import { useShortcutActions } from "../../shortcuts/hooks/use-shortcut-actions";
import { draftListCursor } from "../helpers/list-cursor";

export function useDraftListNavigation(
  order: readonly string[],
  openId: string | null,
  discard: (ids: readonly string[]) => void,
) {
  const listRef = useRef<HTMLUListElement>(null);
  const [focused, setFocused] = useState<string | null>(null);
  const [savedSelection, setSelection] = useState(unselected);
  const cursor = draftListCursor(order, focused, openId);
  const picked = selectedKeys(savedSelection, order, cursor);
  const selection =
    isSelecting(savedSelection) && picked.length === 0 ? collapsed(cursor ?? null) : savedSelection;
  const selected = new Set(selectedKeys(selection, order, cursor));
  const selecting = isSelecting(selection) && selected.size > 0;

  function focus(id: string) {
    setFocused(id);
    setSelection((previous) => afterFocus(previous, id));
  }

  function move(direction: "next" | "previous" | "first" | "last", extend = false) {
    const current = order.indexOf(cursor ?? "");
    const index =
      direction === "first"
        ? 0
        : direction === "last"
          ? order.length - 1
          : Math.min(order.length - 1, Math.max(0, current + (direction === "next" ? 1 : -1)));
    const target = order[index];
    if (!target) {
      return;
    }
    const list = extend ? extendTo(selection, order, cursor, target) : selection;
    listRef.current
      ?.querySelector<HTMLButtonElement>(`[data-draft-id="${CSS.escape(target)}"]`)
      ?.focus();
    setSelection(afterFocus(list, target));
    setFocused(target);
  }

  function choose(
    id: string,
    modifiers: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean },
  ) {
    setFocused(id);
    if (modifiers.shiftKey) {
      setSelection(extendTo(selection, order, cursor, id));
      return false;
    }
    if (modifiers.metaKey || modifiers.ctrlKey) {
      const toggled = toggleKey(selection, order, isSelecting(selection) ? cursor : undefined, id);
      setSelection(toggled);
      return false;
    }
    setSelection(collapsed(id));
    return true;
  }

  function moveToTop() {
    move("first");
    if (listRef.current) {
      listRef.current.scrollTop = 0;
    }
  }

  const unavailable = order.length === 0 ? "There are no drafts." : undefined;
  useShortcutActions([
    ["listTop", { run: moveToTop, unavailable }],
    ["next", { run: () => move("next"), unavailable }],
    ["previous", { run: () => move("previous"), unavailable }],
    ["first", { run: () => move("first"), unavailable }],
    ["last", { run: () => move("last"), unavailable }],
    ["extendNext", { run: () => move("next", true), unavailable }],
    ["extendPrevious", { run: () => move("previous", true), unavailable }],
    [
      "toggleSelect",
      {
        run: () => setSelection(toggleMode(selection, cursor)),
        title: "Select drafts",
        unavailable,
      },
    ],
    [
      "selectAll",
      {
        run: () => setSelection(selectAll(selection, order, cursor)),
        title: "Select all drafts",
        unavailable,
      },
    ],
    [
      "trash",
      {
        run: () => discard([...selected]),
        title: selected.size > 1 ? "Discard selected drafts" : "Discard draft",
        unavailable: selected.size === 0 ? "There is no draft selected." : undefined,
      },
    ],
  ]);

  return {
    listRef,
    cursor,
    selected,
    selecting,
    focus,
    choose,
    clear: () => setSelection(collapsed(cursor ?? null)),
  };
}
