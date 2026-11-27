export function draftListCursor(
  order: readonly string[],
  focusedId: string | null,
  openId: string | null,
): string | undefined {
  return order.find((id) => id === focusedId) ?? order.find((id) => id === openId) ?? order[0];
}
