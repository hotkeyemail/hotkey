export function matchScore(query: string, text: string): number {
  const needle = query.trim().toLowerCase();
  if (needle === "") {
    return 0;
  }
  const haystack = text.toLowerCase();
  const contiguous = haystack.indexOf(needle);
  if (contiguous >= 0) {
    const atSegmentStart = contiguous === 0 || haystack[contiguous - 1] === "/";
    return Math.max(0, 1000 - contiguous + (atSegmentStart ? 100 : 0));
  }
  let position = 0;
  let gaps = 0;
  for (const character of needle) {
    const found = haystack.indexOf(character, position);
    if (found < 0) {
      return -1;
    }
    gaps += found - position;
    position = found + 1;
  }
  return Math.max(0, 500 - gaps);
}

export function searchBy<Item>(
  items: readonly Item[],
  query: string,
  textOf: (item: Item) => string,
): Item[] {
  if (query.trim() === "") {
    return [...items];
  }
  return items
    .map((item, index) => ({ item, index, score: matchScore(query, textOf(item)) }))
    .filter((entry) => entry.score >= 0)
    .sort((first, second) => second.score - first.score || first.index - second.index)
    .map((entry) => entry.item);
}
