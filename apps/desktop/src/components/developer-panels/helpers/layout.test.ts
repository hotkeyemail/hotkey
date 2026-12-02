import { describe, expect, it } from "vitest";
import {
  anchoredRect,
  clampRect,
  footprint,
  GAP,
  HEADER_HEIGHT,
  intersects,
  layoutPanels,
  MARGIN,
  MIN_WIDTH,
  pushOut,
  resizeRect,
} from "./layout";
import { parseStoredPanels } from "./storage";

const viewport = { width: 1200, height: 800 };
const rect = (x: number, y: number, width = 300, height = 200) => ({ x, y, width, height });

describe("developer panel layout", () => {
  it("keeps a panel inside the window", () => {
    expect(clampRect(rect(-50, 900), viewport, false)).toEqual(rect(MARGIN, 800 - MARGIN - 200));
    expect(clampRect(rect(5000, 5000), viewport, true).y).toBe(800 - MARGIN - HEADER_HEIGHT);
  });

  it("anchors a collapsed panel to a bottom corner", () => {
    const size = { width: 400, height: 300 };
    expect(anchoredRect("bottom-left", size, viewport).x).toBe(MARGIN);
    expect(anchoredRect("bottom-right", size, viewport).x).toBe(1200 - MARGIN - 400);
  });

  it("treats a gap as overlap", () => {
    expect(intersects(rect(0, 0), rect(300 + GAP - 1, 0))).toBe(true);
    expect(intersects(rect(0, 0), rect(300 + GAP, 0))).toBe(false);
  });

  it("measures a collapsed panel by its header", () => {
    expect(footprint(rect(0, 0), true).height).toBe(HEADER_HEIGHT);
  });

  it("pushes a panel out of another along the shortest way", () => {
    const other = rect(500, 300);
    const placed = pushOut(rect(480, 310), [other], viewport);
    expect(intersects(placed, other)).toBe(false);
    expect(placed).toEqual(rect(480, 300 + 200 + GAP));
  });

  it("separates panels that start in the same place", () => {
    const narrow = { width: 700, height: 600 };
    const start = rect(MARGIN, 300);
    const layout = layoutPanels(
      [
        { id: "a", rect: start, collapsed: false },
        { id: "b", rect: start, collapsed: false },
      ],
      narrow,
    );
    expect(layout.a).toEqual(start);
    expect(layout.b && intersects(layout.b, start)).toBe(false);
  });

  it("resizes from the left edge while keeping the right edge fixed", () => {
    const origin = rect(500, 100, 400, 300);
    const resized = resizeRect(origin, -100, 0, { left: true }, viewport);
    expect(resized.width).toBe(500);
    expect(resized.x + resized.width).toBe(900);
  });

  it("never resizes below the minimum or past the window", () => {
    const origin = rect(100, 100, 400, 300);
    expect(resizeRect(origin, -900, 0, { right: true }, viewport).width).toBe(MIN_WIDTH);
    expect(resizeRect(origin, 9000, 0, { right: true }, viewport).width).toBe(1200 - MARGIN - 100);
  });
});

describe("stored developer panels", () => {
  it("reads valid panels and ignores bad data", () => {
    expect(parseStoredPanels(null)).toEqual({});
    expect(parseStoredPanels("not json")).toEqual({});
    expect(
      parseStoredPanels(
        JSON.stringify({
          ai: { rect: rect(1, 2), collapsed: false },
          performance: { rect: { x: "1" }, collapsed: true },
        }),
      ),
    ).toEqual({ ai: { rect: rect(1, 2), collapsed: false }, performance: { collapsed: true } });
  });
});
