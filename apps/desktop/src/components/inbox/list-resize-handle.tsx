import { useRef } from "react";

export const MIN_LIST_WIDTH = 280;
export const DEFAULT_LIST_WIDTH = 330;
const MAX_LIST_WIDTH = 640;
/** Room the reader keeps, so the list can never push it out of the window. */
const MIN_READER_WIDTH = 360;

export function clampListWidth(width: number) {
  const max = Math.max(
    MIN_LIST_WIDTH,
    Math.min(MAX_LIST_WIDTH, window.innerWidth - MIN_READER_WIDTH),
  );
  return Math.max(MIN_LIST_WIDTH, Math.min(width, max));
}

/** The drag edge between the message list and the reader. */
export function ListResizeHandle({
  width,
  onResize,
}: {
  width: number;
  onResize: (width: number) => void;
}) {
  const drag = useRef<{ x: number; width: number } | null>(null);
  return (
    <hr
      className="sidebar-resize-handle"
      tabIndex={0}
      aria-label="Resize message list"
      aria-orientation="vertical"
      aria-valuemin={MIN_LIST_WIDTH}
      aria-valuemax={clampListWidth(MAX_LIST_WIDTH)}
      aria-valuenow={Math.round(width)}
      onDoubleClick={() => onResize(DEFAULT_LIST_WIDTH)}
      onPointerDown={(event) => {
        if (event.button !== 0) {
          return;
        }
        event.preventDefault();
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { x: event.clientX, width };
      }}
      onPointerMove={(event) => {
        if (drag.current) {
          onResize(clampListWidth(drag.current.width + event.clientX - drag.current.x));
        }
      }}
      onPointerUp={(event) => {
        drag.current = null;
        event.currentTarget.releasePointerCapture(event.pointerId);
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
      onLostPointerCapture={() => {
        drag.current = null;
      }}
      onKeyDown={(event) => {
        if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) {
          return;
        }
        event.preventDefault();
        const next =
          event.key === "Home"
            ? MIN_LIST_WIDTH
            : event.key === "End"
              ? MAX_LIST_WIDTH
              : width + (event.key === "ArrowLeft" ? -10 : 10);
        onResize(clampListWidth(next));
      }}
    />
  );
}
