import { useState } from "react";
import { collapsed, isSelecting, selectedKeys, unselected } from "../../../lib/list-selection";
import {
  type ListPosition,
  type RowModifiers,
  stepList,
} from "../../list-navigation/helpers/list-step";
import { useListNavigation } from "../../list-navigation/hooks/use-list-navigation";
import { useShortcutActions } from "../../shortcuts/hooks/use-shortcut-actions";
import { clearSelection } from "../helpers/clear-selection";
import { draftListCursor } from "../helpers/list-cursor";

export function useDraftListNavigation(
  order: readonly string[],
  openId: string | null,
  discard: (ids: readonly string[]) => void,
) {
  const [position, setPosition] = useState<ListPosition>({ key: null, list: unselected });
  const cursor = draftListCursor(order, position.key, openId);
  const picked = selectedKeys(position.list, order, cursor);
  const selection =
    isSelecting(position.list) && picked.length === 0 ? collapsed(cursor ?? null) : position.list;
  const selected = new Set(selectedKeys(selection, order, cursor));
  const selecting = isSelecting(selection) && selected.size > 0;
  const list = useListNavigation({
    keys: order,
    cursor,
    step: (step) =>
      setPosition((previous) => stepList(previous, { keys: order, cursor, selection }, step)),
    rowSelector: (id) => `[data-draft-id="${CSS.escape(id)}"]`,
    emptyReason: "There are no drafts.",
    titles: { toggleSelect: "Select drafts", selectAll: "Select all drafts" },
  });

  function choose(id: string, modifiers: RowModifiers) {
    list.chooseRow(id, modifiers);
    return !modifiers.extend && !modifiers.toggle;
  }

  useShortcutActions([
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
    cursor,
    selected,
    selecting,
    focus: list.focusRow,
    choose,
    clear: () => setPosition(clearSelection),
  };
}
