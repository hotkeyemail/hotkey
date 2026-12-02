import { describe, expect, it } from "vitest";
import type { AiRun } from "../../../lib/tauri/generated/bindings";
import {
  aiRunTone,
  describeAiRunInput,
  describeAiRunOutcome,
  latencyTone,
  measureAiRuns,
} from "./ai-runs";

const run = (overrides: Partial<AiRun> = {}): AiRun => ({
  sequence: 0,
  task: "mail.intent",
  taskVersion: 1,
  startedAtSecs: 1_700_000_000,
  durationMs: 400,
  inputChars: 100,
  sentChars: 100,
  truncated: false,
  outcome: { kind: "succeeded", label: "open_link" },
  detail: null,
  ...overrides,
});

describe("ai runs", () => {
  it("names the model's answer or the failure", () => {
    expect(describeAiRunOutcome(run())).toBe("open_link");
    expect(describeAiRunOutcome(run({ outcome: { kind: "failed", failure: "rejected" } }))).toBe(
      "Reply failed verification",
    );
  });

  it("colors an answer by its label and any failure as danger", () => {
    expect(aiRunTone(run())).toBe("info");
    expect(aiRunTone(run({ outcome: { kind: "succeeded", label: "none" } }))).toBe("muted");
    expect(aiRunTone(run({ outcome: { kind: "succeeded", label: "unheard_of" } }))).toBe("muted");
    expect(aiRunTone(run({ outcome: { kind: "failed", failure: "transport" } }))).toBe("danger");
  });

  it("grades latency", () => {
    expect([latencyTone(200), latencyTone(1_500), latencyTone(4_000)]).toEqual([
      "success",
      "warning",
      "danger",
    ]);
  });

  it("says when the input was cut", () => {
    expect(describeAiRunInput(run())).toBe("100 chars");
    expect(describeAiRunInput(run({ truncated: true, sentChars: 60 }))).toBe(
      "60 of 100 chars sent",
    );
  });

  it("measures the recent requests", () => {
    expect(measureAiRuns([])).toEqual({ total: 0, failed: 0, medianMs: 0, slowestMs: 0 });
    expect(
      measureAiRuns([
        run(),
        run({ durationMs: 900, outcome: { kind: "failed", failure: "transport" } }),
        run({ durationMs: 100 }),
      ]),
    ).toEqual({ total: 3, failed: 1, medianMs: 400, slowestMs: 900 });
  });
});
