import { useRef } from "react";

type ResizeHandleProps = {
  /** What is resized, for assistive technology: "Resize sidebar". */
  label: string;
  /** The id of the resized element, when it has one. */
  controls?: string;
  width: number;
  min: number;
  max: number;
  /** Double-click returns here. */
  defaultWidth: number;
  /** Keeps a width inside what the window can hold right now. */
  clamp: (width: number) => number;
  /** Shows a width while dragging, without a React render per pointer move. */
  preview: (width: number) => void;
  /** Keeps a width: at the end of a drag, and for keys and double-click. */
  onResize: (width: number) => void;
};

/**
 * A vertical drag edge on the right of a pane. Dragging previews each width through `preview`
 * and commits the last one on release; arrow keys, Home and End step the width directly.
 */
export function ResizeHandle({
  label,
  controls,
  width,
  min,
  max,
  defaultWidth,
  clamp,
  preview,
  onResize,
}: ResizeHandleProps) {
  const drag = useRef<{ x: number; width: number; latest: number } | null>(null);
  const finish = () => {
    if (drag.current) {
      onResize(drag.current.latest);
      drag.current = null;
    }
  };
  return (
    <hr
      className="resize-handle"
      tabIndex={0}
      aria-label={label}
      aria-orientation="vertical"
      aria-controls={controls}
      aria-valuemin={min}
      aria-valuemax={clamp(max)}
      aria-valuenow={Math.round(width)}
      onDoubleClick={() => onResize(clamp(defaultWidth))}
      onPointerDown={(event) => {
        if (event.button !== 0) {
          return;
        }
        event.preventDefault();
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { x: event.clientX, width, latest: width };
      }}
      onPointerMove={(event) => {
        if (drag.current) {
          drag.current.latest = clamp(drag.current.width + event.clientX - drag.current.x);
          preview(drag.current.latest);
        }
      }}
      onPointerUp={(event) => {
        event.currentTarget.releasePointerCapture(event.pointerId);
        finish();
      }}
      onPointerCancel={finish}
      onLostPointerCapture={finish}
      onKeyDown={(event) => {
        if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) {
          return;
        }
        event.preventDefault();
        const next =
          event.key === "Home"
            ? min
            : event.key === "End"
              ? max
              : width + (event.key === "ArrowLeft" ? -10 : 10);
        onResize(clamp(next));
      }}
    />
  );
}
