import type { AiRun, AiRunFailure } from "../../../lib/tauri/generated/bindings";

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

export function describeAiRunOutcome(run: AiRun): string {
  return run.outcome.kind === "succeeded"
    ? run.outcome.label || "Answered"
    : FAILURE_LABELS[run.outcome.failure];
}

export function describeAiRunInput(run: AiRun): string {
  return run.truncated
    ? `${run.sentChars} of ${run.inputChars} characters sent`
    : `${run.inputChars} characters`;
}

export function summarizeAiRuns(runs: readonly AiRun[]): string {
  if (runs.length === 0) {
    return "No requests yet.";
  }
  const failed = runs.filter((run) => run.outcome.kind === "failed").length;
  const slowest = Math.max(...runs.map((run) => run.durationMs));
  return `${runs.length} recent requests, ${failed} failed, slowest ${slowest} ms`;
}
