import type { CSSProperties, KeyboardEvent, PointerEvent } from "react";

/**
 * Drag-and-drop ordering for a short vertical list, without a library. A grip handle starts a
 * drag with the pointer or, from the keyboard, Space picks an item up, the arrow keys move it,
 * Space drops it and Escape puts it back. Other items slide out of the way, and a dropped item
 * settles into its place before the new order is reported.
 */

/** The new place of an item moved from `from` to `to`. */
export function moveItem<T>(items: readonly T[], from: number, to: number): T[] {
  const next = [...items];
  if (from < 0 || from >= items.length) {
    return next;
  }
  const moved = next.splice(from, 1);
  next.splice(Math.max(0, Math.min(to, next.length)), 0, ...moved);
  return next;
}

/** Cancel a drop when the measured list changed instead of submitting an incomplete order. */
export function dropOrder(
  before: readonly number[],
  current: readonly number[],
  id: number,
  to: number,
): number[] | null {
  if (before.length !== current.length || before.some((item, index) => item !== current[index])) {
    return null;
  }
  return moveItem(current, current.indexOf(id), to);
}

export type ItemBox = { top: number; height: number };

/**
 * The index the dragged item would take, from where its center now is. Items keep their own
 * boxes; the dragged item's center crossing another item's middle swaps them.
 */
export function targetIndex(
  boxes: readonly ItemBox[],
  draggedIndex: number,
  offset: number,
): number {
  const dragged = boxes[draggedIndex];
  if (!dragged) {
    return draggedIndex;
  }
  const center = dragged.top + dragged.height / 2 + offset;
  let target = draggedIndex;
  boxes.forEach((box, index) => {
    const middle = box.top + box.height / 2;
    if (index < draggedIndex && center < middle) {
      target = Math.min(target, index);
    } else if (index > draggedIndex && center > middle) {
      target = Math.max(target, index);
    }
  });
  return target;
}

/**
 * How far the item at `index` slides while another item is dragged from `draggedIndex` to
 * `target`: up or down by the dragged item's height plus the gap, when it lies in between.
 */
export function shiftOf(index: number, draggedIndex: number, target: number, step: number): number {
  if (index === draggedIndex) {
    return 0;
  }
  if (draggedIndex < target && index > draggedIndex && index <= target) {
    return -step;
  }
  if (draggedIndex > target && index < draggedIndex && index >= target) {
    return step;
  }
  return 0;
}

/** Measured sibling displacement and the dragged item's final top after reordering. */
export function dragLayout(
  boxes: readonly ItemBox[],
  from: number,
  to: number,
): { step: number; offset: number } {
  const source = boxes[from];
  const destination = boxes[to];
  if (!source || !destination) {
    return { step: 0, offset: 0 };
  }
  const next = boxes[from + 1];
  const previous = boxes[from - 1];
  const gap = next
    ? next.top - source.top - source.height
    : previous
      ? source.top - previous.top - previous.height
      : 0;
  return {
    step: source.height + gap,
    offset:
      to > from
        ? destination.top + destination.height - source.top - source.height
        : destination.top - source.top,
  };
}

/** Milliseconds a dropped item takes to settle; matches the CSS transition. */
export const SETTLE_MILLISECONDS = 160;

export type Drag = {
  id: number;
  boxes: ItemBox[];
  startY: number;
  pointerId: number;
  /** How far the pointer has moved. */
  offset: number;
  /** Set once the pointer is released, while the item settles. */
  settledTo?: number;
};

export type SortableItemProps = {
  "data-sortable-id": number;
  "data-dragging"?: true;
  "data-settling"?: true;
  style: CSSProperties;
};

export type SortableHandleProps = {
  onPointerDown: (event: PointerEvent<HTMLElement>) => void;
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
  "aria-pressed": boolean;
  "aria-describedby"?: string;
};

export type Options = {
  ids: readonly number[];
  /** Names an item for announcements. */
  label: (id: number) => string;
  /** Called with the new order once the item is dropped. */
  onReorder: (order: number[]) => void;
  /** While set, no item can be picked up, for example while the last order is being stored. */
  disabled?: boolean;
};
