import { useShortcutActions } from "../../shortcuts/hooks/use-shortcut-actions";

function focusRow(step: (rows: HTMLElement[], focusedIndex: number) => number) {
  const rows = [...document.querySelectorAll<HTMLElement>(".drafts-page .draft-row .message-row")];
  if (rows.length === 0) {
    return;
  }
  const focusedIndex = rows.indexOf(document.activeElement as HTMLElement);
  const target = rows[Math.max(0, Math.min(rows.length - 1, step(rows, focusedIndex)))];
  target?.focus();
}

export function useDraftListNavigation() {
  useShortcutActions([
    ["next", { run: () => focusRow((_rows, index) => index + 1) }],
    ["previous", { run: () => focusRow((_rows, index) => (index < 0 ? 0 : index - 1)) }],
    ["first", { run: () => focusRow(() => 0) }],
    ["last", { run: () => focusRow((rows) => rows.length - 1) }],
  ]);
}
