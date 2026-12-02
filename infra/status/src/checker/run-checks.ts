import { hourStart } from "./rollup";
import type { StatusStore } from "./store";
import { nextState, type StateChange } from "./transition";
import type { Clock, Monitor, Probe } from "./types";

export const PROBE_CONCURRENCY = 8;

export interface RunChecksOptions {
  monitors: readonly Monitor[];
  probe: Probe;
  store: StatusStore;
  now: Clock;
  location: string;
}

export interface RecordedChange extends StateChange {
  monitorId: string;
  incidentId: number | null;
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
    await options.store.markCompleted("check", Math.floor(options.now() / 1000));
  } catch (error) {
    throw new PartialRunError([error], changes);
  }
  return changes;
}

async function checkMonitor(
  options: RunChecksOptions,
  monitor: Monitor,
): Promise<RecordedChange | null> {
  const { store, location } = options;
  const result = await options.probe(monitor);
  const checkedAt = Math.floor(options.now() / 1000);
  await store.recordCheck({
    monitorId: monitor.id,
    location,
    checkedAt,
    outcome: result.outcome,
    latencyMs: result.latencyMs,
  });
  await store.refreshRollup(monitor.id, location, hourStart(checkedAt));
  const previous = await store.readState(monitor.id);
  const transition = nextState(previous, result.outcome, checkedAt);
  const incidentId = await applyIncidentChange(store, monitor.id, transition.change, checkedAt);
  await store.writeState(monitor.id, transition.state);
  return transition.change === null
    ? null
    : { ...transition.change, monitorId: monitor.id, incidentId };
}

async function applyIncidentChange(
  store: StatusStore,
  monitorId: string,
  change: StateChange | null,
  at: number,
): Promise<number | null> {
  if (change?.opensIncident) {
    return store.openIncident(monitorId, at);
  }
  if (change?.closesIncident) {
    return store.closeIncident(monitorId, at);
  }
  return null;
}
