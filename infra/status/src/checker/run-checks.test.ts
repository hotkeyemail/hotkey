import { describe, expect, test } from "bun:test";
import { runChecks } from "./run-checks";
import { CHECK_CRON, handleScheduled, PRUNE_CRON } from "./scheduled";
import { createTestDatabase } from "./sqlite-database.test-support";
import { createStore, type SqlDatabase } from "./store";
import type { Monitor, Outcome, Probe } from "./types";

const START_SECONDS = 8_640_000;

const site: Monitor = {
  kind: "http",
  id: "site",
  name: "Site",
  group: "G",
  url: "https://site.test",
};
const other: Monitor = {
  kind: "http",
  id: "other",
  name: "Other",
  group: "G",
  url: "https://other.test",
};
const planned: Monitor = { ...other, id: "planned", deployed: false };

function scripted(outcomes: Record<string, Outcome[]>): Probe {
  const cursors = new Map<string, number>();
  return async (monitor) => {
    const index = cursors.get(monitor.id) ?? 0;
    cursors.set(monitor.id, index + 1);
    const outcome = outcomes[monitor.id]?.[index] ?? "up";
    return { outcome, latencyMs: outcome === "down" ? null : 100 };
  };
}

function harness(
  monitors: readonly Monitor[],
  probe: Probe,
  database: SqlDatabase = createTestDatabase(),
) {
  let clock = START_SECONDS * 1000;
  const now = () => clock;
  const store = createStore(database);
  return {
    database,
    store,
    run: async () => {
      const changes = await runChecks({ monitors, probe, store, now, location: "test" });
      clock += 60_000;
      return changes;
    },
    now,
  };
}

describe("runChecks", () => {
  test("records each result, its hourly rollup and the monitor state", async () => {
    const { run, database } = harness([site], scripted({}));
    await run();
    await run();
    const rollups = await database.all("SELECT up, degraded, down, p50_ms FROM rollups", []);
    expect(rollups).toEqual([{ up: 2, degraded: 0, down: 0, p50_ms: 100 }]);
    const states = await database.all("SELECT state, last_checked_at FROM monitor_state", []);
    expect(states).toEqual([{ state: "up", last_checked_at: START_SECONDS + 60 }]);
  });

  test("opens one incident after three failures and closes it after two successes", async () => {
    const { run, database } = harness(
      [site],
      scripted({ site: ["up", "down", "down", "down", "down", "up", "up"] }),
    );
    const changes = [];
    for (let index = 0; index < 7; index += 1) {
      changes.push(...(await run()));
    }
    expect(changes.map((change) => [change.from, change.to])).toEqual([
      ["up", "degraded"],
      ["degraded", "down"],
      ["down", "up"],
    ]);
    expect(changes[1]?.incidentId).toBe(1);
    expect(changes[2]?.incidentId).toBe(1);
    const incidents = await database.all(
      "SELECT monitor_id, opened_at, closed_at FROM incidents",
      [],
    );
    expect(incidents).toEqual([
      { monitor_id: "site", opened_at: START_SECONDS + 180, closed_at: START_SECONDS + 360 },
    ]);
  });

  test("a failed incident write leaves the state unchanged so the transition retries", async () => {
    const database = createTestDatabase();
    let failIncidents = true;
    const flaky: SqlDatabase = {
      all: (sql, params) => database.all(sql, params),
      run: (sql, params) =>
        failIncidents && sql.startsWith("INSERT INTO incidents")
          ? Promise.reject(new Error("write failed"))
          : database.run(sql, params),
    };
    const { run } = harness([site], scripted({ site: ["down", "down", "down", "down"] }), flaky);
    await run();
    await run();
    await expect(run()).rejects.toThrow();
    const stuck = await database.all<{ state: string }>("SELECT state FROM monitor_state", []);
    expect(stuck).toEqual([{ state: "degraded" }]);
    failIncidents = false;
    const changes = await run();
    expect(changes.map((change) => change.to)).toEqual(["down"]);
    const incidents = await database.all("SELECT id FROM incidents", []);
    expect(incidents).toHaveLength(1);
  });

  test("skips monitors that are not deployed", async () => {
    const { run, database } = harness([site, planned], scripted({}));
    await run();
    const rows = await database.all<{ monitor_id: string }>("SELECT monitor_id FROM results", []);
    expect(rows.map((row) => row.monitor_id)).toEqual(["site"]);
  });

  test("marks the run complete only when every monitor was recorded", async () => {
    const database = createTestDatabase();
    const failing: SqlDatabase = {
      all: database.all,
      run: (sql, params) =>
        sql.startsWith("INSERT INTO results") && params[0] === "other"
          ? Promise.reject(new Error("storage unavailable"))
          : database.run(sql, params),
    };
    const { run } = harness([site, other], scripted({}), failing);
    await expect(run()).rejects.toBeInstanceOf(AggregateError);
    expect(await database.all("SELECT kind FROM cron_runs", [])).toEqual([]);
    const rows = await database.all<{ monitor_id: string }>("SELECT monitor_id FROM results", []);
    expect(rows.map((row) => row.monitor_id)).toEqual(["site"]);
  });

  test("a successful run records its completion time", async () => {
    const { run, database } = harness([site], scripted({}));
    await run();
    expect(await database.all("SELECT kind, completed_at FROM cron_runs", [])).toEqual([
      { kind: "check", completed_at: START_SECONDS },
    ]);
  });
});

describe("handleScheduled notifications", () => {
  test("passes state changes to the notifier and survives its failure", async () => {
    const { store, now } = harness([site], scripted({}));
    const seen: string[] = [];
    const dependencies = {
      monitors: [site],
      probe: scripted({ site: ["up", "down"] }),
      store,
      now,
      location: "test",
      notify: async (changes: readonly { to: string }[]) => {
        seen.push(...changes.map((change) => change.to));
        throw new Error("webhook down");
      },
    };
    await handleScheduled(CHECK_CRON, dependencies);
    await handleScheduled(CHECK_CRON, dependencies);
    expect(seen).toEqual(["degraded"]);
  });
});

describe("handleScheduled with a failing monitor", () => {
  test("still notifies the changes of the monitors that were recorded", async () => {
    const database = createTestDatabase();
    let failOther = false;
    const flaky: SqlDatabase = {
      all: (sql, params) => database.all(sql, params),
      run: (sql, params) =>
        failOther && sql.startsWith("INSERT INTO results") && params[0] === "other"
          ? Promise.reject(new Error("storage unavailable"))
          : database.run(sql, params),
    };
    const { store, now } = harness([site, other], scripted({}), flaky);
    const seen: string[] = [];
    const dependencies = {
      monitors: [site, other],
      probe: scripted({ site: ["up", "down"] }),
      store,
      now,
      location: "test",
      notify: async (changes: readonly { monitorId: string; to: string }[]) => {
        seen.push(...changes.map((change) => `${change.monitorId}:${change.to}`));
      },
    };
    await handleScheduled(CHECK_CRON, dependencies);
    failOther = true;
    await expect(handleScheduled(CHECK_CRON, dependencies)).rejects.toBeInstanceOf(AggregateError);
    expect(seen).toEqual(["site:degraded"]);
  });
});

describe("handleScheduled when the completion write fails", () => {
  test("still notifies the recorded changes", async () => {
    const database = createTestDatabase();
    let failCompletion = false;
    const flaky: SqlDatabase = {
      all: (sql, params) => database.all(sql, params),
      run: (sql, params) =>
        failCompletion && sql.startsWith("INSERT INTO cron_runs")
          ? Promise.reject(new Error("storage unavailable"))
          : database.run(sql, params),
    };
    const { store, now } = harness([site], scripted({}), flaky);
    const seen: string[] = [];
    const dependencies = {
      monitors: [site],
      probe: scripted({ site: ["up", "down"] }),
      store,
      now,
      location: "test",
      notify: async (changes: readonly { to: string }[]) => {
        seen.push(...changes.map((change) => change.to));
      },
    };
    await handleScheduled(CHECK_CRON, dependencies);
    failCompletion = true;
    await expect(handleScheduled(CHECK_CRON, dependencies)).rejects.toBeInstanceOf(AggregateError);
    expect(seen).toEqual(["degraded"]);
  });
});

describe("handleScheduled", () => {
  test("the check cron runs checks and the prune cron prunes old data", async () => {
    const { store, database, now } = harness([site], scripted({}));
    const dependencies = { monitors: [site], probe: scripted({}), store, now, location: "test" };
    await handleScheduled(CHECK_CRON, dependencies);
    await database.run(
      "INSERT INTO results (monitor_id, location, checked_at, outcome) VALUES ('site', 'test', 1, 'up')",
      [],
    );
    await database.run("INSERT INTO rollups VALUES ('site', 'test', 0, 1, 0, 0, 1, 1)", []);
    await handleScheduled(PRUNE_CRON, dependencies);
    const results = await database.all<{ checked_at: number }>(
      "SELECT checked_at FROM results",
      [],
    );
    expect(results.map((row) => row.checked_at)).toEqual([START_SECONDS]);
    expect(await database.all("SELECT bucket_start FROM rollups", [])).toEqual([
      { bucket_start: START_SECONDS },
    ]);
    const kinds = await database.all<{ kind: string }>(
      "SELECT kind FROM cron_runs ORDER BY kind",
      [],
    );
    expect(kinds.map((row) => row.kind)).toEqual(["check", "prune"]);
  });
});
