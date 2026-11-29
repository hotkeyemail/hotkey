import { describe, expect, test } from "bun:test";
import { actionWeights } from "../shortcuts/palette/weights";
import { JUDGMENT_CEILING, modelRows, PAYLOAD_BOOST } from "./boost";

describe("model rows", () => {
  test("nothing, or an intent without its payload, changes nothing", () => {
    expect(modelRows(null).openLink).toBeUndefined();
    expect(modelRows({ kind: "openLink", value: null, evidence: "x" })).toEqual(modelRows(null));
    expect(modelRows({ kind: "copyCode", value: null, evidence: "x" })).toEqual(modelRows(null));
  });

  test("an open link row carries its link and the payload boost", () => {
    const { openLink } = modelRows({
      kind: "openLink",
      value: "https://example.com/confirm",
      evidence: "Confirm your email",
    });
    expect(openLink?.url).toBe("https://example.com/confirm");
    expect(openLink?.title).toBe("Open link to example.com");
    expect(openLink?.boost).toBe(PAYLOAD_BOOST);
    expect(openLink?.fromModel).toBe(true);
  });

  test("a code boosts the detected code, not the model's text", () => {
    expect(
      modelRows({ kind: "copyCode", value: "482913", evidence: "code is 482913" }).codeBoost,
    ).toEqual({ value: "482913", boost: PAYLOAD_BOOST });
  });

  test("judgment boosts never lift a command past the ceiling", () => {
    for (const [kind, id] of [
      ["remindToReply", "remind"],
      ["forward", "forward"],
    ] as const) {
      const { actionBoosts } = modelRows({ kind, value: null, evidence: "x" });
      const lifted = actionWeights[id] + (actionBoosts[id] ?? 0);
      expect(lifted).toBeGreaterThan(actionWeights[id]);
      expect(lifted).toBeLessThanOrEqual(JUDGMENT_CEILING);
      expect(lifted).toBeLessThan(actionWeights.archive);
      expect(lifted).toBeLessThan(actionWeights.undo);
    }
  });
});
