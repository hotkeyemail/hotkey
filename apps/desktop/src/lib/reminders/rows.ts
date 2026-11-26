import type { ListEntry } from "../conversations";

export function inboxRows(
  reminded: ListEntry[],
  opened: ListEntry | null,
  selectedKey: string | null,
  listed: ListEntry[],
): ListEntry[] {
  const kept =
    opened !== null &&
    opened.key === selectedKey &&
    !reminded.some((entry) => entry.key === opened.key) &&
    !listed.some((entry) => entry.key === opened.key)
      ? [opened]
      : [];
  return [...reminded, ...kept, ...listed];
}
