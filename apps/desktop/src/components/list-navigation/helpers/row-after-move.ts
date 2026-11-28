export type ListMove = "first" | "last" | "next" | "previous";

/**
 * The row a list-navigation command selects. With nothing selected (an alert's conversation
 * was not listed) `next` and `first` choose the first row and `previous` and `last` the
 * last, so the keyboard can always enter the list. Undefined when there are no rows.
 */
export function rowAfterMove(
  keys: readonly string[],
  selectedKey: string | undefined,
  move: ListMove,
): string | undefined {
  if (keys.length === 0) {
    return undefined;
  }
  const last = keys.length - 1;
  const current = selectedKey === undefined ? -1 : keys.indexOf(selectedKey);
  if (current === -1) {
    return keys[move === "previous" || move === "last" ? last : 0];
  }
  if (move === "first") {
    return keys[0];
  }
  if (move === "last") {
    return keys[last];
  }
  return keys[Math.max(0, Math.min(last, current + (move === "next" ? 1 : -1)))];
}
