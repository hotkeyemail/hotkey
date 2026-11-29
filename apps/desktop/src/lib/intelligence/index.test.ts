import { describe, expect, test } from "bun:test";
import { aiStatusText, describeModelCheck, modelCheckKey } from ".";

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

describe("model check key", () => {
  const base = {
    aiEnabled: true,
    aiBackend: "openAiCompatible" as const,
    aiEndpoint: "http://127.0.0.1:11434",
    aiModel: "model-a",
    aiBudgetSeconds: 8,
  };

  test("changes with the backend, address or model and ignores surrounding spaces", () => {
    expect(modelCheckKey({ ...base, aiModel: " model-a " })).toBe(modelCheckKey(base));
    expect(modelCheckKey({ ...base, aiModel: "model-b" })).not.toBe(modelCheckKey(base));
    expect(modelCheckKey({ ...base, aiEndpoint: "http://127.0.0.1:1" })).not.toBe(
      modelCheckKey(base),
    );
    expect(modelCheckKey({ ...base, aiBackend: "auto" })).not.toBe(modelCheckKey(base));
  });
});
