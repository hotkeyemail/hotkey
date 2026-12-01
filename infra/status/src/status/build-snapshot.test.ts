import { describe, expect, test } from "bun:test";
import type { Monitor } from "../checker/types";
import { buildSnapshot, HISTORY_DAYS, type SnapshotInput } from "./build-snapshot";

const NOW = 8_640_000 + 12 * 3_600;
const DAY = 86_400;

const site: Monitor = {
  kind: "http",
  icon: "globe",
  id: "site",
  name: "Site",
  group: "G",
  url: "https://s.test",
};
const planned: Monitor = { ...site, id: "planned", name: "Planned", deployed: false };

function input(overrides: Partial<SnapshotInput> = {}): SnapshotInput {
  return {
    now: NOW,
    monitors: [site],
    rollups: [],
    states: [{ monitorId: "site", state: "up" }],
    incidents: [],
    lastCheckAt: NOW - 30,
    declarations: { reports: [], maintenance: [] },
    ...overrides,
  };
}

describe("buildSnapshot", () => {
  test("covers exactly ninety days ending today, oldest first", () => {
    const [monitor] = buildSnapshot(input()).monitors;
    expect(monitor?.days).toHaveLength(HISTORY_DAYS);
    expect(monitor?.days.at(-1)?.day).toBe(new Date(8_640_000 * 1000).toISOString().slice(0, 10));
    expect(monitor?.days[0]?.status).toBe("nodata");
  });

  test("sums hourly rollups into their day and computes uptime", () => {
    const today = 8_640_000;
    const snapshot = buildSnapshot(
      input({
        rollups: [
          {
            monitorId: "site",
            bucketStart: today,
            up: 58,
            degraded: 1,
            down: 1,
            p50Ms: 100,
            p95Ms: 100,
          },
          {
            monitorId: "site",
            bucketStart: today + 3_600,
            up: 60,
            degraded: 0,
            down: 0,
            p50Ms: 200,
          },
          {
            monitorId: "site",
            bucketStart: today - DAY,
            up: 60,
            degraded: 0,
            down: 0,
            p50Ms: 50,
            p95Ms: 50,
          },
        ],
      }),
    );
    const days = snapshot.monitors[0]?.days ?? [];
    const latest = days.at(-1);
    expect(latest).toMatchObject({ up: 118, degraded: 1, down: 1 });
    expect(latest?.uptimePercent).toBeCloseTo((119 / 120) * 100);
    expect(days.at(-2)).toMatchObject({ status: "up", uptimePercent: 100 });
    expect(snapshot.monitors[0]?.uptimePercent).toBeCloseTo((179 / 180) * 100);
  });

  test("latency windows average hourly percentiles weighted by answered checks", () => {
    const today = 8_640_000;
    const [monitor] = buildSnapshot(
      input({
        rollups: [
          {
            monitorId: "site",
            bucketStart: today,
            up: 30,
            degraded: 0,
            down: 0,
            p50Ms: 100,
            p95Ms: 200,
          },
          {
            monitorId: "site",
            bucketStart: today + 3_600,
            up: 90,
            degraded: 0,
            down: 0,
            p50Ms: 200,
            p95Ms: 400,
          },
          {
            monitorId: "site",
            bucketStart: today - 3 * DAY,
            up: 60,
            degraded: 0,
            down: 0,
            p50Ms: 400,
            p95Ms: 800,
          },
          {
            monitorId: "site",
            bucketStart: today + 7_200,
            up: 0,
            degraded: 0,
            down: 60,
            p50Ms: null,
            p95Ms: null,
          },
        ],
      }),
    ).monitors;
    expect(monitor?.latency).toEqual([
      { window: "24h", p50Ms: 175, p95Ms: 350 },
      { window: "7d", p50Ms: 250, p95Ms: 500 },
      { window: "30d", p50Ms: 250, p95Ms: 500 },
      { window: "90d", p50Ms: 250, p95Ms: 500 },
    ]);
  });

  test("a monitor without answered checks has no latency", () => {
    const [monitor] = buildSnapshot(input()).monitors;
    expect(monitor?.latency.every((entry) => entry.p50Ms === null && entry.p95Ms === null)).toBe(
      true,
    );
  });

  test("a day with a small share of failures is degraded and a large share is down", () => {
    const today = 8_640_000;
    const [monitor] = buildSnapshot(
      input({
        rollups: [
          {
            monitorId: "site",
            bucketStart: today,
            up: 1_439,
            degraded: 0,
            down: 1,
            p50Ms: 1,
            p95Ms: 1,
          },
          {
            monitorId: "site",
            bucketStart: today - DAY,
            up: 1_300,
            degraded: 0,
            down: 140,
            p50Ms: 1,
          },
        ],
      }),
    ).monitors;
    expect(monitor?.days.at(-1)?.status).toBe("degraded");
    expect(monitor?.days.at(-2)?.status).toBe("down");
  });

  test("ignores rollups older than the history window", () => {
    const [monitor] = buildSnapshot(
      input({
        rollups: [
          {
            monitorId: "site",
            bucketStart: 8_640_000 - 100 * DAY,
            up: 5,
            degraded: 0,
            down: 0,
            p50Ms: 1,
          },
        ],
      }),
    ).monitors;
    expect(monitor?.uptimePercent).toBeNull();
  });

  test("overall status follows the worst deployed monitor and skips planned ones", () => {
    const base = { monitors: [site, planned] };
    expect(buildSnapshot(input(base)).overall).toBe("operational");
    expect(
      buildSnapshot(input({ ...base, states: [{ monitorId: "site", state: "degraded" }] })).overall,
    ).toBe("degraded");
    expect(
      buildSnapshot(input({ ...base, states: [{ monitorId: "site", state: "down" }] })).overall,
    ).toBe("outage");
    expect(buildSnapshot(input({ ...base, states: [] })).overall).toBe("unknown");
    expect(buildSnapshot(input(base)).monitors[1]?.health).toBe("planned");
  });

  test("data is stale after five minutes without a completed check", () => {
    expect(buildSnapshot(input({ lastCheckAt: NOW - 300 })).stale).toBe(false);
    expect(buildSnapshot(input({ lastCheckAt: NOW - 301 })).stale).toBe(true);
    expect(buildSnapshot(input({ lastCheckAt: null }))).toMatchObject({
      stale: true,
      lastCheckAt: null,
    });
  });

  test("incidents and reports are serialized with ISO dates, newest update first", () => {
    const snapshot = buildSnapshot(
      input({
        incidents: [{ id: 7, monitorId: "site", openedAt: NOW - 600, closedAt: null }],
        declarations: {
          reports: [
            {
              id: "r1",
              title: "Slow",
              affected: ["site"],
              incidentId: 7,
              updates: [
                { at: "2026-12-01T10:00:00Z", stage: "investigating", message: "Looking" },
                { at: "2026-12-01T11:00:00Z", stage: "resolved", message: "Fixed" },
              ],
            },
          ],
          maintenance: [],
        },
      }),
    );
    expect(snapshot.incidents[0]).toEqual({
      id: 7,
      monitorId: "site",
      monitorName: "Site",
      openedAt: new Date((NOW - 600) * 1000).toISOString(),
      closedAt: null,
    });
    expect(snapshot.reports[0]).toMatchObject({ resolved: true, incidentId: 7 });
    expect(snapshot.reports[0]?.updates[0]?.stage).toBe("resolved");
  });
});
