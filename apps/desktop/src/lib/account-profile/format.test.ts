import { describe, expect, it } from "bun:test";
import { describeAgo, describeCount } from "./format";

const now = Date.UTC(2026, 10, 23, 12);
const ago = (milliseconds: number) => describeAgo(String(now - milliseconds), now);
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

describe("describeAgo", () => {
  it("uses the largest sensible unit", () => {
    expect(ago(10_000)).toBe("just now");
    expect(ago(5 * MINUTE)).toBe("5 minutes ago");
    expect(ago(3 * 60 * MINUTE)).toBe("3 hours ago");
    expect(ago(2 * DAY)).toBe("2 days ago");
    expect(ago(8 * 30 * DAY)).toBe("8 months ago");
    expect(ago(400 * DAY)).toBe("last year");
    expect(ago(800 * DAY)).toBe("2 years ago");
  });

  it("calls an unreadable or future time just now", () => {
    expect(describeAgo("soon", now)).toBe("just now");
    expect(describeAgo(String(now + DAY), now)).toBe("just now");
  });
});

describe("describeCount", () => {
  it("adds so far only while the history is incomplete", () => {
    expect(describeCount(8000, true)).toBe((8000).toLocaleString());
    expect(describeCount(8000, false)).toBe(`${(8000).toLocaleString()} so far`);
  });
});
