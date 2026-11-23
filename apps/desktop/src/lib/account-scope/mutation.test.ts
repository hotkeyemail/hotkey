import { expect, mock, test } from "bun:test";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}
const first = deferred<void>();
const second = deferred<void>();
let stored = 1;
let reads = 0;
const writes: number[] = [];
const readStarted = [deferred<void>(), deferred<void>()];
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (command: string, args?: { accountId: number }) => {
    if (command === "set_last_viewed_account") {
      writes.push(args?.accountId ?? 0);
      if (args?.accountId === 2) {
        await first.promise;
      } else {
        await second.promise;
        stored = 3;
      }
      return null;
    }
    readStarted[reads++]?.resolve();
    return { values: { lastViewedAccountId: stored }, limits: {} };
  },
}));
const { setAccountScope } = await import("./index");
const { preferencesQuery } = await import("../preferences");
const { createQueryClient } = await import("../query");

test("scope saves run in choice order and only the newest reads the stored value back", async () => {
  const client = createQueryClient();
  client.setQueryDefaults(preferencesQuery.queryKey, preferencesQuery);
  client.setQueryData(preferencesQuery.queryKey, {
    values: { lastViewedAccountId: 1 },
    limits: {},
  } as never);
  setAccountScope(client, 2);
  setAccountScope(client, 3);
  // The newest choice shows at once, and the second write waits for the first.
  expect(client.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId).toBe(3);
  await Promise.resolve();
  expect(writes).toEqual([2]);

  first.reject({ kind: "storageUnavailable" });
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(writes).toEqual([2, 3]);
  // The superseded failure does not pull the stale stored value back over the newer choice.
  expect(reads).toBe(0);
  expect(client.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId).toBe(3);

  second.resolve();
  await readStarted[0]?.promise;
  await client.getQueryCache().find({ queryKey: preferencesQuery.queryKey })?.promise;
  expect(reads).toBe(1);
  expect(client.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId).toBe(3);
  client.clear();
});
