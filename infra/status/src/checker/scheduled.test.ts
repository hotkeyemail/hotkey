import { describe, expect, test } from "bun:test";
import { readSnapshot } from "../status/read-rows";
import type { StatusSnapshot } from "../status/types";
import { CHECK_CRON, handleScheduled, PRUNE_CRON } from "./scheduled";
import { createTestDatabase } from "./sqlite-database.test-support";
import { createStore, type SqlDatabase, type SqlValue } from "./store";
import type { Monitor, Outcome, Probe } from "./types";
import type { ChangeNotifier } from "./webhook";

const START_SECONDS = 8_640_000;
const DAY_SECONDS = 86_400;

const site = monitor("site");
const other = monitor("other");
const planned: Monitor = { ...monitor("planned"), deployed: false };

function monitor(id: string): Monitor {
  return { kind: "http", icon: "globe", id, name: id, group: "G", url: `https://${id}.test` };
}

function scripted(outcomes: Record<string, Outcome[]>): Probe {
  const remaining = new Map(Object.entries(outcomes).map(([id, list]) => [id, [...list]]));
  return async ({ id }) => {
    const outcome = remaining.get(id)?.shift() ?? "up";
    return { outcome, latencyMs: outcome === "down" ? null : 100 };
  };
}

type WriteFailure = (sql: string, params: readonly SqlValue[]) => boolean;

function harness(monitors: readonly Monitor[], probe: Probe, notifier?: ChangeNotifier) {
  const migrated = createTestDatabase();
  let writeFails: WriteFailure = () => false;
  const database: SqlDatabase = {
    all: migrated.all,
    run: async (sql, params) => {
      if (writeFails(sql, params)) {
        throw new Error("storage unavailable");
      }
      return migrated.run(sql, params);
    },
  };
  const notified: string[] = [];
  let seconds = START_SECONDS;
  const dependencies = {
    monitors,
    probe,
    store: createStore(database),
    now: () => seconds * 1000,
    location: "test",
    notify: async (changes: Parameters<ChangeNotifier>[0]) => {
      notified.push(
        ...changes.map(
          ({ monitorId, from, to, incidentId }) => `${monitorId}:${from}>${to}#${incidentId}`,
        ),
      );
      await notifier?.(changes);
    },
  };
  return {
    database: migrated,
    notified,
    failWrites(failure: WriteFailure) {
      writeFails = failure;
    },
    restoreWrites() {
      writeFails = () => false;
    },
    advance(by: number) {
      seconds += by;
    },
    check: (location = "test") => handleScheduled(CHECK_CRON, { ...dependencies, location }),
    prune: () => handleScheduled(PRUNE_CRON, dependencies),
    snapshot: () =>
      readSnapshot(dependencies.store, monitors, { reports: [], maintenance: [] }, seconds),
  };
}

function isoAt(offset: number): string {
  return new Date((START_SECONDS + offset) * 1000).toISOString();
}

function healths(snapshot: StatusSnapshot): Record<string, string> {
  return Object.fromEntries(snapshot.monitors.map(({ id, health }) => [id, health]));
}

describe("the check schedule", () => {
  test("publishes recorded checks as history and freshness", async () => {
    const status = harness([site], scripted({}));
    await status.check();
    status.advance(60);
    await status.check("second");
    const snapshot = await status.snapshot();
    expect(snapshot).toMatchObject({
      overall: "operational",
      stale: false,
      lastCheckAt: isoAt(60),
      incidents: [],
    });
    expect(snapshot.monitors[0]?.days.at(-1)).toMatchObject({ up: 2, degraded: 0, down: 0 });
    expect(snapshot.monitors[0]?.latency[0]).toEqual({ window: "24h", p50Ms: 100, p95Ms: 100 });
  });

  test("probes at most eight monitors at once and still records all of them", async () => {
    const monitors = Array.from({ length: 19 }, (_, index) => monitor(`m${index}`));
    let active = 0;
    let peak = 0;
    const status = harness(monitors, async () => {
      active += 1;
      peak = Math.max(peak, active);
      await Promise.resolve();
      active -= 1;
      return { outcome: "up", latencyMs: 100 };
    });
    await status.check();
    expect(peak).toBe(8);
    expect(new Set(Object.values(healths(await status.snapshot())))).toEqual(new Set(["up"]));
  });

  test("never probes a monitor that is not deployed", async () => {
    const probed: string[] = [];
    const status = harness([site, planned], async ({ id }) => {
      probed.push(id);
      return { outcome: "up", latencyMs: 100 };
    });
    await status.check();
    expect(probed).toEqual(["site"]);
    const snapshot = await status.snapshot();
    expect(healths(snapshot)).toEqual({ site: "up", planned: "planned" });
    expect(snapshot.stale).toBe(false);
  });

  test("three failures open one incident and two successes close it", async () => {
    const status = harness(
      [site],
      scripted({ site: ["up", "down", "down", "down", "down", "up", "up"] }),
    );
    const incidentCounts: number[] = [];
    for (let run = 0; run < 7; run += 1) {
      await status.check();
      incidentCounts.push((await status.snapshot()).incidents.length);
      status.advance(60);
    }
    expect(incidentCounts).toEqual([0, 0, 0, 1, 1, 1, 1]);
    expect((await status.snapshot()).incidents).toEqual([
      {
        id: 1,
        monitorId: "site",
        monitorName: "site",
        openedAt: isoAt(180),
        closedAt: isoAt(360),
      },
    ]);
    expect(status.notified).toEqual([
      "site:up>degraded#null",
      "site:degraded>down#1",
      "site:down>up#1",
    ]);
  });
});

describe("when storage fails during a check", () => {
  test("a failed incident opening is retried by the next check", async () => {
    const status = harness([site], scripted({ site: ["down", "down", "down", "down"] }));
    await status.check();
    await status.check();
    status.failWrites((sql) => sql.startsWith("INSERT INTO incidents"));
    await expect(status.check()).rejects.toBeInstanceOf(AggregateError);
    expect(await status.snapshot()).toMatchObject({ overall: "degraded", incidents: [] });
    expect(status.notified).toEqual([]);
    status.restoreWrites();
    await status.check();
    const recovered = await status.snapshot();
    expect(recovered.overall).toBe("outage");
    expect(recovered.incidents).toHaveLength(1);
    expect(status.notified).toEqual(["site:degraded>down#1"]);
  });

  test("a failed incident closing is retried by the next check", async () => {
    const status = harness([site], scripted({ site: ["down", "down", "down", "up", "up", "up"] }));
    for (let run = 0; run < 4; run += 1) {
      await status.check();
    }
    status.failWrites((sql) => sql.startsWith("UPDATE incidents"));
    await expect(status.check()).rejects.toBeInstanceOf(AggregateError);
    const stuck = await status.snapshot();
    expect(stuck.overall).toBe("outage");
    expect(stuck.incidents[0]?.closedAt).toBeNull();
    status.restoreWrites();
    await status.check();
    const recovered = await status.snapshot();
    expect(recovered.overall).toBe("operational");
    expect(recovered.incidents[0]?.closedAt).toBe(isoAt(0));
    expect(status.notified).toEqual(["site:degraded>down#1", "site:down>up#1"]);
  });

  test("a partial run publishes and notifies what was recorded without refreshing the last check", async () => {
    const status = harness([other, site], scripted({ site: ["up", "down"] }));
    await status.check();
    status.advance(301);
    status.failWrites(
      (sql, params) => sql.startsWith("INSERT INTO results") && params[0] === "other",
    );
    await expect(status.check()).rejects.toBeInstanceOf(AggregateError);
    const snapshot = await status.snapshot();
    expect(healths(snapshot)).toEqual({ other: "up", site: "degraded" });
    expect(snapshot).toMatchObject({ lastCheckAt: isoAt(0), stale: true });
    expect(status.notified).toEqual(["site:up>degraded#null"]);
  });

  test("a failed completion write still notifies the recorded changes", async () => {
    const status = harness([site], scripted({ site: ["up", "down"] }));
    await status.check();
    status.advance(60);
    status.failWrites((sql) => sql.startsWith("INSERT INTO cron_runs"));
    await expect(status.check()).rejects.toBeInstanceOf(AggregateError);
    expect(await status.snapshot()).toMatchObject({
      overall: "degraded",
      lastCheckAt: isoAt(0),
    });
    expect(status.notified).toEqual(["site:up>degraded#null"]);
  });
});

test("a notification failure leaves the check recorded and complete", async () => {
  const status = harness([site], scripted({ site: ["up", "down"] }), async () => {
    throw new Error("webhook down");
  });
  await status.check();
  status.advance(60);
  await status.check();
  expect(status.notified).toEqual(["site:up>degraded#null"]);
  expect(await status.snapshot()).toMatchObject({
    overall: "degraded",
    lastCheckAt: isoAt(60),
  });
});

describe("the prune schedule", () => {
  test("removes history past its retention without running a check", async () => {
    const status = harness([site], scripted({}));
    await status.check();
    status.advance(7 * DAY_SECONDS);
    await status.check();
    status.advance(1);
    await status.prune();
    const results = await status.database.all("SELECT checked_at FROM results", []);
    expect(results).toEqual([{ checked_at: START_SECONDS + 7 * DAY_SECONDS }]);
    expect(await status.database.all("SELECT bucket_start FROM rollups", [])).toHaveLength(2);
    status.advance(83 * DAY_SECONDS);
    await status.prune();
    expect(await status.database.all("SELECT bucket_start FROM rollups", [])).toEqual([
      { bucket_start: START_SECONDS + 7 * DAY_SECONDS },
    ]);
    expect((await status.snapshot()).lastCheckAt).toBe(isoAt(7 * DAY_SECONDS));
    expect(
      await status.database.all("SELECT completed_at FROM cron_runs WHERE kind = 'prune'", []),
    ).toEqual([{ completed_at: START_SECONDS + 90 * DAY_SECONDS + 1 }]);
  });

  test("a failed prune is not recorded as complete", async () => {
    const status = harness([site], scripted({}));
    status.failWrites((sql) => sql.startsWith("DELETE FROM rollups"));
    await expect(status.prune()).rejects.toThrow("storage unavailable");
    expect(await status.database.all("SELECT kind FROM cron_runs", [])).toEqual([]);
  });
});
