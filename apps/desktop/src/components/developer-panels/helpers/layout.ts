export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Size {
  width: number;
  height: number;
}

export type Anchor = "bottom-left" | "bottom-right";

export interface Edges {
  left?: boolean;
  right?: boolean;
  bottom?: boolean;
}

export interface PanelEntry {
  id: string;
  rect: Rect;
  collapsed: boolean;
}

export const MARGIN = 12;
export const GAP = 8;
export const HEADER_HEIGHT = 34;
export const MIN_WIDTH = 280;
export const MIN_HEIGHT = 140;

function between(value: number, low: number, high: number): number {
  return Math.min(Math.max(value, low), Math.max(low, high));
}

export function footprint(rect: Rect, collapsed: boolean): Rect {
  return collapsed ? { ...rect, height: HEADER_HEIGHT } : rect;
}

export function intersects(a: Rect, b: Rect): boolean {
  return (
    a.x < b.x + b.width + GAP &&
    b.x < a.x + a.width + GAP &&
    a.y < b.y + b.height + GAP &&
    b.y < a.y + a.height + GAP
  );
}

export function clampRect(rect: Rect, viewport: Size, collapsed: boolean): Rect {
  const width = between(rect.width, MIN_WIDTH, viewport.width - 2 * MARGIN);
  const height = between(rect.height, MIN_HEIGHT, viewport.height - 2 * MARGIN);
  const shown = collapsed ? HEADER_HEIGHT : height;
  return {
    width,
    height,
    x: between(rect.x, MARGIN, viewport.width - MARGIN - width),
    y: between(rect.y, MARGIN, viewport.height - MARGIN - shown),
  };
}

export function anchoredRect(anchor: Anchor, size: Size, viewport: Size): Rect {
  const x = anchor === "bottom-left" ? MARGIN : viewport.width - MARGIN - size.width;
  return { x, y: viewport.height - MARGIN - HEADER_HEIGHT, ...size };
}

function distance(from: Rect, to: { x: number; y: number }): number {
  return Math.abs(from.x - to.x) + Math.abs(from.y - to.y);
}

function fits(rect: Rect, viewport: Size): boolean {
  return (
    rect.x >= MARGIN &&
    rect.y >= MARGIN &&
    rect.x + rect.width <= viewport.width - MARGIN &&
    rect.y + rect.height <= viewport.height - MARGIN
  );
}

export function pushOut(rect: Rect, obstacles: readonly Rect[], viewport: Size): Rect {
  let placed = rect;
  for (let pass = 0; pass < obstacles.length * 2; pass += 1) {
    const hit = obstacles.find((obstacle) => intersects(placed, obstacle));
    if (!hit) {
      return placed;
    }
    const current = placed;
    const options = [
      { ...current, x: hit.x - current.width - GAP },
      { ...current, x: hit.x + hit.width + GAP },
      { ...current, y: hit.y - current.height - GAP },
      { ...current, y: hit.y + hit.height + GAP },
    ].sort((a, b) => distance(current, a) - distance(current, b));
    placed = options.find((option) => fits(option, viewport)) ?? options[0] ?? current;
  }
  return placed;
}

export function resizeRect(
  origin: Rect,
  dx: number,
  dy: number,
  edges: Edges,
  viewport: Size,
): Rect {
  const right = origin.x + origin.width;
  const maxWidth = viewport.width - 2 * MARGIN;
  let width = origin.width;
  let x = origin.x;
  if (edges.right) {
    width = between(origin.width + dx, MIN_WIDTH, Math.min(maxWidth, viewport.width - MARGIN - x));
  }
  if (edges.left) {
    width = between(origin.width - dx, MIN_WIDTH, Math.min(maxWidth, right - MARGIN));
    x = right - width;
  }
  const height = edges.bottom
    ? between(
        origin.height + dy,
        MIN_HEIGHT,
        Math.min(viewport.height - 2 * MARGIN, viewport.height - MARGIN - origin.y),
      )
    : origin.height;
  return { x, y: origin.y, width, height };
}

export function layoutPanels(entries: readonly PanelEntry[], viewport: Size): Record<string, Rect> {
  const placed: Rect[] = [];
  const layout: Record<string, Rect> = {};
  for (const entry of entries) {
    const clamped = clampRect(entry.rect, viewport, entry.collapsed);
    const moved = pushOut(footprint(clamped, entry.collapsed), placed, viewport);
    const rect = clampRect({ ...clamped, x: moved.x, y: moved.y }, viewport, entry.collapsed);
    layout[entry.id] = rect;
    placed.push(footprint(rect, entry.collapsed));
  }
  return layout;
}
