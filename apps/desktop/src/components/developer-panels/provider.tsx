import { type ReactNode, useMemo, useState } from "react";
import { DeveloperPanelsContext, type DeveloperPanelsContextValue } from "./context";
import { anchoredRect, footprint, layoutPanels, type Rect } from "./helpers/layout";
import { PANEL_SPECS, type PanelId } from "./helpers/specs";
import { loadStoredPanels, type StoredPanels, saveStoredPanels } from "./helpers/storage";
import { useViewportSize } from "./hooks/use-viewport-size";
export function DeveloperPanelLayer({
  ids,
  children,
}: {
  ids: readonly PanelId[];
  children: ReactNode;
}) {
  const viewport = useViewportSize();
  const [stored, setStored] = useState<StoredPanels>(loadStoredPanels);
  const [stack, setStack] = useState<readonly string[]>([]);
  const [gestureId, setGestureId] = useState<string | null>(null);

  const isCollapsed = (id: string) => stored[id]?.collapsed ?? true;
  const rects = useMemo(
    () =>
      layoutPanels(
        ids.map((id) => ({
          id,
          rect:
            stored[id]?.rect ??
            anchoredRect(PANEL_SPECS[id].anchor, PANEL_SPECS[id].size, viewport),
          collapsed: stored[id]?.collapsed ?? true,
        })),
        viewport,
      ),
    [ids, stored, viewport],
  );

  const keep = (next: StoredPanels) => {
    setStored(next);
    saveStoredPanels(next);
  };

  const value: DeveloperPanelsContextValue = {
    viewport,
    rects,
    isCollapsed,
    stackIndex: (id) => stack.indexOf(id) + 1,
    gestureId,
    obstaclesFor: (id) =>
      Object.entries(rects)
        .filter(([other]) => other !== id)
        .map(([other, rect]): Rect => footprint(rect, isCollapsed(other))),
    raise: (id) => setStack((current) => [...current.filter((other) => other !== id), id]),
    toggleCollapsed: (id) =>
      keep({ ...stored, [id]: { ...stored[id], collapsed: !isCollapsed(id) } }),
    beginGesture: setGestureId,
    commit: (id, rect) => {
      setGestureId(null);
      keep({ ...stored, [id]: { collapsed: isCollapsed(id), rect } });
    },
  };

  return <DeveloperPanelsContext value={value}>{children}</DeveloperPanelsContext>;
}
