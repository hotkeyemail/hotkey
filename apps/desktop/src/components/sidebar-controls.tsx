import { Button } from "@hotkey/ui";
import { SideBarIcon, SidebarUnfoldIcon } from "@hotkey/ui/icons";
import { useRef } from "react";
import { useShortcuts } from "./shortcuts/provider";

export const MIN_SIDEBAR_WIDTH = 164;
export const DEFAULT_SIDEBAR_WIDTH = 202;
export function clampSidebarWidth(width: number) {
  return Math.max(MIN_SIDEBAR_WIDTH, Math.min(width, 360, window.innerWidth - 680));
}

export function SidebarToggle({ hidden, onToggle }: { hidden: boolean; onToggle: () => void }) {
  const shortcut = useShortcuts().label("toggleSidebar");
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      className="sidebar-toggle"
      aria-label={hidden ? "Show sidebar" : "Hide sidebar"}
      aria-expanded={!hidden}
      aria-controls="main-sidebar"
      onClick={onToggle}
      title={`${hidden ? "Show sidebar" : "Hide sidebar"} · ${shortcut}`}
    >
      {hidden ? <SidebarUnfoldIcon /> : <SideBarIcon />}
    </Button>
  );
}

export function SidebarResizeHandle({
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
      aria-label="Resize sidebar"
      aria-orientation="vertical"
      aria-controls="main-sidebar"
      aria-valuemin={MIN_SIDEBAR_WIDTH}
      aria-valuemax={clampSidebarWidth(360)}
      aria-valuenow={Math.round(width)}
      onDoubleClick={() => onResize(clampSidebarWidth(DEFAULT_SIDEBAR_WIDTH))}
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
          onResize(clampSidebarWidth(drag.current.width + event.clientX - drag.current.x));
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
            ? MIN_SIDEBAR_WIDTH
            : event.key === "End"
              ? 360
              : width + (event.key === "ArrowLeft" ? -10 : 10);
        onResize(clampSidebarWidth(next));
      }}
    />
  );
}
