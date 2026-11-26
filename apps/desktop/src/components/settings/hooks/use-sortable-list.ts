import { type KeyboardEvent, type PointerEvent, useCallback, useRef, useState } from "react";
import { flushSync } from "react-dom";
import {
  type Drag,
  dragLayout,
  dropOrder,
  type ItemBox,
  moveItem,
  type Options,
  type SortableHandleProps,
  type SortableItemProps,
  shiftOf,
  targetIndex,
} from "../helpers/sortable";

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
      const row = handle.closest<HTMLElement>("[data-sortable-id]");
      flushSync(() => setDrag({ ...started, offset, settledTo: settleOffset }));
      const transition = row
        ?.getAnimations()
        .find(
          (animation) =>
            "transitionProperty" in animation && animation.transitionProperty === "transform",
        );
      if (transition) {
        void transition.finished.then(
          () => finishDrop(id, ids, to),
          () => finishDrop(id, ids, to),
        );
      } else {
        finishDrop(id, ids, to);
      }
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
