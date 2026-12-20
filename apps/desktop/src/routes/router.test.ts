import { beforeEach, expect, mock, test } from "bun:test";
import { createMemoryHistory } from "@tanstack/react-router";

let requests: {
  accountId: number;
  position: unknown;
  limit: number;
  unreadOnly: boolean;
}[] = [];
let searchRequests: unknown[] = [];
let unifiedSearchRequests: unknown[] = [];
let searchFails = false;
let mailboxRequests: unknown[] = [];
let folderRequests: unknown[] = [];
let unifiedRequests = 0;
let unifiedRoleRequests: string[] = [];
type ConversationRequest = {
  scope:
    | { kind: "mailbox"; accountId: number; mailboxId: number | null }
    | { kind: "folder"; accountId: number; path: string }
    | { kind: "unifiedInbox" }
    | { kind: "unifiedRole"; role: string };
  position: unknown;
  limit: number;
  unreadOnly: boolean;
};
function emptyConversations(total: number) {
  return { conversations: [], total, coverage: "complete", older: null, newer: null };
}
let draftRequests: unknown[] = [];
let commandCalls: string[] = [];
let unavailable = false;
let noAccounts = false;
let accountsFail = false;
let secondAccountRemoved = false;
let shortcutsUnavailable = false;
/** The account the sidebar is filtered to; `null` is All Accounts. */
let selectedAccount: number | null = 1;
let inboxGate: Promise<void> | null = null;
let inboxStarted: (() => void) | null = null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (
    command: string,
    args?: { request: (typeof requests)[number]; accountId?: number | null },
  ) => {
    commandCalls.push(command);
    if (command === "accounts") {
      if (accountsFail) {
        throw { kind: "unavailable" };
      }
      if (noAccounts) {
        return [];
      }
      const first = { id: 1, label: "Fixture", providerLabel: "Synthetic", canReadInbox: true };
      const second = { id: 2, label: "Second", providerLabel: "Synthetic", canReadInbox: true };
      return secondAccountRemoved ? [first] : [first, second];
    }
    if (command === "load_shortcuts") {
      if (shortcutsUnavailable) {
        throw { kind: "unavailable" };
      }
      return {
        config: {
          version: 1,
          preset: "superhuman",
          singleKeys: true,
          overrides: { superhuman: {}, gmail: {}, outlook: {} },
        },
        file: { problem: null, ignoredKeys: [] },
      };
    }
    if (command === "set_last_viewed_account") {
      selectedAccount = args?.accountId ?? null;
      return null;
    }
    if (command === "load_preferences") {
      return {
        values: {
          version: 1,
          theme: "system",
          compact: false,
          animations: true,
          lastViewedAccountId: selectedAccount,
        },
        limits: {},
      };
    }
    if (command === "app_info") {
      return { version: "0.0.0", debugBuild: true };
    }
    if (command === "mailboxes") {
      return [{ id: 1, name: "INBOX", role: "inbox" }];
    }
    if (command === "list_drafts" && args) {
      draftRequests.push(args);
      return [];
    }
    if (command === "unread_counts") {
      return [];
    }
    if (command === "search_mail" && args) {
      searchRequests.push(args.request);
      if (searchFails) {
        throw { kind: "sourceUnavailable" };
      }
      return { messages: [], coverage: "history", complete: false, moreAvailable: false };
    }
    if (command === "search_all_mail" && args) {
      unifiedSearchRequests.push(args.request);
      return { hits: [], coverage: [], complete: true, moreAvailable: false, next: null };
    }
    if (command === "conversation_page" && args) {
      // The list asks for conversations; these tests follow which account and mailbox it names.
      const { scope, position, limit, unreadOnly } = args.request as unknown as ConversationRequest;
      if (scope.kind === "mailbox" && scope.mailboxId !== null) {
        mailboxRequests.push({
          accountId: scope.accountId,
          mailboxId: scope.mailboxId,
          position,
          limit,
          unreadOnly,
        });
        return emptyConversations(0);
      }
      if (scope.kind === "folder") {
        folderRequests.push(scope);
      }
      unifiedRequests += scope.kind === "unifiedInbox" ? 1 : 0;
      if (scope.kind === "unifiedRole") {
        unifiedRoleRequests.push(scope.role);
      }
      if (scope.kind === "mailbox") {
        requests.push({ accountId: scope.accountId, position, limit, unreadOnly });
      }
      inboxStarted?.();
      if (inboxGate) {
        await inboxGate;
      }
      if (unavailable) {
        throw { kind: "sourceUnavailable" };
      }
      return emptyConversations(100);
    }
    throw new Error("Unexpected fixture command");
  },
}));
const { createAppRouter } = await import("./router");
const { createQueryClient } = await import("../lib/query");
const { accountsQuery } = await import("../lib/mail");
const { preferencesQuery } = await import("../lib/preferences");
const { completeOnboarding, resetOnboarding } = await import("../lib/onboarding");

beforeEach(() => {
  // Existing route tests exercise the mail shell, which is reachable after setup.
  completeOnboarding();
  requests = [];
  mailboxRequests = [];
  unifiedRequests = 0;
  unifiedRoleRequests = [];
  draftRequests = [];
  searchRequests = [];
  unifiedSearchRequests = [];
  searchFails = false;
  commandCalls = [];
  unavailable = false;
  noAccounts = false;
  accountsFail = false;
  secondAccountRemoved = false;
  folderRequests = [];
  shortcutsUnavailable = false;
  selectedAccount = 1;
  inboxGate = null;
  inboxStarted = null;
});

function routerAt(path: string) {
  return createAppRouter(
    createMemoryHistory({ initialEntries: [path] }),
    createQueryClient(),
    "http://localhost",
  );
}

test("inbox loader validates URL state and uses the first Rust account by default", async () => {
  const router = routerAt("/?account=invalid&page=%7B%22kind%22%3A%22olderThan%22%7D");
  await router.load();
  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(requests).toEqual([
    { accountId: 1, position: { kind: "newest" }, limit: 50, unreadOnly: false },
  ]);
});

test("a link to a removed account opens one Hotkey has", async () => {
  const router = routerAt("/?account=9");
  await router.load();

  expect(router.state.matches.at(-1)?.loaderData).toMatchObject({ accountId: 1 });
  expect(router.state.location.search.account).toBeUndefined();
  expect(requests.map((request) => request.accountId)).toEqual([1]);
});

test("a mailbox or folder of a missing account is not looked up in another account", async () => {
  for (const place of ["mailbox=7", "folder=Clients"]) {
    const router = routerAt(`/?account=9&${place}`);
    await router.load();

    expect(router.state.matches.at(-1)?.loaderData).toMatchObject({ accountId: 1 });
    expect(router.state.location.search).not.toHaveProperty("mailbox", 7);
    expect(router.state.location.search).not.toHaveProperty("folder", "Clients");
  }
  expect(mailboxRequests).toEqual([]);
  expect(folderRequests).toEqual([]);
});

test("dropping a removed account keeps the rest of the address and opens no conversation", async () => {
  const router = routerAt("/?account=9&thread=17&q=invoice&unread=true");
  await router.load();

  expect(router.state.location.search).toMatchObject({ q: "invoice", unread: true });
  expect(router.state.location.search.thread).toBeUndefined();
  expect(router.state.location.state.inboxAlert).toBeUndefined();
});

test("removing the account in the address drops it and its mailbox", async () => {
  const queryClient = createQueryClient();
  const router = createAppRouter(
    createMemoryHistory({ initialEntries: ["/settings?account=2&mailbox=7&section=accounts"] }),
    queryClient,
    "http://localhost",
  );
  await router.load();
  expect(router.state.location.search).toMatchObject({ account: 2, mailbox: 7 });

  secondAccountRemoved = true;
  await queryClient.invalidateQueries({ queryKey: accountsQuery.queryKey });
  await router.invalidate();

  expect(router.state.location.pathname).toBe("/settings");
  expect(router.state.location.search).toMatchObject({ section: "accounts" });
  expect(router.state.location.search.account).toBeUndefined();
  expect(router.state.location.search.mailbox).toBeUndefined();
});

test("a failed account read leaves the account in the address", async () => {
  accountsFail = true;
  const cold = routerAt("/?account=2");
  await cold.load();
  expect(cold.state.location.search.account).toBe(2);
  expect(cold.state.matches.find((match) => match.routeId === "/_app")?.status).toBe("success");

  accountsFail = false;
  const warm = routerAt("/");
  await warm.load();
  accountsFail = true;
  await warm.navigate({ to: "/", search: { account: 9 } });
  expect(warm.state.location.search.account).toBe(9);
  expect(warm.state.matches.find((match) => match.routeId === "/_app")?.status).toBe("success");
});

test("drafts and the outbox also drop a removed account", async () => {
  for (const path of ["/drafts", "/outbox"]) {
    const router = routerAt(`${path}?account=9`);
    await router.load();

    expect(router.state.location.pathname).toBe(path);
    expect(router.state.location.search.account).toBeUndefined();
  }
  expect(draftRequests).toEqual([{ accountId: 1 }]);
});

test("an account added since the list was cached is still opened", async () => {
  noAccounts = true;
  const router = routerAt("/");
  await router.load();
  noAccounts = false;
  await router.navigate({ to: "/", search: { account: 2 } });

  expect(router.state.location.search.account).toBe(2);
  expect(requests.at(-1)?.accountId).toBe(2);
});

test("an inbox alert becomes a one-time selection request in the history entry", async () => {
  const router = routerAt("/");
  await router.load();
  await router.navigate({ to: "/", search: { account: 2, thread: 17 } });

  expect(router.state.location.search).toMatchObject({ account: 2 });
  expect(router.state.location.search.thread).toBeUndefined();
  expect(router.state.location.state.inboxAlert?.key).toBe("2:17");
  const first = router.state.location.state.inboxAlert?.requestId;
  await router.navigate({ to: "/", search: { account: 2, thread: 17 } });
  expect(router.state.location.state.inboxAlert?.requestId).not.toBe(first);
  await router.navigate({ to: "/", search: { account: 2, unread: true } });
  expect(router.state.location.state.inboxAlert).toBeUndefined();
});

test("the inbox opens its account connection state without asking Rust for mail", async () => {
  noAccounts = true;
  const router = routerAt("/");
  await router.load();

  const inbox = router.state.matches.at(-1);
  expect(inbox?.status).toBe("success");
  expect(inbox?.loaderData).toBeNull();
  expect(requests).toHaveLength(0);
});

test("account search state selects the IPC request and survives history navigation", async () => {
  const router = routerAt("/");
  await router.load();
  await router.navigate({ to: "/", search: { account: 2 } });
  expect(requests.at(-1)).toEqual({
    accountId: 2,
    position: { kind: "newest" },
    limit: 50,
    unreadOnly: false,
  });
  await router.navigate({ to: "/settings", search: { account: 2, section: "shortcuts" } });
  expect(router.state.location.search.section).toBe("shortcuts");
  router.history.back();
  await router.load();
  expect(router.state.location.pathname).toBe("/");
  expect(requests).toHaveLength(2);
});

test("a mailbox that cannot be opened is explained in place and invalidation retries it", async () => {
  unavailable = true;
  const router = routerAt("/");
  await router.load();
  const mailLayout = router.state.matches.find((match) => match.routeId === "/_app");
  expect(mailLayout?.status).toBe("success");
  // The route itself loaded: the screen shows the account's unavailable state inline,
  // instead of the route error replacing the whole workspace.
  const inbox = router.state.matches.at(-1);
  expect(inbox?.status).toBe("success");
  expect(inbox?.loaderData).toMatchObject({ accountId: 1, mailUnavailable: true });
  expect(requests.length).toBe(1);
  unavailable = false;
  // The same call the inline "Try again" makes: wait for the reload instead of
  // refreshing in the background.
  await router.invalidate({ sync: true });
  expect(requests.length).toBe(2);
  expect(router.state.matches.at(-1)?.loaderData).toMatchObject({ mailUnavailable: false });
});

test("a failed shell snapshot keeps the inbox open and route retry refetches only that snapshot", async () => {
  shortcutsUnavailable = true;
  const router = routerAt("/");
  await router.load();
  expect(router.state.matches.at(-1)?.status).toBe("success");
  commandCalls = [];
  shortcutsUnavailable = false;
  await router.invalidate();
  expect(commandCalls).toContain("load_shortcuts");
  expect(commandCalls).not.toContain("accounts");
});

test("a mailbox in the URL selects that mailbox's pages instead of the inbox", async () => {
  const router = routerAt("/?account=2&mailbox=7");
  await router.load();

  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(mailboxRequests).toEqual([
    { accountId: 2, mailboxId: 7, position: { kind: "newest" }, limit: 50, unreadOnly: false },
  ]);
  expect(requests).toEqual([]);
  expect(router.state.matches.at(-1)?.search.mailbox).toBe(7);
});

test("an invalid mailbox in the URL is dropped and the inbox opens", async () => {
  for (const invalid of ["0", "-3", "abc", "1.5"]) {
    const router = routerAt(`/?mailbox=${invalid}`);
    await router.load();
    expect(router.state.matches.at(-1)?.search.mailbox).toBeUndefined();
  }
  expect(mailboxRequests).toEqual([]);
  expect(requests).toHaveLength(4);
});

test("switching mailbox within an account reads that mailbox and returning reuses the cached inbox", async () => {
  const router = routerAt("/");
  await router.load();
  await router.navigate({ to: "/", search: { mailbox: 7 } });
  await router.navigate({ to: "/", search: {} });

  expect(mailboxRequests).toHaveLength(1);
  expect(requests).toHaveLength(1);
});

test("returning to a recently loaded list reuses its cached snapshot", async () => {
  const router = routerAt("/?account=1");
  await router.load();
  await router.navigate({ to: "/", search: { account: 2 } });
  await router.navigate({ to: "/", search: { account: 1 } });
  expect(requests).toEqual([
    { accountId: 1, position: { kind: "newest" }, limit: 50, unreadOnly: false },
    { accountId: 2, position: { kind: "newest" }, limit: 50, unreadOnly: false },
  ]);
});

test("the drafts view lists the stored drafts of the chosen account, not a mailbox page", async () => {
  const router = routerAt("/drafts?account=2");
  await router.load();

  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(router.state.matches.at(-1)?.loaderData).toEqual({ accountId: 2 });
  expect(draftRequests).toEqual([{ accountId: 2 }]);
  expect(mailboxRequests).toEqual([]);
  expect(requests).toEqual([]);
});

test("the drafts view opens the sidebar's account, or the last viewed one under All Accounts", async () => {
  selectedAccount = 2;
  await routerAt("/drafts").load();
  expect(draftRequests).toEqual([{ accountId: 2 }]);

  selectedAccount = null;
  const router = routerAt("/?account=2");
  await router.load();
  await router.navigate({ to: "/drafts", search: {} });
  expect(router.state.matches.at(-1)?.loaderData).toEqual({ accountId: 2 });
});

test("returning to Drafts opens the account the sidebar lists now, not the one it opened before", async () => {
  const router = routerAt("/drafts");
  await router.load();
  expect(router.state.matches.at(-1)?.loaderData).toEqual({ accountId: 1 });

  selectedAccount = 2;
  await router.options.context.queryClient.refetchQueries({ queryKey: preferencesQuery.queryKey });
  await router.navigate({ to: "/", search: { account: 2 } });
  await router.navigate({ to: "/drafts", search: {} });
  expect(router.state.matches.at(-1)?.loaderData).toEqual({ accountId: 2 });
});

test("the drafts view uses the first Rust account by default and tolerates having none", async () => {
  const router = routerAt("/drafts?account=invalid");
  await router.load();
  expect(draftRequests).toEqual([{ accountId: 1 }]);

  noAccounts = true;
  const empty = routerAt("/drafts");
  await empty.load();
  expect(empty.state.matches.at(-1)?.status).toBe("success");
  expect(empty.state.matches.at(-1)?.loaderData).toBeNull();
  expect(draftRequests).toHaveLength(1);
});

test("unknown addresses use not-found handling and can return to the inbox", async () => {
  const router = routerAt("/missing-view");
  await router.load();
  expect(router.state.matches.map((match) => match.routeId)).toEqual(["__root__"]);
  expect(requests).toHaveLength(0);
  await router.navigate({ to: "/", search: {}, replace: true });
  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(requests.at(-1)?.accountId).toBe(1);
});

test("a delayed inbox remains pending until data arrives", async () => {
  const gate = Promise.withResolvers<void>();
  const started = Promise.withResolvers<void>();
  inboxGate = gate.promise;
  inboxStarted = started.resolve;
  const router = routerAt("/");
  const load = router.load();
  await started.promise;
  expect(router.state.isLoading).toBe(true);
  gate.resolve();
  await load;
  expect(router.state.matches.at(-1)?.status).toBe("success");
});

test("first launch without a saved account redirects mail routes to setup", async () => {
  resetOnboarding();
  noAccounts = true;
  for (const path of ["/", "/settings", "/?mailbox=4"]) {
    const router = routerAt(path);
    await router.load();
    expect(router.state.location.pathname).toBe("/onboarding");
  }
  expect(requests).toEqual([]);
});

test("a fresh app session opens the inbox when Rust has a saved account", async () => {
  resetOnboarding();
  const router = routerAt("/");
  await router.load();

  expect(router.state.location.pathname).toBe("/");
  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(requests).toEqual([
    { accountId: 1, position: { kind: "newest" }, limit: 50, unreadOnly: false },
  ]);
});

test("setup steps are reachable before completion and do not request mail", async () => {
  resetOnboarding();
  const router = routerAt("/onboarding");
  await router.load();
  for (const path of ["/onboarding/account", "/onboarding/appearance", "/onboarding/shortcuts"]) {
    await router.navigate({ to: path });
    expect(router.state.location.pathname).toBe(path);
    expect(router.state.matches.at(-1)?.status).toBe("success");
  }
  expect(requests).toEqual([]);
});

test("after setup completes the inbox opens without another redirect", async () => {
  resetOnboarding();
  const router = routerAt("/onboarding/shortcuts");
  await router.load();
  completeOnboarding();
  await router.navigate({ to: "/" });
  expect(router.state.location.pathname).toBe("/");
  expect(requests).toEqual([
    { accountId: 1, position: { kind: "newest" }, limit: 50, unreadOnly: false },
  ]);
});

test("search text in the address asks Rust to search and replaces the mailbox page", async () => {
  const router = routerAt("/?q=%20invoice%20");
  await router.load();

  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(router.state.matches.at(-1)?.search.q).toBe("invoice");
  expect(searchRequests).toEqual([
    { accountId: 1, query: "invoice", limit: 50, unreadOnly: false, after: null },
  ]);
  expect(requests).toHaveLength(0);
});

test("blank or oversized search text and a stray unread value are not searches", async () => {
  const router = routerAt("/?q=%20%20&unread=yes");
  await router.load();
  expect(router.state.matches.at(-1)?.search.q).toBeUndefined();
  expect(router.state.matches.at(-1)?.search.unread).toBeUndefined();
  expect(searchRequests).toHaveLength(0);

  await router.navigate({ to: "/", search: { q: "a".repeat(257) } });
  expect(router.state.matches.at(-1)?.search.q).toBeUndefined();
  expect(searchRequests).toHaveLength(0);
});

test("the unified inbox reads every account's Inbox and ignores a mailbox beside it, and a search beside it covers every account", async () => {
  const router = routerAt("/?unified=true&account=1&mailbox=7");
  await router.load();

  expect(router.state.matches.at(-1)?.status).toBe("success");
  // A mailbox in the address means the person asked for that mailbox, not the unified view.
  expect(unifiedRequests).toBe(0);
  expect(mailboxRequests).toHaveLength(1);

  const searchesBefore = searchRequests.length;
  const unified = routerAt("/?unified=true&q=invoice");
  await unified.load();
  expect(unifiedRequests).toBe(0);
  expect(searchRequests).toHaveLength(searchesBefore);
  expect(unifiedSearchRequests).toMatchObject([{ query: "invoice", unreadOnly: false }]);
  expect(unified.state.matches.at(-1)?.loaderData).toMatchObject({
    list: { kind: "unifiedInbox" },
    searchText: "invoice",
  });
});

test("under All Accounts the Inbox lists every account together, and a named account anchors it", async () => {
  selectedAccount = null;
  const merged = routerAt("/");
  await merged.load();
  expect(merged.state.matches.at(-1)?.loaderData).toMatchObject({ list: { kind: "unifiedInbox" } });
  expect(unifiedRequests).toBe(1);

  const anchored = routerAt("/?account=2");
  await anchored.load();
  expect(anchored.state.matches.at(-1)?.loaderData).toMatchObject({ accountId: 2 });
  expect(anchored.state.matches.at(-1)?.loaderData).not.toMatchObject({
    list: { kind: "unifiedInbox" },
  });
});

test("a stored account filters the sidebar's Inbox to that account", async () => {
  selectedAccount = 2;
  const router = routerAt("/");
  await router.load();
  expect(router.state.matches.at(-1)?.loaderData).toMatchObject({ accountId: 2 });
  expect(unifiedRequests).toBe(0);
});

test("another role of every account is read as its own merged view", async () => {
  const router = routerAt("/?unified=sent");
  await router.load();

  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(unifiedRoleRequests).toEqual(["sent"]);
  expect(unifiedRequests).toBe(0);
  expect(router.state.matches.at(-1)?.loaderData).toMatchObject({
    list: { kind: "unifiedRole", role: "sent" },
  });
});

test("viewing another account does not change which account the sidebar lists", async () => {
  const queryClient = createQueryClient();
  const router = createAppRouter(
    createMemoryHistory({ initialEntries: ["/?account=2"] }),
    queryClient,
    "http://localhost",
  );
  await router.load();
  await router.navigate({ to: "/" });

  // The stored scope is account 1; opening account 2's mail by address did not replace it.
  expect(requests.at(-1)?.accountId).toBe(1);
});

test("the unread filter reaches Rust for a mailbox page and for a search", async () => {
  const router = routerAt("/?unread=true");
  await router.load();
  expect(requests.at(-1)).toMatchObject({ unreadOnly: true });

  await router.navigate({ to: "/", search: { q: "invoice", unread: true } });
  expect(searchRequests.at(-1)).toMatchObject({ query: "invoice", unreadOnly: true });
});

test("a failed search keeps the mail layout and the screen, which explains the failure itself", async () => {
  searchFails = true;
  const router = routerAt("/?q=invoice");
  await router.load();

  expect(router.state.matches.at(-1)?.status).toBe("success");
});

test("an unnamed search under All Accounts searches every account", async () => {
  selectedAccount = null;
  const router = routerAt("/?q=invoice&unread=true");
  await router.load();
  expect(router.state.matches.at(-1)?.loaderData).toMatchObject({
    searchText: "invoice",
    list: { kind: "unifiedInbox" },
  });
  expect(unifiedSearchRequests).toMatchObject([{ query: "invoice", unreadOnly: true }]);
  expect(searchRequests).toHaveLength(0);
});

test("a search that names an account searches only that account", async () => {
  selectedAccount = null;
  const router = routerAt("/?account=2&q=invoice");
  await router.load();
  expect(unifiedSearchRequests).toHaveLength(0);
  expect(searchRequests.at(-1)).toMatchObject({ accountId: 2, query: "invoice" });
});

test("choosing All Accounts reloads an already unnamed Inbox", async () => {
  const { navigateAccountScope } = await import("../lib/account-scope");
  selectedAccount = 2;
  const router = routerAt("/");
  await router.load();
  expect(router.state.matches.at(-1)?.loaderData).toMatchObject({
    accountId: 2,
    list: { kind: "mailbox", accountId: 2, mailboxId: undefined },
  });
  await navigateAccountScope(router.options.context.queryClient, null, router);
  expect(router.state.matches.at(-1)?.loaderData).toMatchObject({ list: { kind: "unifiedInbox" } });
});
