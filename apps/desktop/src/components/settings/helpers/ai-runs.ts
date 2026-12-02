import type { AiRun, AiRunFailure } from "../../../lib/tauri/generated/bindings";

export type Tone = "muted" | "success" | "danger";

const NO_ACTION_LABEL = "none";

const FAILURE_LABELS: Record<AiRunFailure, string> = {
  unavailable: "Model unavailable",
  budgetExceeded: "Over time budget",
  emptyInput: "No text to read",
  refused: "Model refused",
  transport: "Request failed",
  protocol: "Unexpected reply format",
  invalidOutput: "Reply did not match the schema",
  rejected: "Reply failed verification",
};

const SLOW_MS = 3_000;

export function describeAiRunOutcome(run: AiRun): string {
  return run.outcome.kind === "succeeded"
    ? run.outcome.label || "Answered"
    : FAILURE_LABELS[run.outcome.failure];
}

export function aiRunTone(run: AiRun): Tone {
  if (run.outcome.kind === "failed") {
    return "danger";
  }
  return run.outcome.label === NO_ACTION_LABEL ? "muted" : "success";
}

export function latencyTone(durationMs: number): Tone {
  return durationMs >= SLOW_MS ? "danger" : "muted";
}

export function describeAiRunInput(run: AiRun): string {
  return run.truncated
    ? `${run.sentChars} of ${run.inputChars} chars sent`
    : `${run.inputChars} chars`;
}

export interface AiRunStats {
  total: number;
  failed: number;
  noAction: number;
  actions: number;
  medianMs: number;
  slowestMs: number;
}

export function measureAiRuns(runs: readonly AiRun[]): AiRunStats {
  const durations = runs.map((run) => run.durationMs).sort((a, b) => a - b);
  const tones = runs.map(aiRunTone);
  const count = (tone: Tone) => tones.filter((candidate) => candidate === tone).length;
  return {
    total: runs.length,
    failed: count("danger"),
    noAction: count("muted"),
    actions: count("success"),
    medianMs: durations[Math.floor(durations.length / 2)] ?? 0,
    slowestMs: durations.at(-1) ?? 0,
  };
}
