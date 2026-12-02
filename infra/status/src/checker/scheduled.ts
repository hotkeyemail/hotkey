import { PartialRunError, type RecordedChange, runChecks } from "./run-checks";
import type { StatusStore } from "./store";
import type { Clock, Monitor, Probe } from "./types";
import type { ChangeNotifier } from "./webhook";

export const CHECK_CRON = "* * * * *";
export const PRUNE_CRON = "0 3 * * *";

export interface ScheduledDependencies {
  monitors: readonly Monitor[];
  probe: Probe;
  store: StatusStore;
  now: Clock;
  location: string;
  notify?: ChangeNotifier;
}

export async function handleScheduled(
  cron: string,
  dependencies: ScheduledDependencies,
): Promise<void> {
  if (cron === PRUNE_CRON) {
    const at = Math.floor(dependencies.now() / 1000);
    await dependencies.store.prune(at);
    await dependencies.store.markCompleted("prune", at);
    return;
  }
  let changes: RecordedChange[];
  try {
    changes = await runChecks(dependencies);
  } catch (error) {
    if (error instanceof PartialRunError) {
      await dependencies.notify?.(error.changes).catch(() => undefined);
    }
    throw error;
  }
  await dependencies.notify?.(changes).catch(() => undefined);
}
