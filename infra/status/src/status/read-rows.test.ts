import { describe, expect, test } from "bun:test";
import { createTestDatabase } from "../checker/sqlite-database.test-support";
import { createStore } from "../checker/store";
import type { Monitor } from "../checker/types";
import { readIncident, readSnapshot } from "./read-rows";

const monitors: Monitor[] = [
  { kind: "http", icon: "globe", id: "site", name: "Site", group: "G", url: "https://s.test" },
];
const NOW = 8_640_000 + 3_600;
const empty = { reports: [], maintenance: [] };

describe("readSnapshot", () => {
  test("merges locations per hour and reads state, incidents and the last check", async () => {
    const database = createTestDatabase();
    await database.run(
      "INSERT INTO rollups VALUES ('site', 'a', ?, 30, 0, 0, 100, 150)",
      [8_640_000],
    );
    await database.run(
      "INSERT INTO rollups VALUES ('site', 'b', ?, 30, 0, 2, 300, 350)",
      [8_640_000],
    );
    await database.run("INSERT INTO monitor_state VALUES ('site', 'degraded', 1, 0, 1, 1)", []);
    await database.run("INSERT INTO incidents (monitor_id, opened_at) VALUES ('site', 5)", []);
    await database.run("INSERT INTO cron_runs VALUES ('check', ?)", [NOW - 10]);
    const snapshot = await readSnapshot(createStore(database), monitors, empty, NOW);
    expect(snapshot.monitors[0]?.health).toBe("degraded");
    expect(snapshot.monitors[0]?.days.at(-1)).toMatchObject({ up: 60, down: 2 });
    expect(snapshot.monitors[0]?.latency[0]).toEqual({ window: "24h", p50Ms: 200, p95Ms: 250 });
    expect(snapshot.incidents).toHaveLength(1);
    expect(snapshot.stale).toBe(false);
  });

  test("an open incident survives more recent closed incidents beyond the history limit", async () => {
    const database = createTestDatabase();
    await database.run("INSERT INTO incidents (monitor_id, opened_at) VALUES ('site', 1)", []);
    for (let index = 0; index < 25; index += 1) {
      await database.run(
        "INSERT INTO incidents (monitor_id, opened_at, closed_at) VALUES ('site', ?, ?)",
        [100 + index, 110 + index],
      );
    }
    const snapshot = await readSnapshot(createStore(database), monitors, empty, NOW);
    expect(snapshot.incidents.some((incident) => incident.closedAt === null)).toBe(true);
    expect(snapshot.incidents).toHaveLength(21);
    expect(snapshot.incidents.some(({ id }) => id === 2)).toBe(false);
    const detail = await readIncident(createStore(database), monitors, empty, 2, NOW);
    expect(detail?.incident.id).toBe(2);
  });

  test("an empty database yields an unknown, stale snapshot", async () => {
    const snapshot = await readSnapshot(createStore(createTestDatabase()), monitors, empty, NOW);
    expect(snapshot).toMatchObject({
      overall: "unknown",
      lastCheckAt: null,
      stale: true,
      incidents: [],
    });
  });
});

describe("readIncident", () => {
  test("returns the incident with the reports that name it", async () => {
    const database = createTestDatabase();
    await database.run(
      "INSERT INTO incidents (monitor_id, opened_at, closed_at) VALUES ('site', 100, 400)",
      [],
    );
    const declarations = {
      reports: [
        {
          id: "r",
          title: "T",
          affected: ["site"],
          incidentId: 1,
          updates: [{ at: "2026-12-01T10:00:00Z", stage: "resolved" as const, message: "m" }],
        },
      ],
      maintenance: [],
    };
    const detail = await readIncident(createStore(database), monitors, declarations, 1, NOW);
    expect(detail?.incident).toMatchObject({ id: 1, monitorName: "Site" });
    expect(detail?.generatedAt).toBe(new Date(NOW * 1000).toISOString());
    expect(detail?.reports.map((report) => report.id)).toEqual(["r"]);
  });

  test("an unknown id is not found", async () => {
    expect(
      await readIncident(createStore(createTestDatabase()), monitors, empty, 99, NOW),
    ).toBeNull();
  });
});
