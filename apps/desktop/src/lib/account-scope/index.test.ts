import { describe, expect, it } from "bun:test";
import { resolveScope } from "./index";

describe("resolveScope", () => {
  it("lists every account until one is chosen", () => {
    expect(resolveScope([1, 2], null)).toEqual({ kind: "all" });
    expect(resolveScope([1, 2], undefined)).toEqual({ kind: "all" });
  });

  it("filters to the chosen account while it is connected", () => {
    expect(resolveScope([1, 2], 2)).toEqual({ kind: "account", accountId: 2 });
  });

  it("falls back to All when the chosen account was removed", () => {
    expect(resolveScope([1, 3], 2)).toEqual({ kind: "all" });
  });

  it("has nothing to choose with a single account", () => {
    expect(resolveScope([4], null)).toEqual({ kind: "account", accountId: 4 });
    expect(resolveScope([], null)).toEqual({ kind: "all" });
  });
});
