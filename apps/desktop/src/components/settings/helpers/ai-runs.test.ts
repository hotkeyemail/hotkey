import { describe, expect, it } from "vitest";
import type { AiRun } from "../../../lib/tauri/generated/bindings";
import { describeAiRunInput, describeAiRunOutcome, summarizeAiRuns } from "./ai-runs";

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
  ...overrides,
});

describe("ai runs", () => {
  it("names the model's answer or the failure", () => {
    expect(describeAiRunOutcome(run())).toBe("open_link");
    expect(describeAiRunOutcome(run({ outcome: { kind: "failed", failure: "rejected" } }))).toBe(
      "Reply failed verification",
    );
  });

  it("says when the input was cut", () => {
    expect(describeAiRunInput(run())).toBe("100 characters");
    expect(describeAiRunInput(run({ truncated: true, sentChars: 60 }))).toBe(
      "60 of 100 characters sent",
    );
  });

  it("summarizes the recent requests", () => {
    expect(summarizeAiRuns([])).toBe("No requests yet.");
    expect(
      summarizeAiRuns([
        run(),
        run({ durationMs: 900, outcome: { kind: "failed", failure: "transport" } }),
      ]),
    ).toBe("2 recent requests, 1 failed, slowest 900 ms");
  });
});
