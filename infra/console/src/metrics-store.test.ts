import { expect, test } from "bun:test";
import { createVictoriaMetricsStore, MetricsStoreError } from "./metrics-store.server";

function storeAnswering(body: unknown, status = 200) {
  const requests: URL[] = [];
  const fetcher = (async (input: URL | string) => {
    requests.push(new URL(String(input)));
    return new Response(JSON.stringify(body), { status });
  }) as unknown as typeof fetch;
  return { store: createVictoriaMetricsStore("http://metrics.test:8428", fetcher), requests };
}

test("instant queries return finite samples and drop NaN results", async () => {
  const { store, requests } = storeAnswering({
    status: "success",
    data: {
      resultType: "vector",
      result: [
        { metric: { outcome: "hit" }, value: [1, "7.5"] },
        { metric: {}, value: [1, "NaN"] },
      ],
    },
  });

  expect(await store.instant("sum(x)", 100)).toEqual([{ labels: { outcome: "hit" }, value: 7.5 }]);
  expect(requests[0].pathname).toBe("/api/v1/query");
  expect(requests[0].searchParams.get("query")).toBe("sum(x)");
  expect(requests[0].searchParams.get("time")).toBe("100");
});

test("range queries return points per series", async () => {
  const { store, requests } = storeAnswering({
    status: "success",
    data: {
      resultType: "matrix",
      result: [
        {
          metric: {},
          values: [
            [1, "2"],
            [2, "oops"],
            [3, "4"],
          ],
        },
      ],
    },
  });

  expect(await store.range("sum(x)", { start: 0, end: 3, step: 1 })).toEqual([
    {
      labels: {},
      points: [
        { time: 1, value: 2 },
        { time: 3, value: 4 },
      ],
    },
  ]);
  expect(requests[0].searchParams.get("step")).toBe("1");
});

test("unexpected, failing and unreachable stores raise one error type", async () => {
  const wrongType = storeAnswering({
    status: "success",
    data: { resultType: "matrix", result: [] },
  });
  const failed = storeAnswering({ status: "error" }, 500);
  const unreachable = createVictoriaMetricsStore("http://metrics.test:8428", (async () => {
    throw new TypeError("connect");
  }) as unknown as typeof fetch);

  await expect(wrongType.store.instant("x", 1)).rejects.toBeInstanceOf(MetricsStoreError);
  await expect(failed.store.instant("x", 1)).rejects.toBeInstanceOf(MetricsStoreError);
  await expect(unreachable.instant("x", 1)).rejects.toBeInstanceOf(MetricsStoreError);
});
