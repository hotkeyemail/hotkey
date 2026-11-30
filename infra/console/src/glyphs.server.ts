import process from "node:process";

const outcomes = [
  ["hit", "Icons served"],
  ["miss", "No icon found"],
  ["invalid", "Invalid request"],
  ["blocked_client", "Blocked client"],
  ["rate_limited", "Rate limited"],
  ["upstream_failure", "Upstream failure"],
] as const;

export async function readGlyphsMetrics() {
  const { CONSOLE_GLYPHS_OPS_URL: origin, CONSOLE_GLYPHS_OPS_TOKEN: token } = process.env;
  if (!origin || !token) {
    return null;
  }

  try {
    const url = new URL("/metrics?window=86400", origin);
    const loopback = ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname);
    if (url.protocol !== "https:" && !(loopback && url.protocol === "http:")) {
      return null;
    }
    const response = await fetch(url, {
      headers: { Authorization: `Bearer ${token}` },
      redirect: "error",
      signal: AbortSignal.timeout(1500),
      cache: "no-store",
    });
    if (!response.ok) {
      return null;
    }
    return summarizeGlyphs(await response.json());
  } catch {
    return null;
  }
}

export function summarizeGlyphs(payload: unknown) {
  const snapshot = payload as {
    bucket_seconds?: unknown;
    seconds_into_newest_bucket?: unknown;
    series?: { fields?: unknown; rows?: unknown };
    gauges?: { cache_entries?: unknown };
  } | null;
  const fields = snapshot?.series?.fields;
  const rows = snapshot?.series?.rows;
  const bucket = snapshot?.bucket_seconds;
  const offset = snapshot?.seconds_into_newest_bucket;
  if (
    !Array.isArray(fields) ||
    !Array.isArray(rows) ||
    rows.length > 1500 ||
    !fields.includes("outcome:hit") ||
    typeof bucket !== "number" ||
    !Number.isFinite(bucket) ||
    bucket <= 0 ||
    typeof offset !== "number" ||
    !Number.isFinite(offset) ||
    !rows.every(
      (row) =>
        Array.isArray(row) &&
        row.length === fields.length &&
        row.every((value) => typeof value === "number" && Number.isFinite(value) && value >= 0),
    )
  ) {
    return null;
  }

  const outcomeIndexes = outcomes.map(([key]) => fields.indexOf(`outcome:${key}`));
  const outcomesByLabel = outcomes.map(([, label], index) => ({
    label,
    value: rows.reduce((total, row) => total + (row[outcomeIndexes[index]] ?? 0), 0),
  }));
  const requests = outcomesByLabel.reduce((total, outcome) => total + outcome.value, 0);
  const bucketsPerHour = Math.max(1, Math.round(3600 / bucket));
  const newestStart = Date.now() - offset * 1000;
  const points = [];
  for (let end = rows.length; end > 0; end -= bucketsPerHour) {
    const start = Math.max(0, end - bucketsPerHour);
    const value = rows
      .slice(start, end)
      .reduce(
        (total, row) => total + outcomeIndexes.reduce((sum, index) => sum + (row[index] ?? 0), 0),
        0,
      );
    const timestamp = new Date(newestStart - (rows.length - 1 - start) * bucket * 1000);
    points.unshift({
      label: timestamp.toLocaleTimeString("en-GB", {
        hour: "2-digit",
        minute: "2-digit",
        timeZone: "UTC",
      }),
      value,
    });
  }

  const cacheEntries = snapshot?.gauges?.cache_entries;
  return {
    requests,
    iconsServed: outcomesByLabel[0].value,
    cacheEntries:
      typeof cacheEntries === "number" && Number.isFinite(cacheEntries) ? cacheEntries : null,
    points,
    outcomes: outcomesByLabel,
  };
}

export type GlyphsMetrics = NonNullable<ReturnType<typeof summarizeGlyphs>>;
