import { describe, expect, it } from "bun:test";
import type { ListScope } from "../conversations";
import { accountStatusQuery, accountsQuery } from "../mail";
import { preferencesQuery } from "../preferences";
import { createQueryClient } from "../query";
import type { Mailbox_Serialize } from "../tauri/generated/bindings";
import {
  isMergedList,
  type ListSearch,
  listTitle,
  loadCurrentView,
  mergedRoleOf,
  moveSource,
  rememberViewedAccount,
  resolveCurrentView,
  type ViewChoices,
} from ".";

const all: ViewChoices = { accountIds: [1, 2, 3], selected: null, viewed: null };
const one: ViewChoices = { ...all, selected: 1 };
const none: ViewChoices = { ...all, accountIds: [] };

const mailboxes: Mailbox_Serialize[] = [
  { id: 1, name: "INBOX", role: "inbox", kind: { kind: "label" }, color: null },
  { id: 2, name: "Spam", role: "spam", kind: { kind: "label" }, color: null },
  { id: 3, name: "Receipts", role: null, kind: { kind: "label" }, color: null },
  {
    id: 4,
    name: "Promotions",
    role: null,
    kind: { kind: "category", category: "promotions" },
    color: null,
  },
];

describe("the account a view is anchored to", () => {
  const cases: [string, Partial<ViewChoices>, number | undefined, number | undefined][] = [
    ["the address wins over every other choice", { selected: 2, viewed: 1 }, 3, 3],
    ["then the sidebar's account", { selected: 2, viewed: 3 }, undefined, 2],
    ["then the account viewed last", { viewed: 3 }, undefined, 3],
    ["then the first account", {}, undefined, 1],
    ["a removed account in the address is ignored", { selected: 2 }, 9, 2],
    ["a removed sidebar account is ignored", { selected: 9, viewed: 3 }, undefined, 3],
    ["a removed last viewed account is ignored", { viewed: 9 }, undefined, 1],
    ["a single account wins over a removed one", { accountIds: [4], viewed: 9 }, 9, 4],
    ["no account is shown when none is connected", { accountIds: [] }, 1, undefined],
  ];
  for (const [name, choices, account, accountId] of cases) {
    it(name, () => {
      expect(resolveCurrentView({ ...all, ...choices }, { account }).accountId).toBe(accountId);
    });
  }

  it("does not change the sidebar's scope when the address names another account", () => {
    expect(resolveCurrentView(all, { account: 1 }).scope).toEqual({ kind: "all" });
    expect(resolveCurrentView(one, { account: 2 }).scope).toEqual({
      kind: "account",
      accountId: 1,
    });
  });
});

describe("the list an address shows", () => {
  const cases: [string, ViewChoices, ListSearch, ListScope | null][] = [
    ["the merged Inbox under All Accounts", all, {}, { kind: "unifiedInbox" }],
    [
      "an account's Inbox when the address names it",
      all,
      { account: 1 },
      { kind: "mailbox", accountId: 1, mailboxId: undefined },
    ],
    [
      "an account's Inbox when the sidebar lists it",
      one,
      {},
      { kind: "mailbox", accountId: 1, mailboxId: undefined },
    ],
    ["the merged Inbox when named", one, { unified: "inbox" }, { kind: "unifiedInbox" }],
    ["Reminders", one, { unified: "reminders" }, { kind: "reminders" }],
    ["a merged role", one, { unified: "sent" }, { kind: "unifiedRole", role: "sent" }],
    [
      "a merged category",
      all,
      { category: "social" },
      { kind: "unifiedCategory", category: "social" },
    ],
    [
      "a role before a category",
      all,
      { unified: "sent", category: "social" },
      { kind: "unifiedRole", role: "sent" },
    ],
    [
      "a folder before a merged list",
      all,
      { folder: "Work", unified: "sent", category: "social" },
      { kind: "folder", accountId: 1, path: "Work" },
    ],
    [
      "a mailbox before everything else",
      all,
      { mailbox: 3, folder: "Work", unified: "sent" },
      { kind: "mailbox", accountId: 1, mailboxId: 3 },
    ],
    [
      "the sidebar's Inbox instead of a removed account's mailbox",
      one,
      { account: 9, mailbox: 3, folder: "Work" },
      { kind: "mailbox", accountId: 1, mailboxId: undefined },
    ],
    [
      "the merged Inbox when a removed account was named under All Accounts",
      all,
      { account: 9 },
      { kind: "unifiedInbox" },
    ],
    ["nothing without an account", none, {}, null],
    ["nothing for a mailbox without an account", none, { mailbox: 3 }, null],
  ];
  for (const [name, choices, search, list] of cases) {
    it(`shows ${name}`, () => {
      expect(resolveCurrentView(choices, search).list).toEqual(list);
    });
  }
});

describe("loadCurrentView", () => {
  function clientWith(selected: number | null, order = [1, 2, 3]) {
    const queryClient = createQueryClient();
    const account = (id: number) => ({
      id,
      email: `account-${id}@example.com`,
      appearance: { name: `Account ${id}`, color: null, icon: null },
    });
    queryClient.setQueryData<unknown>(accountsQuery.queryKey, [1, 2, 3].map(account));
    queryClient.setQueryData<unknown>(accountStatusQuery.queryKey, {
      accounts: order.map(account),
    });
    choose(queryClient, selected);
    return queryClient;
  }
  function choose(queryClient: ReturnType<typeof createQueryClient>, selected: number | null) {
    queryClient.setQueryData<unknown>(preferencesQuery.queryKey, {
      values: { lastViewedAccountId: selected },
    });
  }

  it("falls back to the first account in the order the sidebar shows them", async () => {
    expect(await loadCurrentView(clientWith(null, [2, 1, 3]), {})).toEqual({
      scope: { kind: "all" },
      accountId: 2,
      list: { kind: "unifiedInbox" },
    });
  });

  it("returns to the account viewed last, which a merged list and a refresh do not change", async () => {
    const queryClient = clientWith(null);
    rememberViewedAccount(queryClient, await loadCurrentView(queryClient, { account: 3 }));
    rememberViewedAccount(queryClient, await loadCurrentView(queryClient, { unified: "sent" }));
    await queryClient.invalidateQueries({ queryKey: ["mail"], refetchType: "none" });

    expect(await loadCurrentView(queryClient, {})).toMatchObject({
      scope: { kind: "all" },
      accountId: 3,
    });
  });

  it("keeps the sidebar's account as the one viewed last once All Accounts is chosen", async () => {
    const queryClient = clientWith(2);
    rememberViewedAccount(queryClient, await loadCurrentView(queryClient, {}));
    choose(queryClient, null);

    expect((await loadCurrentView(queryClient, {})).accountId).toBe(2);
  });
});

describe("what a list says about itself", () => {
  const mailbox = (mailboxId: number | undefined): ListScope => ({
    kind: "mailbox",
    accountId: 1,
    mailboxId,
  });
  const cases: [ListScope, string, "inbox" | "spam" | undefined, boolean][] = [
    [{ kind: "unifiedInbox" }, "All inboxes", "inbox", true],
    [{ kind: "reminders" }, "Remind Me", "inbox", true],
    [{ kind: "unifiedRole", role: "spam" }, "Spam", "spam", true],
    [{ kind: "unifiedRole", role: "sent" }, "Sent", undefined, true],
    [{ kind: "unifiedCategory", category: "social" }, "Social", "inbox", true],
    [{ kind: "folder", accountId: 1, path: "Work" }, "Work", undefined, false],
    [mailbox(undefined), "Inbox", "inbox", false],
    [mailbox(2), "Spam", "spam", false],
    [mailbox(3), "Receipts", undefined, false],
    [mailbox(4), "Promotions", "inbox", false],
    [mailbox(99), "Mailbox", undefined, false],
  ];
  for (const [list, title, source, merged] of cases) {
    it(`describes ${JSON.stringify(list)}`, () => {
      expect(listTitle(list, mailboxes)).toBe(title);
      expect(moveSource(list, mailboxes)).toBe(source);
      expect(isMergedList(list)).toBe(merged);
    });
  }

  it("names the role only of a list that merges one", () => {
    expect(mergedRoleOf({ kind: "unifiedInbox" })).toBe("inbox");
    expect(mergedRoleOf({ kind: "reminders" })).toBe("reminders");
    expect(mergedRoleOf({ kind: "unifiedRole", role: "sent" })).toBe("sent");
    expect(mergedRoleOf({ kind: "unifiedCategory", category: "social" })).toBeUndefined();
    expect(mergedRoleOf(mailbox(undefined))).toBeUndefined();
  });
});
