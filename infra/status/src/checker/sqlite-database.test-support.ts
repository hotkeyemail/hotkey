import { Database } from "bun:sqlite";
import { readdirSync, readFileSync } from "node:fs";
import type { SqlDatabase } from "./store";

const migrationsDirectory = new URL("../../migrations/", import.meta.url);

export function createTestDatabase(): SqlDatabase {
  const database = new Database(":memory:");
  for (const file of readdirSync(migrationsDirectory).sort()) {
    database.exec(readFileSync(new URL(file, migrationsDirectory), "utf8"));
  }
  return {
    async all<Row>(sql: string, params: readonly (string | number | null)[]) {
      return database.query(sql).all(...params) as Row[];
    },
    async run(sql, params) {
      const result = database.query(sql).run(...params);
      return { lastRowId: Number(result.lastInsertRowid) };
    },
  };
}
