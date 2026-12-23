import { motionAllowed } from "../../../lib/motion";
import type { CommandId } from "../../../lib/shortcuts";
import { useShortcutActions } from "../../shortcuts/hooks/use-shortcut-actions";
import type { ListStep, RowModifiers } from "../helpers/list-step";
import { type ListMove, rowAfterMove } from "../helpers/row-after-move";
import { cancelActiveScroll, scrollRowIntoView } from "../helpers/scroll";

type ListNavigationOptions = {
  keys: readonly string[];
  cursor: string | undefined;
  /** Applies what the person did to the list's own position. */
  step: (step: ListStep) => void;
  rowSelector: (key: string) => string;
  emptyReason: string;
  titles?: Partial<Record<CommandId, string>>;
};

export function useListNavigation({
  keys,
  cursor,
  step,
  rowSelector,
  emptyReason,
  titles,
}: ListNavigationOptions) {
  function reveal(key: string) {
    const row = document.querySelector<HTMLElement>(rowSelector(key));
    const list = row?.closest<HTMLElement>(".inbox-list");
    if (!row || !list) {
      return;
    }
    row.focus({ preventScroll: true });
    scrollRowIntoView(list, row, motionAllowed());
  }

  function move(direction: ListMove, extend = false) {
    const target = rowAfterMove(keys, cursor, direction);
    if (target === undefined) {
      return;
    }
    step({ kind: "move", move: direction, extend });
    reveal(target);
  }

  function moveToTop() {
    const list = document.querySelector<HTMLElement>(".inbox-list");
    if (list) {
      list.scrollTop = 0;
    }
    move("first");
  }

  function focusRow(key: string) {
    step({ kind: "focus", key });
  }

  function chooseRow(key: string, modifiers: RowModifiers) {
    cancelActiveScroll();
    step({ kind: "choose", key, modifiers });
  }

  const commands: [CommandId, () => void][] = [
    ["listTop", moveToTop],
    ["next", () => move("next")],
    ["previous", () => move("previous")],
    ["first", () => move("first")],
    ["last", () => move("last")],
    ["extendNext", () => move("next", true)],
    ["extendPrevious", () => move("previous", true)],
    ["toggleSelect", () => step({ kind: "toggleMode" })],
    ["selectAll", () => step({ kind: "selectAll" })],
  ];
  const unavailable = keys.length === 0 ? emptyReason : undefined;
  useShortcutActions(
    commands.map(([id, run]) => [id, { run, unavailable, title: titles?.[id] }] as const),
  );

  return { focusRow, chooseRow };
}
