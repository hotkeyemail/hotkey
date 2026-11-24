import { beforeEach, expect, mock, test } from "bun:test";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}

type Handler = (command: string, args?: { accountId: number | null }) => Promise<unknown>;
let stored: number | null = 1;
let reads = 0;
let writes: (number | null)[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (command: string, args?: { accountId: number | null }) => {
    if (command === "set_last_viewed_account") {
      writes.push(args?.accountId ?? null);
      return handle(command, args);
    }
    reads++;
    return { values: { lastViewedAccountId: stored }, limits: {} };
  },
}));
const { navigateAccountScope, setAccountScope } = await import("./index");
const { preferencesQuery } = await import("../preferences");
const { createQueryClient } = await import("../query");

function clientShowing(accountId: number | null) {
  const client = createQueryClient();
  client.setQueryDefaults(preferencesQuery.queryKey, preferencesQuery);
  client.setQueryData(preferencesQuery.queryKey, {
    values: { lastViewedAccountId: accountId },
    limits: {},
  } as never);
  return client;
}

const shown = (client: ReturnType<typeof createQueryClient>) =>
  client.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId;

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  stored = 1;
  reads = 0;
  writes = [];
  handle = async (_command, args) => {
    stored = args?.accountId ?? null;
    return null;
  };
});

test("scope saves run in choice order and only the newest reads the stored value back", async () => {
  const first = deferred<void>();
  const second = deferred<void>();
  handle = async (_command, args) => {
    if (args?.accountId === 2) {
      await first.promise;
    } else {
      await second.promise;
      stored = 3;
    }
    return null;
  };
  const client = clientShowing(1);
  setAccountScope(client, 2);
  setAccountScope(client, 3);
  // The newest choice shows at once, and the second write waits for the first.
  expect(shown(client)).toBe(3);
  await Promise.resolve();
  expect(writes).toEqual([2]);

  first.reject({ kind: "storageUnavailable" });
  await settle();
  expect(writes).toEqual([2, 3]);
  // The superseded failure does not pull the stale stored value back over the newer choice.
  expect(reads).toBe(0);
  expect(shown(client)).toBe(3);

  second.resolve();
  await settle();
  await client.getQueryCache().find({ queryKey: preferencesQuery.queryKey })?.promise;
  expect(reads).toBe(1);
  expect(shown(client)).toBe(3);
  client.clear();
});

test("a refused newest save restores the stored scope and asks the view to reload", async () => {
  handle = async () => {
    throw { kind: "storageUnavailable", message: "The settings file is read-only." };
  };
  const client = clientShowing(1);
  const restored = deferred<void>();
  setAccountScope(client, null, () => restored.resolve());
  expect(shown(client)).toBeNull();

  await restored.promise;
  expect(shown(client)).toBe(1);
  client.clear();
});

test("an older navigation failing after a newer one does not undo the newer scope", async () => {
  const client = clientShowing(1);
  const older = deferred<void>();
  const router = {
    navigate: mock(({ search }: { search: { account?: number } }) =>
      search.account === 2 ? older.promise : Promise.resolve(),
    ),
    invalidate: async () => undefined,
  };
  const olderNavigation = navigateAccountScope(client, 2, router);
  await navigateAccountScope(client, 3, router);

  older.reject(new Error("navigation interrupted"));
  await expect(olderNavigation).rejects.toThrow("navigation interrupted");
  await settle();
  expect(shown(client)).toBe(3);
  expect(writes).toEqual([2, 3]);
  client.clear();
});

test("a refused account choice returns the address to the stored account", async () => {
  handle = async () => {
    throw { kind: "storageUnavailable", message: "The settings file is read-only." };
  };
  const client = clientShowing(1);
  const returned = deferred<void>();
  const router = {
    navigate: mock(async (_options: { search: { account?: number } }) => undefined),
    invalidate: mock(async () => returned.resolve()),
  };
  await navigateAccountScope(client, 2, router);

  await returned.promise;
  expect(router.navigate.mock.calls.map(([options]) => options.search)).toEqual([
    { account: 2 },
    { account: 1 },
  ]);
  expect(shown(client)).toBe(1);
  client.clear();
});
