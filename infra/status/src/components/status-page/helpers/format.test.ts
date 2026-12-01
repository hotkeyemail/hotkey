import { describe, expect, test } from "bun:test";
import { formatDuration, formatInstant, formatUptime } from "./format";

describe("format", () => {
  test("instants are shown in UTC", () => {
    expect(formatInstant("2026-12-01T23:30:00.000Z")).toContain("11:30 PM UTC");
  });

  test("uptime is truncated, never rounded up to 100", () => {
    expect(formatUptime(99.996)).toBe("99.99%");
    expect(formatUptime(100)).toBe("100.00%");
    expect(formatUptime(null)).toBe("No data");
  });

  test("durations read in minutes and hours", () => {
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T10:00:20Z")).toBe("1 min");
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T10:45:00Z")).toBe("45 min");
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T12:00:00Z")).toBe("2 h");
    expect(formatDuration("2026-12-01T10:00:00Z", "2026-12-01T11:05:00Z")).toBe("1 h 5 min");
  });
});
