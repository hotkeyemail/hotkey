import { describe, expect, test } from "bun:test";
import { formatLatency } from "./latency";

describe("formatLatency", () => {
  test("shows milliseconds or a dash when nothing answered", () => {
    expect(formatLatency(182)).toBe("182 ms");
    expect(formatLatency(null)).toBe("–");
  });
});
