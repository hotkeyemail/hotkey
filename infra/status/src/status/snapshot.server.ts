import { env } from "cloudflare:workers";
import { createD1Database } from "../checker/d1-database";
import { monitors } from "../checker/monitors.config";
import { declarations } from "./declarations.config";
import { readIncident, readSnapshot } from "./read-rows";
import type { IncidentDetail, StatusSnapshot } from "./types";

export const SNAPSHOT_TTL_SECONDS = 30;

const CACHE_KEY = "https://status.invalid/snapshot";

function database() {
  return createD1Database((env as { DB: D1Database }).DB);
}

export async function loadSnapshot(): Promise<StatusSnapshot> {
  const cache = (caches as unknown as { default: Cache }).default;
  const cached = await cache.match(CACHE_KEY);
  if (cached !== undefined) {
    return (await cached.json()) as StatusSnapshot;
  }
  const snapshot = await readSnapshot(
    database(),
    monitors,
    declarations,
    Math.floor(Date.now() / 1000),
  );
  await cache.put(
    CACHE_KEY,
    Response.json(snapshot, { headers: { "Cache-Control": `max-age=${SNAPSHOT_TTL_SECONDS}` } }),
  );
  return snapshot;
}

export function loadIncident(id: number): Promise<IncidentDetail | null> {
  return readIncident(database(), monitors, declarations, id, Math.floor(Date.now() / 1000));
}
