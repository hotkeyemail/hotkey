import { expect, test } from "bun:test";
import { readGlyphsPresence, readGlyphsReport } from "./glyphs.server";
import { glyphsRanges, parseGlyphsRange } from "./glyphs-ranges";
import type { MetricsStore, RangeWindow, Sample } from "./metrics-store.server";

const now = Date.UTC(2026, 11, 1, 12, 7, 30);

function fakeStore(answers: {
  instant: (query: string) => readonly Sample[];
  range?: readonly { time: number; value: number }[];
}): MetricsStore & { windows: RangeWindow[] } {
  const windows: RangeWindow[] = [];
  return {
    windows,
    instant: async (query) => answers.instant(query),
    range: async (_query, window) => {
      windows.push(window);
      return [{ labels: {}, points: answers.range ?? [] }];
    },
  };
}

test("presence tells a reporting, a silent and a never-seen service apart", async () => {
  const seconds = now / 1000;
  const reporting = fakeStore({ instant: () => [{ labels: {}, value: seconds - 90 }] });
  const silent = fakeStore({ instant: () => [{ labels: {}, value: seconds - 3600 }] });
  const never = fakeStore({ instant: () => [] });

  expect(await readGlyphsPresence(reporting, now)).toEqual({
    state: "reporting",
    silentSeconds: 90,
  });
  expect(await readGlyphsPresence(silent, now)).toEqual({ state: "silent", silentSeconds: 3600 });
  expect(await readGlyphsPresence(never, now)).toEqual({ state: "never", silentSeconds: null });
});

test("a report rounds counters, derives ratios and labels buckets in UTC", async () => {
  const seconds = now / 1000;
  const store = fakeStore({
    instant: (query) => {
      if (query.includes("tlast_over_time")) {
        return [{ labels: {}, value: seconds - 30 }];
      }
      if (query.includes("glyphs.requests")) {
        return [
          { labels: { outcome: "hit" }, value: 6.6 },
          { labels: { outcome: "miss" }, value: 2.4 },
          { labels: { outcome: "rate_limited" }, value: 1 },
        ];
      }
      if (query.includes("glyphs.cache.lookups")) {
        return [
          { labels: { cache: "hit" }, value: 3 },
          { labels: { cache: "miss" }, value: 1 },
        ];
      }
      if (query.includes("histogram_quantile(0.5")) {
        return [{ labels: {}, value: 0.0075 }];
      }
      if (query.includes("histogram_quantile(0.95")) {
        return [{ labels: {}, value: 0.9 }];
      }
      return [{ labels: {}, value: 41.2 }];
    },
    range: [
      { time: Date.UTC(2026, 11, 1, 10) / 1000, value: 4.4 },
      { time: Date.UTC(2026, 11, 1, 11) / 1000, value: -0.2 },
    ],
  });

  const report = await readGlyphsReport(store, "24h", now);

  expect(report.state).toBe("reporting");
  expect(report.requests).toBe(10);
  expect(report.iconsServed).toBe(7);
  expect(report.cacheHitRatio).toBe(0.75);
  expect(report.latencyP50Seconds).toBe(0.0075);
  expect(report.latencyP95Seconds).toBe(0.9);
  expect(report.cacheEntries).toBe(41);
  expect(report.outcomes.map(({ value }) => value)).toEqual([7, 2, 0, 0, 1, 0]);
  expect(report.points).toEqual([
    { label: "10:00", value: 4 },
    { label: "11:00", value: 0 },
  ]);
  const { seconds: span, step } = glyphsRanges["24h"];
  expect(store.windows).toEqual([
    {
      start: Date.UTC(2026, 11, 1, 12) / 1000 - span + step,
      end: Date.UTC(2026, 11, 1, 12) / 1000,
      step,
    },
  ]);
});

test("a report with no lookups has no cache ratio and no latency", async () => {
  const store = fakeStore({ instant: () => [] });

  const report = await readGlyphsReport(store, "1h", now);

  expect(report.state).toBe("never");
  expect(report.requests).toBe(0);
  expect(report.cacheHitRatio).toBeNull();
  expect(report.latencyP95Seconds).toBeNull();
  expect(report.cacheEntries).toBeNull();
  expect(report.points).toEqual([]);
});

test("an unknown range falls back to 24 hours", () => {
  expect(parseGlyphsRange("7d")).toBe("7d");
  expect(parseGlyphsRange("90d")).toBe("24h");
  expect(parseGlyphsRange("toString")).toBe("24h");
  expect(parseGlyphsRange(undefined)).toBe("24h");
});
