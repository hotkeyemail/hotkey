import { beforeEach, expect, mock, test } from "bun:test";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let calls: string[] = [];
let requests: unknown[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    calls.push(command);
    requests.push(args);
    return handle(command, args);
  },
}));
const { createQueryClient } = await import("../query");
const { conversationListQuery } = await import("../conversations");
const {
  mailboxIdFromSearch,
  mailboxNavigation,
  mailboxTitle,
  mailboxesQuery,
  showsUnreadCount,
  viewTitle,
} = await import("./index");

type Mailbox = Parameters<typeof mailboxTitle>[0];
type NavigationPlace = ReturnType<typeof mailboxNavigation>["places"][number];

beforeEach(() => {
  calls = [];
  requests = [];
  handle = async () => ({ messages: [], total: 0 });
});

const inbox: Mailbox = {
  id: 1,
  name: "INBOX",
  role: "inbox",
  kind: { kind: "label" },
  color: null,
};
const trash: Mailbox = {
  id: 2,
  name: "Trash",
  role: "trash",
  kind: { kind: "label" },
  color: null,
};
const sent: Mailbox = {
  id: 3,
  name: "Sent Mail",
  role: "sent",
  kind: { kind: "label" },
  color: null,
};
const starred: Mailbox = {
  id: 4,
  name: "Starred",
  role: "starred",
  kind: { kind: "label" },
  color: null,
};
const allMail: Mailbox = {
  id: 5,
  name: "All Mail",
  role: "all",
  kind: { kind: "label" },
  color: null,
};
const spam: Mailbox = { id: 6, name: "Spam", role: "spam", kind: { kind: "label" }, color: null };
const receipts: Mailbox = {
  id: 7,
  name: "Receipts",
  role: null,
  kind: { kind: "label" },
  color: null,
};
const banking: Mailbox = {
  id: 8,
  name: "Banking",
  role: null,
  kind: { kind: "label" },
  color: null,
};

function placeName(place: NavigationPlace): string {
  return place.kind === "drafts" ? "drafts" : (place.mailbox.role ?? place.mailbox.name);
}

test("navigation lists role mailboxes in a fixed order, leaving labels to the folder tree", () => {
  const navigation = mailboxNavigation([
    inbox,
    trash,
    receipts,
    sent,
    spam,
    allMail,
    starred,
    banking,
  ]);

  expect(navigation.places.map(placeName)).toEqual([
    "starred",
    "sent",
    "drafts",
    "all",
    "spam",
    "trash",
  ]);
});

test("navigation omits roles an account does not have, but always offers the stored drafts", () => {
  expect(mailboxNavigation([])).toEqual({ places: [{ kind: "drafts" }] });
  expect(mailboxNavigation([inbox]).places).toEqual([{ kind: "drafts" }]);
});

test("the provider's Drafts mailbox is not a second entry beside the stored drafts", () => {
  const providerDrafts: Mailbox = {
    id: 9,
    name: "Drafts",
    role: "drafts",
    kind: { kind: "label" },
    color: null,
  };

  const navigation = mailboxNavigation([inbox, providerDrafts]);

  expect(navigation.places).toEqual([{ kind: "drafts" }]);
});

test("titles come from the role, except labels which use their own name", () => {
  expect(mailboxTitle(allMail)).toBe("All Mail");
  expect(mailboxTitle(sent)).toBe("Sent");
  expect(mailboxTitle(receipts)).toBe("Receipts");
  expect(viewTitle([inbox, receipts], undefined)).toBe("Inbox");
  expect(viewTitle([inbox, receipts], 7)).toBe("Receipts");
  expect(viewTitle([inbox], 99)).toBe("Mailbox");
});

test("categories are titled by their Gmail tab name, never the provider's identifier", () => {
  const social: Mailbox = {
    id: 20,
    name: "CATEGORY_SOCIAL",
    role: null,
    kind: { kind: "category", category: "social" },
    color: null,
  };

  expect(mailboxTitle(social)).toBe("Social");
  expect(viewTitle([inbox, social], 20)).toBe("Social");
});

test("a mailbox ID from the URL must be a positive integer", () => {
  expect(mailboxIdFromSearch(7)).toBe(7);
  for (const invalid of [0, -1, 1.5, Number.NaN, "7", null, undefined, 2 ** 60]) {
    expect(mailboxIdFromSearch(invalid)).toBeUndefined();
  }
});

test("a missing mailbox is a typed failure with a safe message, not cached data", async () => {
  handle = async () => {
    throw { kind: "mailboxNotFound" };
  };
  const queryClient = createQueryClient();
  const missing = conversationListQuery({ kind: "mailbox", accountId: 1, mailboxId: 99 }, false);

  await expect(queryClient.fetchInfiniteQuery(missing)).rejects.toThrow(
    "That mailbox no longer exists in this account.",
  );
  expect(queryClient.getQueryData(missing.queryKey)).toBeUndefined();
});

test("unread counts appear for mail waiting to be read, not for sent or stored mail", () => {
  for (const role of ["inbox", "starred", "spam", null] as const) {
    expect(showsUnreadCount(role)).toBe(true);
  }
  for (const role of ["sent", "drafts", "trash", "archive", "all"] as const) {
    expect(showsUnreadCount(role)).toBe(false);
  }
});

test("the mailbox list is invalidated together with the account's other snapshots", async () => {
  handle = async () => [];
  const queryClient = createQueryClient();
  await queryClient.ensureQueryData(mailboxesQuery(1));
  await queryClient.ensureQueryData(mailboxesQuery(2));

  await queryClient.invalidateQueries({ queryKey: ["mail", 1] });

  expect(queryClient.getQueryState(mailboxesQuery(1).queryKey)?.isInvalidated).toBe(true);
  expect(queryClient.getQueryState(mailboxesQuery(2).queryKey)?.isInvalidated).toBe(false);
});
