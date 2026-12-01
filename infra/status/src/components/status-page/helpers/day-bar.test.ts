import { describe, expect, test } from "bun:test";
import type { DaySummary } from "../../../status/types";
import { daySegments } from "./day-bar";

function day(up: number, degraded: number, down: number): DaySummary {
  return {
    day: "2026-12-01",
    up,
    degraded,
    down,
    status: "up",
    uptimePercent: null,
    medianMs: null,
  };
}

describe("daySegments", () => {
  test("a day without checks is a single no-data segment", () => {
    expect(daySegments(day(0, 0, 0))).toEqual([{ kind: "nodata", percent: 100 }]);
  });

  test("segments stack outages first and sum to one hundred", () => {
    const segments = daySegments(day(90, 5, 5));
    expect(segments.map((segment) => segment.kind)).toEqual(["down", "degraded", "up"]);
    expect(segments.reduce((sum, segment) => sum + segment.percent, 0)).toBeCloseTo(100);
  });

  test("a clean day is one up segment", () => {
    expect(daySegments(day(10, 0, 0))).toEqual([{ kind: "up", percent: 100 }]);
  });
});
