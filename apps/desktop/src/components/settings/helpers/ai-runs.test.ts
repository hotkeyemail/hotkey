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

  it("colors actions green, no action gray and failures red", () => {
    expect(aiRunTone(run())).toBe("success");
    expect(aiRunTone(run({ outcome: { kind: "succeeded", label: "none" } }))).toBe("muted");
    expect(aiRunTone(run({ outcome: { kind: "failed", failure: "transport" } }))).toBe("danger");
  });

  it("flags only slow requests", () => {
    expect([latencyTone(200), latencyTone(2_999), latencyTone(3_000)]).toEqual([
      "muted",
      "muted",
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
    expect(measureAiRuns([])).toEqual({
      total: 0,
      failed: 0,
      noAction: 0,
      actions: 0,
      medianMs: 0,
      slowestMs: 0,
    });
    expect(
      measureAiRuns([
        run(),
        run({ durationMs: 900, outcome: { kind: "failed", failure: "transport" } }),
        run({ durationMs: 100, outcome: { kind: "succeeded", label: "none" } }),
      ]),
    ).toEqual({ total: 3, failed: 1, noAction: 1, actions: 1, medianMs: 400, slowestMs: 900 });
  });
});
