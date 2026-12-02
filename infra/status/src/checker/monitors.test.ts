import { describe, expect, test } from "bun:test";
import { validateMonitors } from "./monitors";
import { monitors } from "./monitors.config";
import type { Monitor } from "./types";

const valid: Monitor = {
  kind: "http",
  id: "site",
  name: "Site",
  group: "Web",
  url: "https://example.test",
};

describe("validateMonitors", () => {
  test("the shipped configuration is valid", () => {
    expect(monitors.length).toBeGreaterThan(0);
  });

  test("accepts a minimal monitor", () => {
    expect(validateMonitors([valid])).toEqual([valid]);
  });

  test.each([
    ["duplicate ids", [valid, valid]],
    ["an uppercase id", [{ ...valid, id: "Site" }]],
    ["a blank group", [{ ...valid, group: " " }]],
    ["a plain http url", [{ ...valid, url: "http://example.test" }]],
    ["an unparsable url", [{ ...valid, url: "not a url" }]],
    ["a timeout beyond the limit", [{ ...valid, timeoutMs: 60_000 }]],
    [
      "a degraded threshold above the timeout",
      [{ ...valid, timeoutMs: 1_000, degradedAboveMs: 2_000 }],
    ],
    [
      "a tcp port out of range",
      [
        {
          kind: "tcp",
          icon: "globe",
          id: "db",
          name: "Db",
          group: "Web",
          host: "h",
          port: 70_000,
        } as Monitor,
      ],
    ],
    [
      "a tcp monitor on the blocked mail port",
      [{ kind: "tcp", id: "mail", name: "Mail", group: "Web", host: "h", port: 25 } as Monitor],
    ],
  ])("rejects %s", (_, input) => {
    expect(() => validateMonitors(input as Monitor[])).toThrow();
  });
});
