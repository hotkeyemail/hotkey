import { type PointerEvent, type RefObject, useRef } from "react";
import {
  clampRect,
  type Edges,
  footprint,
  intersects,
  pushOut,
  type Rect,
  resizeRect,
} from "../helpers/layout";
import { useDeveloperPanels } from "./use-developer-panels";

interface Gesture {
  edges: Edges | null;
  x: number;
  y: number;
  origin: Rect;
  latest: Rect;
  obstacles: Rect[];
}

export interface GestureHandlers {
  onPointerDown: (event: PointerEvent<HTMLElement>) => void;
  onPointerMove: (event: PointerEvent<HTMLElement>) => void;
  onPointerUp: (event: PointerEvent<HTMLElement>) => void;
  onPointerCancel: (event: PointerEvent<HTMLElement>) => void;
}

function show(element: HTMLElement | null, rect: Rect, collapsed: boolean) {
  if (!element) {
    return;
  }
  element.style.left = `${rect.x}px`;
  element.style.top = `${rect.y}px`;
  element.style.width = `${rect.width}px`;
  if (!collapsed) {
    element.style.height = `${rect.height}px`;
  }
}
export function usePanelGesture(id: string, panel: RefObject<HTMLElement | null>) {
  const panels = useDeveloperPanels();
  const gesture = useRef<Gesture | null>(null);
  const collapsed = panels.isCollapsed(id);

  const handlersFor = (edges: Edges | null): GestureHandlers => ({
    onPointerDown: (event) => {
      if (event.button !== 0) {
        return;
      }
      const origin = panels.rects[id];
      if (!origin) {
        return;
      }
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      gesture.current = {
        edges,
        x: event.clientX,
        y: event.clientY,
        origin,
        latest: origin,
        obstacles: panels.obstaclesFor(id),
      };
      panels.raise(id);
      panels.beginGesture(id);
    },
    onPointerMove: (event) => {
      const active = gesture.current;
      if (!active) {
        return;
      }
      const dx = event.clientX - active.x;
      const dy = event.clientY - active.y;
      let next: Rect;
      if (active.edges) {
        next = resizeRect(active.origin, dx, dy, active.edges, panels.viewport);
        if (active.obstacles.some((obstacle) => intersects(footprint(next, collapsed), obstacle))) {
          return;
        }
      } else {
        const moved = clampRect(
          { ...active.origin, x: active.origin.x + dx, y: active.origin.y + dy },
          panels.viewport,
          collapsed,
        );
        const placed = pushOut(footprint(moved, collapsed), active.obstacles, panels.viewport);
        next = { ...moved, x: placed.x, y: placed.y };
      }
      active.latest = next;
      show(panel.current, next, collapsed);
    },
    onPointerUp: (event) => {
      const active = gesture.current;
      gesture.current = null;
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
      if (active) {
        panels.commit(id, active.latest);
      }
    },
    onPointerCancel: (event) => {
      const active = gesture.current;
      gesture.current = null;
      if (active) {
        show(panel.current, active.origin, collapsed);
        panels.commit(id, active.origin);
      }
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
    },
  });

  return { move: handlersFor(null), resize: (edges: Edges) => handlersFor(edges) };
}
