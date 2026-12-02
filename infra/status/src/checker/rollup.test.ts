import { describe, expect, test } from "bun:test";
import { hourStart, summarize } from "./rollup";

describe("hourStart", () => {
  test("rounds down to the hour", () => {
    expect(hourStart(7_325)).toBe(7_200);
    expect(hourStart(7_200)).toBe(7_200);
  });
});

describe("summarize", () => {
  test("counts outcomes and takes nearest-rank percentiles of answered checks", () => {
    const samples = [
      ...[10, 20, 30, 40, 50, 60, 70, 80, 90, 100].map((latencyMs) => ({
        outcome: "up" as const,
        latencyMs,
      })),
      { outcome: "degraded" as const, latencyMs: 500 },
      { outcome: "down" as const, latencyMs: null },
    ];
    expect(summarize(samples)).toEqual({ up: 10, degraded: 1, down: 1, p50Ms: 60, p95Ms: 500 });
  });

  test("an hour with no answered check has no latency", () => {
    expect(summarize([{ outcome: "down", latencyMs: null }])).toEqual({
      up: 0,
      degraded: 0,
      down: 1,
      p50Ms: null,
      p95Ms: null,
    });
  });
});
