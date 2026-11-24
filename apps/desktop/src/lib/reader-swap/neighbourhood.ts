import type { Arrival, StepDirection } from "./arrival";
import { NEIGHBOUR_AHEAD, NEIGHBOUR_RADIUS } from "./timing";

export function around<T>(items: readonly T[], index: number, radius: number): T[] {
  if (index < 0) {
    return [];
  }
  const found: T[] = [];
  for (let distance = 1; distance <= radius; distance++) {
    for (const item of [items[index + distance], items[index - distance]]) {
      if (item !== undefined) {
        found.push(item);
      }
    }
  }
  return found;
}

export function ahead<T>(
  items: readonly T[],
  index: number,
  direction: StepDirection,
  count: number,
): T[] {
  if (index < 0) {
    return [];
  }
  const step = direction === "forward" ? 1 : -1;
  const found: T[] = [];
  for (let distance = 1; distance <= count; distance++) {
    const item = items[index + step * distance];
    if (item === undefined) {
      break;
    }
    found.push(item);
  }
  return found;
}

export function neighbourhood<T>(items: readonly T[], index: number, arrival: Arrival): T[] {
  return arrival.kind === "chosen"
    ? around(items, index, NEIGHBOUR_RADIUS)
    : ahead(items, index, arrival.direction, NEIGHBOUR_AHEAD);
}
