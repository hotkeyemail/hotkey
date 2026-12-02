import { describe, expect, test } from "bun:test";
import type { Monitor } from "../checker/types";
import { declarations } from "./declarations.config";
import { type Declarations, validateDeclarations } from "./reports";

const monitors: Monitor[] = [
  { kind: "http", icon: "globe", id: "site", name: "Site", group: "G", url: "https://s.test" },
];

const report = {
  id: "r1",
  title: "T",
  affected: ["site"],
  updates: [{ at: "2026-12-01T10:00:00Z", stage: "investigating" as const, message: "m" }],
};

const window = {
  id: "m1",
  title: "T",
  affected: ["site"],
  from: "2026-12-02T10:00:00Z",
  to: "2026-12-02T11:00:00Z",
  message: "m",
};

describe("validateDeclarations", () => {
  test("the shipped declarations are valid", () => {
    expect(declarations.reports).toEqual([]);
  });

  test("accepts a valid report and window", () => {
    const valid: Declarations = { reports: [report], maintenance: [window] };
    expect(validateDeclarations(valid, monitors)).toBe(valid);
  });

  test.each([
    ["an unknown monitor", { reports: [{ ...report, affected: ["nope"] }], maintenance: [] }],
    ["a duplicate id", { reports: [report], maintenance: [{ ...window, id: "r1" }] }],
    ["a report without updates", { reports: [{ ...report, updates: [] }], maintenance: [] }],
    [
      "a local time",
      {
        reports: [{ ...report, updates: [{ ...report.updates[0], at: "2026-12-01T10:00:00" }] }],
        maintenance: [],
      },
    ],
    [
      "an impossible calendar date",
      { reports: [], maintenance: [{ ...window, from: "2026-02-30T10:00:00Z" }] },
    ],
    [
      "a window that ends before it starts",
      { reports: [], maintenance: [{ ...window, to: window.from }] },
    ],
  ])("rejects %s", (_, input) => {
    expect(() => validateDeclarations(input as Declarations, monitors)).toThrow();
  });
});
