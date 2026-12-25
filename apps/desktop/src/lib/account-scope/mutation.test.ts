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
const { navigateAccountScope } = await import("./index");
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

type Destination = { to: string; search: { account?: number } };

/** A router that records where it was sent; `navigate` answers instead when given. */
function routerWith(navigate: (destination: Destination) => Promise<void> = async () => undefined) {
  const destinations: Destination[] = [];
  return {
    destinations,
    navigate: (destination: Destination) => {
      destinations.push(destination);
      return navigate(destination);
    },
    invalidate: async () => undefined,
  };
}

const refuse: Handler = async () => {
  throw { kind: "storageUnavailable", message: "The settings file is read-only." };
};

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
  const router = routerWith();
  const choices = [
    navigateAccountScope(client, 2, router, "/drafts"),
    navigateAccountScope(client, 3, router),
  ];
  // The newest choice shows at once, and the second write waits for the first.
  expect(shown(client)).toBe(3);
  await Promise.all(choices);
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
  expect(router.destinations).toEqual([
    { to: "/drafts", search: { account: 2 } },
    { to: "/", search: { account: 3 } },
  ]);
  client.clear();
});

test("an older navigation failing after a newer one does not undo the newer scope", async () => {
  const client = clientShowing(1);
  const older = deferred<void>();
  const router = routerWith(({ search }) =>
    search.account === 2 ? older.promise : Promise.resolve(),
  );
  const olderNavigation = navigateAccountScope(client, 2, router);
  await navigateAccountScope(client, 3, router);

  older.reject(new Error("navigation interrupted"));
  await expect(olderNavigation).rejects.toThrow("navigation interrupted");
  await settle();
  expect(shown(client)).toBe(3);
  expect(writes).toEqual([2, 3]);
  client.clear();
});

test("a refused choice returns to the stored account on the screen it was made for", async () => {
  handle = refuse;
  for (const screen of ["/", "/drafts"] as const) {
    for (const [before, chosen] of [
      [1, 2],
      [1, null],
      [null, 2],
    ] as const) {
      stored = before;
      const client = clientShowing(before);
      const router = routerWith();
      await navigateAccountScope(client, chosen, router, screen);
      await settle();
      expect(router.destinations).toEqual([
        { to: screen, search: chosen === null ? {} : { account: chosen } },
        { to: screen, search: before === null ? {} : { account: before } },
      ]);
      expect(shown(client)).toBe(before);
      client.clear();
    }
  }
});

test("a failed navigation whose earlier choice cannot be stored again opens what is stored", async () => {
  const client = clientShowing(1);
  handle = async (_command, args) => {
    if (args?.accountId === 1) {
      return refuse("set_last_viewed_account");
    }
    stored = args?.accountId ?? null;
    return null;
  };
  let failures = 0;
  const router = routerWith(async () => {
    if (failures++ === 0) {
      throw new Error("navigation interrupted");
    }
  });
  await expect(navigateAccountScope(client, 2, router)).rejects.toThrow("navigation interrupted");
  await settle();
  expect(writes).toEqual([2, 1]);
  expect(shown(client)).toBe(2);
  expect(router.destinations.at(-1)).toEqual({ to: "/", search: { account: 2 } });
  expect(router.destinations).toHaveLength(2);
  client.clear();
});
