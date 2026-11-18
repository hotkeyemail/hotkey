import { beforeEach, expect, mock, test } from "bun:test";
import { createMemoryHistory } from "@tanstack/react-router";

let requests: { accountId: number; position: unknown; limit: number }[] = [];
let commandCalls: string[] = [];
let unavailable = false;
let noAccounts = false;
let sessionUnavailable = false;
let inboxGate: Promise<void> | null = null;
let inboxStarted: (() => void) | null = null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (command: string, args?: { request: (typeof requests)[number] }) => {
    commandCalls.push(command);
    if (command === "accounts") {
      if (noAccounts) {
        return [];
      }
      return [{ id: 1, label: "Fixture", providerLabel: "Synthetic", canReadInbox: true }];
    }
    if (command === "session") {
      if (sessionUnavailable) {
        throw { kind: "sessionUnavailable" };
      }
      return { stars: [], draft: { accountId: null, to: "", subject: "", body: "" } };
    }
    if (command === "load_shortcuts") {
      return null;
    }
    if (command === "inbox" && args) {
      requests.push(args.request);
      inboxStarted?.();
      if (inboxGate) {
        await inboxGate;
      }
      if (unavailable) {
        throw { kind: "sourceUnavailable" };
      }
      return { messages: [], total: 100 };
    }
    throw new Error("Unexpected fixture command");
  },
}));
const { createAppRouter } = await import("./index");
const { createQueryClient } = await import("../query");
const { completeOnboarding, resetOnboarding } = await import("../onboarding");

beforeEach(() => {
  // Existing route tests exercise the mail shell, which is reachable after setup.
  completeOnboarding();
  requests = [];
  commandCalls = [];
  unavailable = false;
  noAccounts = false;
  sessionUnavailable = false;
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
  const router = routerAt("/?account=invalid&page=%7B%22kind%22%3A%22sideways%22%7D");
  await router.load();
  expect(router.state.matches.at(-1)?.status).toBe("success");
  expect(requests).toEqual([{ accountId: 1, position: { kind: "newest" }, limit: 25 }]);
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

test("account and page search state select the IPC request and survive history navigation", async () => {
  const router = routerAt("/");
  await router.load();
  const olderPage = { kind: "olderThan", cursor: "50.9" } as const;
  await router.navigate({ to: "/", search: { account: 2, page: olderPage, starred: true } });
  expect(requests.at(-1)).toEqual({ accountId: 2, position: olderPage, limit: 25 });
  expect(router.state.location.search.starred).toBe(true);
  await router.navigate({ to: "/settings", search: { account: 2, section: "shortcuts" } });
  expect(router.state.location.search.section).toBe("shortcuts");
  router.history.back();
  await router.load();
  expect(router.state.location.pathname).toBe("/");
  expect(router.state.location.search.page).toEqual(olderPage);
});

test("a failed mailbox leaves the mail layout available and invalidation retries the query", async () => {
  unavailable = true;
  const router = routerAt("/");
  await router.load();
  const mailLayout = router.state.matches.find((match) => match.routeId === "/_app");
  expect(mailLayout?.status).toBe("success");
  expect(router.state.matches.at(-1)?.status).toBe("error");
  unavailable = false;
  await router.invalidate();
  expect(router.state.matches.at(-1)?.status).toBe("success");
});

test("a failed shell snapshot keeps the inbox open and route retry refetches only that snapshot", async () => {
  sessionUnavailable = true;
  const router = routerAt("/");
  await router.load();
  expect(router.state.matches.at(-1)?.status).toBe("success");
  commandCalls = [];
  sessionUnavailable = false;
  await router.invalidate();
  expect(commandCalls).toContain("session");
  expect(commandCalls).not.toContain("accounts");
  expect(commandCalls).not.toContain("load_shortcuts");
});

test("returning to a recently loaded page reuses its cached snapshot", async () => {
  const router = routerAt("/");
  await router.load();
  const olderPage = { kind: "olderThan", cursor: "50.9" } as const;
  await router.navigate({ to: "/", search: { page: olderPage } });
  await router.navigate({ to: "/", search: { page: { kind: "newest" } } });
  expect(requests).toEqual([
    { accountId: 1, position: { kind: "newest" }, limit: 25 },
    { accountId: 1, position: olderPage, limit: 25 },
  ]);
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
  for (const path of ["/", "/settings", "/?starred=true"]) {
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
  expect(requests).toEqual([{ accountId: 1, position: { kind: "newest" }, limit: 25 }]);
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
  expect(requests).toEqual([{ accountId: 1, position: { kind: "newest" }, limit: 25 }]);
});
