import { type ReactNode, useRef } from "react";
import type { Edges } from "./helpers/layout";
import { HEADER_HEIGHT } from "./helpers/layout";
import { useDeveloperPanels } from "./hooks/use-developer-panels";
import { usePanelGesture } from "./hooks/use-panel-gesture";

const HANDLES: readonly (readonly [string, Edges])[] = [
  ["left", { left: true }],
  ["right", { right: true }],
  ["bottom", { bottom: true }],
  ["bottom-left", { left: true, bottom: true }],
  ["bottom-right", { right: true, bottom: true }],
];

const BASE_LAYER = 40;
export function DeveloperPanel({
  id,
  label,
  title,
  className,
  children,
}: {
  id: string;
  label: string;
  title: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  const panels = useDeveloperPanels();
  const element = useRef<HTMLElement>(null);
  const gesture = usePanelGesture(id, element);
  const rect = panels.rects[id];
  if (!rect) {
    return null;
  }
  const collapsed = panels.isCollapsed(id);
  return (
    <section
      ref={element}
      aria-label={label}
      className={`performance-monitor developer-panel ${className ?? ""}`}
      data-collapsed={collapsed}
      data-gesture={panels.gestureId === id}
      style={{
        left: rect.x,
        top: rect.y,
        width: rect.width,
        height: collapsed ? HEADER_HEIGHT : rect.height,
        zIndex: BASE_LAYER + panels.stackIndex(id),
      }}
      onPointerDownCapture={() => panels.raise(id)}
    >
      <header className="developer-panel-header" {...gesture.move}>
        <span className="developer-panel-title">{title}</span>
        <button
          type="button"
          className="developer-panel-toggle"
          aria-expanded={!collapsed}
          aria-label={collapsed ? `Expand ${label}` : `Collapse ${label}`}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={() => panels.toggleCollapsed(id)}
        />
      </header>
      {!collapsed && (
        <>
          <div className="performance-monitor-body developer-panel-body">{children}</div>
          {HANDLES.map(([name, edges]) => (
            <div
              key={name}
              className="developer-panel-handle"
              data-edge={name}
              aria-hidden="true"
              {...gesture.resize(edges)}
            />
          ))}
        </>
      )}
    </section>
  );
}
