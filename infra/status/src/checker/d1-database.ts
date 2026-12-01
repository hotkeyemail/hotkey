import type { SqlDatabase } from "./store";

export function createD1Database(database: D1Database): SqlDatabase {
  return {
    async all<Row>(sql: string, params: readonly (string | number | null)[]) {
      const result = await database
        .prepare(sql)
        .bind(...params)
        .all<Row>();
      return result.results;
    },
    async run(sql, params) {
      const result = await database
        .prepare(sql)
        .bind(...params)
        .run();
      return { lastRowId: result.meta.last_row_id };
    },
  };
}
