import { describe, expect, it } from "bun:test";
import { accountStatusQuery, accountsQuery } from "../mail";
import { preferencesQuery } from "../preferences";
import { createQueryClient } from "../query";
import {
  type AccountChoices,
  loadViewedAccount,
  resolveScope,
  resolveViewedAccount,
  showsMergedInbox,
} from "./index";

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

describe("resolveViewedAccount", () => {
  const none = { named: undefined, selected: null, viewed: null };
  const cases: [string, Partial<AccountChoices>, number | undefined][] = [
    ["the address wins over every other choice", { named: 3, selected: 2, viewed: 1 }, 3],
    ["then the sidebar's account", { selected: 2, viewed: 3 }, 2],
    ["then the account viewed last", { viewed: 3 }, 3],
    ["then the first account", {}, 1],
    ["a removed account in the address is ignored", { named: 9, selected: 2 }, 2],
    ["a removed sidebar account is ignored", { selected: 9, viewed: 3 }, 3],
    ["a removed last viewed account is ignored", { viewed: 9 }, 1],
    ["a single account wins over a removed one", { accountIds: [4], named: 9, viewed: 9 }, 4],
    ["no account is shown when none is connected", { accountIds: [], named: 1 }, undefined],
  ];
  for (const [name, choices, accountId] of cases) {
    it(name, () => {
      expect(resolveViewedAccount({ accountIds: [1, 2, 3], ...none, ...choices }).accountId).toBe(
        accountId,
      );
    });
  }

  it("keeps the sidebar's scope when the address names another account", () => {
    expect(resolveViewedAccount({ accountIds: [1, 2], ...none, named: 1 }).scope).toEqual({
      kind: "all",
    });
  });
});

describe("loadViewedAccount", () => {
  it("falls back to the first account in the order the sidebar shows them", async () => {
    const queryClient = createQueryClient();
    const account = (id: number) => ({
      id,
      email: `account-${id}@example.com`,
      appearance: { name: `Account ${id}`, color: null, icon: null },
    });
    queryClient.setQueryData<unknown>(accountsQuery.queryKey, [account(1), account(2)]);
    queryClient.setQueryData<unknown>(accountStatusQuery.queryKey, {
      accounts: [account(2), account(1)],
    });
    queryClient.setQueryData<unknown>(preferencesQuery.queryKey, {
      values: { lastViewedAccountId: null },
    });
    expect(await loadViewedAccount(queryClient, undefined)).toEqual({
      scope: { kind: "all" },
      accountId: 2,
    });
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
