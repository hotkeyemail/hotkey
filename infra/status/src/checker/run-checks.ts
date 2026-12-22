import type { StatusStore } from "./store";
import type { RecordedChange } from "./transition";
import type { Clock, Monitor, Probe } from "./types";

export const PROBE_CONCURRENCY = 8;

export interface RunChecksOptions {
  monitors: readonly Monitor[];
  probe: Probe;
  store: StatusStore;
  now: Clock;
  location: string;
}

export class PartialRunError extends AggregateError {
  constructor(
    errors: unknown[],
    readonly changes: RecordedChange[],
  ) {
    super(errors, "Some monitors could not be recorded");
  }
}

export async function runChecks(options: RunChecksOptions): Promise<RecordedChange[]> {
  const deployed = options.monitors.filter((monitor) => monitor.deployed !== false);
  const changes: RecordedChange[] = [];
  const failures: unknown[] = [];
  for (let start = 0; start < deployed.length; start += PROBE_CONCURRENCY) {
    const batch = deployed.slice(start, start + PROBE_CONCURRENCY);
    const settled = await Promise.allSettled(
      batch.map((monitor) => checkMonitor(options, monitor)),
    );
    for (const result of settled) {
      if (result.status === "rejected") {
        failures.push(result.reason);
      } else if (result.value !== null) {
        changes.push(result.value);
      }
    }
  }
  if (failures.length > 0) {
    throw new PartialRunError(failures, changes);
  }
  try {
    await options.store.completeCheck(Math.floor(options.now() / 1000));
  } catch (error) {
    throw new PartialRunError([error], changes);
  }
  return changes;
}

async function checkMonitor(
  { probe, store, now, location }: RunChecksOptions,
  monitor: Monitor,
): Promise<RecordedChange | null> {
  const result = await probe(monitor);
  return store.recordCheck({
    monitorId: monitor.id,
    location,
    checkedAt: Math.floor(now() / 1000),
    result,
  });
}
