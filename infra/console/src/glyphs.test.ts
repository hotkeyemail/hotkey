import { expect, test } from "bun:test";
import { summarizeGlyphs } from "./glyphs.server";

test("Glyphs chart totals match the response outcomes", () => {
  const snapshot = summarizeGlyphs({
    bucket_seconds: 300,
    seconds_into_newest_bucket: 0,
    series: {
      fields: ["cache:hit", "outcome:hit", "outcome:miss"],
      rows: [
        [7, 4, 1],
        [6, 3, 2],
      ],
    },
    gauges: { cache_entries: 12 },
  });

  expect(snapshot?.requests).toBe(10);
  expect(snapshot?.iconsServed).toBe(7);
  expect(snapshot?.cacheEntries).toBe(12);
  expect(snapshot?.points.map(({ value }) => value)).toEqual([10]);
  expect(
    summarizeGlyphs({
      bucket_seconds: 300,
      seconds_into_newest_bucket: 0,
      series: { fields: ["outcome:hit"], rows: [[-1]] },
    }),
  ).toBeNull();
});
