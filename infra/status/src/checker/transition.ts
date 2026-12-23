import type { Outcome } from "./types";

export const FAILURES_TO_GO_DOWN = 3;
export const SUCCESSES_TO_RECOVER = 2;

export interface MonitorState {
  state: Outcome;
  consecutiveFailures: number;
  consecutiveSuccesses: number;
  changedAt: number;
  lastCheckedAt: number;
}

export interface StateChange {
  from: Outcome;
  to: Outcome;
  at: number;
  opensIncident: boolean;
  closesIncident: boolean;
}

export interface RecordedChange extends StateChange {
  monitorId: string;
  incidentId: number | null;
}

export interface Transition {
  state: MonitorState;
  change: StateChange | null;
}

export function nextState(previous: MonitorState | null, outcome: Outcome, at: number): Transition {
  const failed = outcome === "down";
  const consecutiveFailures = failed ? (previous?.consecutiveFailures ?? 0) + 1 : 0;
  const consecutiveSuccesses = failed ? 0 : (previous?.consecutiveSuccesses ?? 0) + 1;
  const state = resolveState(
    previous?.state ?? null,
    outcome,
    consecutiveFailures,
    consecutiveSuccesses,
  );
  const changed = previous !== null && previous.state !== state;
  return {
    state: {
      state,
      consecutiveFailures,
      consecutiveSuccesses,
      changedAt: changed || previous === null ? at : previous.changedAt,
      lastCheckedAt: at,
    },
    change: changed
      ? {
          from: previous.state,
          to: state,
          at,
          opensIncident: state === "down",
          closesIncident: previous.state === "down",
        }
      : null,
  };
}

function resolveState(
  previous: Outcome | null,
  outcome: Outcome,
  failures: number,
  successes: number,
): Outcome {
  if (outcome === "down") {
    return failures >= FAILURES_TO_GO_DOWN || previous === "down" ? "down" : "degraded";
  }
  if (previous === "down" && successes < SUCCESSES_TO_RECOVER) {
    return "down";
  }
  return outcome;
}
