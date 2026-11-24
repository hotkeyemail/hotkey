import {
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
  useCallback,
  useRef,
  useState,
} from "react";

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

type Drag = {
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

type Options = {
  ids: readonly number[];
  /** Names an item for announcements. */
  label: (id: number) => string;
  /** Called with the new order once the item is dropped. */
  onReorder: (order: number[]) => void;
  /** While set, no item can be picked up, for example while the last order is being stored. */
  disabled?: boolean;
};

/** The state and props to make a list sortable; see the module comment for the interactions. */
export function useSortableList({ ids, label, onReorder, disabled = false }: Options) {
  const container = useRef<HTMLElement | null>(null);
  const latest = useRef({ ids, label, onReorder });
  latest.current = { ids, label, onReorder };
  const [drag, setDrag] = useState<Drag | null>(null);
  // The order while an item is held with the keyboard.
  const [held, setHeld] = useState<{ id: number; order: number[]; from: number[] } | null>(null);
  const [announcement, setAnnouncement] = useState("");
  // An account removed while held releases the hold, so the others can be picked up again.
  if (held && !ids.includes(held.id)) {
    setHeld(null);
  }
  // An account removed mid-drag ends the drag, because its pointer listeners went with it.
  if (drag && !ids.includes(drag.id)) {
    setDrag(null);
  }
  const settling = useRef<ReturnType<typeof setTimeout> | null>(null);

  const measure = useCallback((): ItemBox[] => {
    const nodes = ids.map((id) =>
      container.current?.querySelector<HTMLElement>(`[data-sortable-id="${id}"]`),
    );
    return nodes.map((node) => ({
      top: node?.offsetTop ?? 0,
      height: node?.offsetHeight ?? 0,
    }));
  }, [ids]);

  const draggedIndex = drag ? ids.indexOf(drag.id) : -1;
  const target =
    drag && draggedIndex !== -1 ? targetIndex(drag.boxes, draggedIndex, drag.offset) : -1;
  const step = drag ? dragLayout(drag.boxes, draggedIndex, target).step : 0;

  function finishDrop(id: number, before: readonly number[], to: number) {
    settling.current = null;
    setDrag(null);
    const current = latest.current;
    const order = dropOrder(before, current.ids, id, to);
    if (order === null) {
      setAnnouncement("Move cancelled because the account list changed.");
      return;
    }
    if (order.some((item, index) => item !== current.ids[index])) {
      current.onReorder(order);
      setAnnouncement(
        `${current.label(id)} moved to position ${order.indexOf(id) + 1} of ${order.length}.`,
      );
    }
  }

  function startPointer(id: number, event: PointerEvent<HTMLElement>) {
    if (event.button !== 0 || drag || held || disabled) {
      return;
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    const started: Drag = {
      id,
      boxes: measure(),
      startY: event.clientY,
      pointerId: event.pointerId,
      offset: 0,
    };
    setDrag(started);
    const handle = event.currentTarget;
    const move = (moveEvent: globalThis.PointerEvent) => {
      if (moveEvent.pointerId !== started.pointerId) {
        return;
      }
      setDrag((current) =>
        current ? { ...current, offset: moveEvent.clientY - started.startY } : current,
      );
    };
    const up = (upEvent: globalThis.PointerEvent) => {
      if (upEvent.pointerId !== started.pointerId) {
        return;
      }
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      const cancelled = upEvent.type === "pointercancel";
      const from = ids.indexOf(id);
      const offset = upEvent.clientY - started.startY;
      const to = cancelled ? from : targetIndex(started.boxes, from, offset);
      const settleOffset = dragLayout(started.boxes, from, to).offset;
      setDrag({ ...started, offset, settledTo: settleOffset });
      settling.current = setTimeout(() => finishDrop(id, ids, to), SETTLE_MILLISECONDS);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  }

  function keyboard(id: number, event: KeyboardEvent<HTMLElement>) {
    const position = (order: readonly number[]) => `${order.indexOf(id) + 1} of ${order.length}`;
    if (!held) {
      if (!disabled && (event.key === " " || event.key === "Enter")) {
        event.preventDefault();
        setHeld({ id, order: [...ids], from: [...ids] });
        setAnnouncement(
          `${label(id)} picked up, position ${position(ids)}. Use the arrow keys to move it, Space to drop it, Escape to cancel.`,
        );
      }
      return;
    }
    if (held.id !== id) {
      return;
    }
    const index = held.order.indexOf(id);
    if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      const to = index + (event.key === "ArrowUp" ? -1 : 1);
      if (to < 0 || to >= held.order.length) {
        return;
      }
      const order = moveItem(held.order, index, to);
      setHeld({ ...held, order });
      setAnnouncement(`${label(id)}, position ${position(order)}.`);
    } else if (event.key === " " || event.key === "Enter") {
      event.preventDefault();
      setHeld(null);
      const order = dropOrder(held.from, ids, id, held.order.indexOf(id));
      if (order === null) {
        setAnnouncement("Move cancelled because the account list changed.");
        return;
      }
      if (order.some((item, i) => item !== ids[i])) {
        onReorder(order);
      }
      setAnnouncement(`${label(id)} dropped, position ${position(held.order)}.`);
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setHeld(null);
      setAnnouncement(`Move cancelled. ${label(id)} stays at position ${position(held.from)}.`);
    }
  }

  /** The ids in the order to draw them: the held order while the keyboard moves one. */
  const order = held ? held.order : ids;

  function itemProps(id: number): SortableItemProps {
    const index = ids.indexOf(id);
    if (drag && draggedIndex !== -1) {
      if (id === drag.id) {
        const y = drag.settledTo ?? drag.offset;
        return {
          "data-sortable-id": id,
          "data-dragging": true,
          "data-settling": drag.settledTo === undefined ? undefined : true,
          style: { transform: `translateY(${y}px)` },
        };
      }
      const settledTarget =
        drag.settledTo === undefined ? target : targetIndex(drag.boxes, draggedIndex, drag.offset);
      return {
        "data-sortable-id": id,
        style: { transform: `translateY(${shiftOf(index, draggedIndex, settledTarget, step)}px)` },
      };
    }
    return { "data-sortable-id": id, style: {} };
  }

  function handleProps(id: number): SortableHandleProps {
    return {
      onPointerDown: (event) => startPointer(id, event),
      onKeyDown: (event) => keyboard(id, event),
      "aria-pressed": held?.id === id,
    };
  }

  return {
    containerRef: container,
    order,
    itemProps,
    handleProps,
    dragging: drag !== null || held !== null,
    announcement,
  };
}
