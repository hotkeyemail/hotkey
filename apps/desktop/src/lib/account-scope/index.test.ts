import { describe, expect, it } from "bun:test";
import { resolveScope, showsMergedInbox } from "./index";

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

describe("showsMergedInbox", () => {
  it("merges the Inbox only under All with nothing more specific named", () => {
    expect(showsMergedInbox({ kind: "all" }, {})).toBe(true);
    expect(showsMergedInbox({ kind: "all" }, { account: 1 })).toBe(false);
    expect(showsMergedInbox({ kind: "all" }, { mailbox: 5 })).toBe(false);
    expect(showsMergedInbox({ kind: "account", accountId: 1 }, {})).toBe(false);
  });
});
