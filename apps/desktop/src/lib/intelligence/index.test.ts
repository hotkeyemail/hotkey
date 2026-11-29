import { describe, expect, test } from "bun:test";
import { aiStatusText, describeModelCheck } from ".";

describe("model check wording", () => {
  test("says when there is nothing to test", () => {
    expect(describeModelCheck({ passed: 0, total: 0, accepted: false })).toContain(
      "no local model",
    );
  });

  test("states the score and whether the model is used", () => {
    expect(describeModelCheck({ passed: 10, total: 11, accepted: true })).toBe(
      "10 of 11 sample messages read correctly. This model will be used.",
    );
    expect(describeModelCheck({ passed: 5, total: 11, accepted: false })).toContain("not used");
  });

  test("every status the engine can report has text", () => {
    for (const status of [
      "off",
      "ready",
      "notSupported",
      "notEnabled",
      "notReady",
      "unreachable",
      "endpointInvalid",
      "notChecked",
    ] as const) {
      expect(aiStatusText[status].length).toBeGreaterThan(0);
    }
  });
});
