import { describe, expect, it } from "bun:test";
import type { ViewedAccount } from "../account-scope";
import type { ListScope } from "../conversations";
import type { Mailbox_Serialize } from "../tauri/generated/bindings";
import { isMergedList, type ListSearch, listTitle, mergedRoleOf, moveSource, viewedList } from ".";

const all: ViewedAccount = { scope: { kind: "all" }, accountId: 1 };
const one: ViewedAccount = { scope: { kind: "account", accountId: 1 }, accountId: 1 };
const none: ViewedAccount = { scope: { kind: "all" }, accountId: undefined };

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

describe("viewedList", () => {
  const cases: [string, ViewedAccount, ListSearch, ListScope | null][] = [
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
    ["nothing for a mailbox without an account", none, { mailbox: 3 }, null],
  ];
  for (const [name, viewed, search, list] of cases) {
    it(`shows ${name}`, () => expect(viewedList(viewed, search)).toEqual(list));
  }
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
