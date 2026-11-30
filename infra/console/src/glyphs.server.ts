import { type GlyphsRange, glyphsRanges } from "./glyphs-ranges";
import type { MetricsStore, Sample } from "./metrics-store.server";

export type GlyphsState = "reporting" | "silent" | "never";

const reportingWithinSeconds = 180;

const outcomes = [
  ["hit", "Icons served"],
  ["miss", "No icon found"],
  ["invalid", "Invalid request"],
  ["blocked_client", "Blocked client"],
  ["rate_limited", "Rate limited"],
  ["upstream_failure", "Upstream failure"],
] as const;

export interface GlyphsPresence {
  state: GlyphsState;
  silentSeconds: number | null;
}

export interface GlyphsReport extends GlyphsPresence {
  range: GlyphsRange;
  requests: number;
  iconsServed: number;
  cacheHitRatio: number | null;
  latencyP50Seconds: number | null;
  latencyP95Seconds: number | null;
  cacheEntries: number | null;
  outcomes: readonly { label: string; value: number }[];
  cache: readonly { label: string; value: number }[];
  points: readonly { label: string; value: number }[];
}

export async function readGlyphsPresence(
  store: MetricsStore,
  now: number = Date.now(),
): Promise<GlyphsPresence> {
  const seconds = Math.floor(now / 1000);
  const [last] = await store.instant("max(tlast_over_time(glyphs.cache.entries[30d]))", seconds);
  if (!last) {
    return { state: "never", silentSeconds: null };
  }
  const silentSeconds = Math.max(0, seconds - last.value);
  return {
    state: silentSeconds <= reportingWithinSeconds ? "reporting" : "silent",
    silentSeconds,
  };
}

export async function readGlyphsReport(
  store: MetricsStore,
  range: GlyphsRange,
  now: number = Date.now(),
): Promise<GlyphsReport> {
  const { seconds, step } = glyphsRanges[range];
  const time = Math.floor(now / 1000);
  const end = Math.floor(time / step) * step;
  const window = `${seconds}s`;
  const [presence, byOutcome, byCache, p50, p95, entries, series] = await Promise.all([
    readGlyphsPresence(store, now),
    store.instant(`sum(increase(glyphs.requests[${window}])) by (outcome)`, time),
    store.instant(`sum(increase(glyphs.cache.lookups[${window}])) by (cache)`, time),
    store.instant(latencyQuery(0.5, window), time),
    store.instant(latencyQuery(0.95, window), time),
    store.instant("sum(last_over_time(glyphs.cache.entries[1h]))", time),
    store.range(`sum(increase(glyphs.requests[${step}s]))`, {
      start: end - seconds + step,
      end,
      step,
    }),
  ]);

  const outcomeRows = outcomes.map(([key, label]) => ({
    label,
    value: roundedTotal(byOutcome, "outcome", key),
  }));
  const cacheRows = [
    ["hit", "Fresh hits"],
    ["stale", "Stale hits"],
    ["miss", "Misses"],
  ].map(([key, label]) => ({ label, value: roundedTotal(byCache, "cache", key) }));
  const lookups = cacheRows.reduce((total, row) => total + row.value, 0);

  return {
    ...presence,
    range,
    requests: outcomeRows.reduce((total, row) => total + row.value, 0),
    iconsServed: outcomeRows[0].value,
    cacheHitRatio: lookups > 0 ? cacheRows[0].value / lookups : null,
    latencyP50Seconds: p50[0]?.value ?? null,
    latencyP95Seconds: p95[0]?.value ?? null,
    cacheEntries: entries[0] ? Math.round(entries[0].value) : null,
    outcomes: outcomeRows,
    cache: cacheRows,
    points: (series[0]?.points ?? []).map(({ time: pointTime, value }) => ({
      label: bucketLabel(pointTime, range),
      value: Math.max(0, Math.round(value)),
    })),
  };
}

function latencyQuery(quantile: number, window: string): string {
  return `histogram_quantile(${quantile}, sum(increase(glyphs.request.duration_bucket[${window}])) by (le))`;
}

function roundedTotal(samples: readonly Sample[], label: string, key: string): number {
  const sample = samples.find(({ labels }) => labels[label] === key);
  return sample ? Math.max(0, Math.round(sample.value)) : 0;
}

const bucketFormats: Record<GlyphsRange, Intl.DateTimeFormatOptions> = {
  "1h": { hour: "2-digit", minute: "2-digit" },
  "24h": { hour: "2-digit", minute: "2-digit" },
  "7d": { weekday: "short", hour: "2-digit" },
  "30d": { day: "2-digit", month: "short" },
};

function bucketLabel(seconds: number, range: GlyphsRange): string {
  return new Intl.DateTimeFormat("en-GB", {
    ...bucketFormats[range],
    timeZone: "UTC",
  }).format(new Date(seconds * 1000));
}
