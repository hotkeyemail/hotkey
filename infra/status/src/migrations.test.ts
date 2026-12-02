import { Database } from "bun:sqlite";
import { describe, expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";

const migrationsDirectory = new URL("../migrations/", import.meta.url);

function migratedDatabase(): Database {
  const database = new Database(":memory:");
  for (const file of readdirSync(migrationsDirectory).sort()) {
    database.exec(readFileSync(new URL(file, migrationsDirectory), "utf8"));
  }
  return database;
}

describe("migrations", () => {
  test("apply in order to an empty database", () => {
    const database = migratedDatabase();
    const tables = database
      .query("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
      .all()
      .map((row) => (row as { name: string }).name);
    expect(tables).toEqual([
      "cron_runs",
      "incidents",
      "monitor_state",
      "results",
      "rollups",
      "webhook_deliveries",
    ]);
  });

  test("results reject an unknown outcome", () => {
    const database = migratedDatabase();
    expect(() =>
      database.exec(
        "INSERT INTO results (monitor_id, location, checked_at, outcome) VALUES ('m', 'l', 0, 'broken')",
      ),
    ).toThrow();
  });

  test("rollups keep one row per monitor, location and bucket", () => {
    const database = migratedDatabase();
    const insert = "INSERT INTO rollups VALUES ('m', 'l', 0, 1, 0, 0, 10, 10)";
    database.exec(insert);
    expect(() => database.exec(insert)).toThrow();
  });
});
