import { describe, expect, test } from "bun:test";
import { actionWeights } from "../shortcuts/palette/weights";
import { JUDGMENT_CEILING, modelRows, openLinkRows, PAYLOAD_BOOST } from "./boost";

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

describe("open link rows", () => {
  const detected = {
    id: "open-link:https://example.com/a",
    title: "Open link to example.com",
    evidence: "Verify",
    confidence: 70,
    keywords: [],
    url: "https://example.com/a",
  };
  const chosen = modelRows({ kind: "openLink", value: detected.url, evidence: "x" }).openLink;

  test("the same link from both sources is one boosted row", () => {
    expect(openLinkRows(detected, chosen, false)).toEqual([{ ...detected, boost: PAYLOAD_BOOST }]);
  });

  test("an unsubscribe offer removes the model's boost", () => {
    expect(openLinkRows(detected, chosen, true)[0]?.boost).toBeUndefined();
  });

  test("no link means no row", () => {
    expect(openLinkRows(undefined, undefined, false)).toEqual([]);
  });
});
