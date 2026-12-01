import { describe, expect, test } from "bun:test";
import type { IncidentSnapshot } from "../../../status/types";
import { dayEvents } from "./day-events";

function incident(openedAt: string, closedAt: string | null, monitorId = "site"): IncidentSnapshot {
  return { id: 1, monitorId, monitorName: "Site", openedAt, closedAt };
}

const generatedAt = "2026-12-01T12:00:00Z";

describe("dayEvents", () => {
  test("lists an incident inside the day", () => {
    const events = dayEvents(
      "2026-11-07",
      "site",
      [incident("2026-11-07T04:40:00Z", "2026-11-07T05:00:00Z")],
      generatedAt,
    );
    expect(events).toEqual([
      { from: "2026-11-07T04:40:00.000Z", to: "2026-11-07T05:00:00.000Z", minutes: 20 },
    ]);
  });

  test("clips an incident that spans midnight to each day", () => {
    const spanning = [incident("2026-11-07T23:00:00Z", "2026-11-08T01:00:00Z")];
    expect(dayEvents("2026-11-07", "site", spanning, generatedAt)[0]?.minutes).toBe(60);
    expect(dayEvents("2026-11-08", "site", spanning, generatedAt)[0]?.minutes).toBe(60);
    expect(dayEvents("2026-11-09", "site", spanning, generatedAt)).toEqual([]);
  });

  test("an open incident runs until the snapshot time", () => {
    const events = dayEvents(
      "2026-12-01",
      "site",
      [incident("2026-12-01T10:00:00Z", null)],
      generatedAt,
    );
    expect(events[0]).toMatchObject({ to: "2026-12-01T12:00:00.000Z", minutes: 120 });
  });

  test("ignores other monitors", () => {
    const other = [incident("2026-11-07T04:40:00Z", "2026-11-07T05:00:00Z", "other")];
    expect(dayEvents("2026-11-07", "site", other, generatedAt)).toEqual([]);
  });
});
