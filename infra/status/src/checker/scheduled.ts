import { PartialRunError, runChecks } from "./run-checks";
import type { StatusStore } from "./store";
import type { RecordedChange } from "./transition";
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
    await dependencies.store.prune(Math.floor(dependencies.now() / 1000));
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
