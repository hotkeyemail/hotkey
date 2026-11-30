import process from "node:process";

export interface Sample {
  labels: Readonly<Record<string, string>>;
  value: number;
}

export interface RangeWindow {
  start: number;
  end: number;
  step: number;
}

export interface Series {
  labels: Readonly<Record<string, string>>;
  points: readonly { time: number; value: number }[];
}

export interface MetricsStore {
  instant(query: string, time: number): Promise<readonly Sample[]>;
  range(query: string, window: RangeWindow): Promise<readonly Series[]>;
}

export class MetricsStoreError extends Error {}

const maxSeries = 200;
const maxPoints = 2000;

export function metricsOrigin(): string {
  return process.env.CONSOLE_METRICS_URL ?? "http://127.0.0.1:8428";
}

export function createVictoriaMetricsStore(
  origin: string,
  fetcher: typeof fetch = fetch,
): MetricsStore {
  async function request(path: string, parameters: Record<string, string>): Promise<unknown> {
    const url = new URL(path, origin);
    for (const [key, value] of Object.entries(parameters)) {
      url.searchParams.set(key, value);
    }
    let response: Response;
    try {
      response = await fetcher(url, {
        signal: AbortSignal.timeout(3000),
        redirect: "error",
        cache: "no-store",
      });
    } catch {
      throw new MetricsStoreError("The metrics store is unreachable");
    }
    if (!response.ok) {
      throw new MetricsStoreError("The metrics store rejected the query");
    }
    try {
      return await response.json();
    } catch {
      throw new MetricsStoreError("The metrics store sent an unreadable response");
    }
  }

  return {
    async instant(query, time) {
      const result = readResult(
        await request("/api/v1/query", { query, time: String(time) }),
        "vector",
      );
      return result.flatMap((entry) => {
        const value = readNumber(entry.value?.[1]);
        const labels = readLabels(entry.metric);
        return value === null || labels === null ? [] : [{ labels, value }];
      });
    },
    async range(query, { start, end, step }) {
      const result = readResult(
        await request("/api/v1/query_range", {
          query,
          start: String(start),
          end: String(end),
          step: String(step),
        }),
        "matrix",
      );
      return result.flatMap((entry) => {
        const labels = readLabels(entry.metric);
        if (labels === null || !Array.isArray(entry.values) || entry.values.length > maxPoints) {
          return [];
        }
        const points = entry.values.flatMap((pair: unknown) => {
          const [time, raw] = Array.isArray(pair) ? pair : [];
          const value = readNumber(raw);
          return typeof time === "number" && value !== null ? [{ time, value }] : [];
        });
        return [{ labels, points }];
      });
    },
  };
}

interface ResultEntry {
  metric?: unknown;
  value?: unknown[];
  values?: unknown;
}

function readResult(payload: unknown, resultType: "vector" | "matrix"): ResultEntry[] {
  const body = payload as { status?: unknown; data?: { resultType?: unknown; result?: unknown } };
  if (
    body?.status !== "success" ||
    body.data?.resultType !== resultType ||
    !Array.isArray(body.data.result) ||
    body.data.result.length > maxSeries
  ) {
    throw new MetricsStoreError("The metrics store sent an unexpected response");
  }
  return body.data.result as ResultEntry[];
}

function readNumber(raw: unknown): number | null {
  const value = typeof raw === "string" ? Number(raw) : raw;
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function readLabels(raw: unknown): Record<string, string> | null {
  if (typeof raw !== "object" || raw === null) {
    return null;
  }
  const labels: Record<string, string> = {};
  for (const [key, value] of Object.entries(raw)) {
    if (typeof value !== "string") {
      return null;
    }
    labels[key] = value;
  }
  return labels;
}

export function defaultMetricsStore(): MetricsStore {
  return createVictoriaMetricsStore(metricsOrigin());
}
