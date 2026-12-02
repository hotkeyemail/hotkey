import { describe, expect, test } from "bun:test";
import { formatDuration, formatInstant, formatMinutes, formatRange, formatUptime } from "./format";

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

  test("minutes read like the day card", () => {
    expect(formatMinutes(20)).toBe("20m");
    expect(formatMinutes(60)).toBe("1h");
    expect(formatMinutes(1_420)).toBe("23h 40m");
  });

  test("a range names the day and both times in UTC", () => {
    expect(formatRange("2026-11-07T04:40:00Z", "2026-11-07T05:00:00Z")).toBe(
      "November 7 at 4:40 AM - 5:00 AM (UTC)",
    );
  });

  test("a range across UTC midnight names the end day", () => {
    expect(formatRange("2026-11-08T00:00:00Z", "2026-11-09T00:00:00Z")).toBe(
      "November 8 at 12:00 AM - November 9 at 12:00 AM (UTC)",
    );
  });
});
