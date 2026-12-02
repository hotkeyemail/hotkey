import type { AiRun, AiRunFailure } from "../../../lib/tauri/generated/bindings";

export type Tone = "muted" | "info" | "warning" | "success" | "accent" | "danger";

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

const LABEL_TONES: Record<string, Tone> = {
  none: "muted",
  open_link: "info",
  remind_to_reply: "warning",
  forward: "success",
  copy_code: "accent",
};

const SLOW_MS = 3_000;
const STEADY_MS = 1_000;

export function describeAiRunOutcome(run: AiRun): string {
  return run.outcome.kind === "succeeded"
    ? run.outcome.label || "Answered"
    : FAILURE_LABELS[run.outcome.failure];
}

export function aiRunTone(run: AiRun): Tone {
  return run.outcome.kind === "succeeded" ? (LABEL_TONES[run.outcome.label] ?? "muted") : "danger";
}

export function latencyTone(durationMs: number): Tone {
  if (durationMs >= SLOW_MS) {
    return "danger";
  }
  return durationMs >= STEADY_MS ? "warning" : "success";
}

export function describeAiRunInput(run: AiRun): string {
  return run.truncated
    ? `${run.sentChars} of ${run.inputChars} chars sent`
    : `${run.inputChars} chars`;
}

export interface AiRunStats {
  total: number;
  failed: number;
  medianMs: number;
  slowestMs: number;
}

export function measureAiRuns(runs: readonly AiRun[]): AiRunStats {
  const durations = runs.map((run) => run.durationMs).sort((a, b) => a - b);
  return {
    total: runs.length,
    failed: runs.filter((run) => run.outcome.kind === "failed").length,
    medianMs: durations[Math.floor(durations.length / 2)] ?? 0,
    slowestMs: durations.at(-1) ?? 0,
  };
}
