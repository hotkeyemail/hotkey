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
const readStarted = [deferred<void>(), deferred<void>()];
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: async (command: string, args?: { accountId: number }) => {
    if (command === "set_last_viewed_account") {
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

test("a later successful scope save reconciles a stale refresh from an earlier failure", async () => {
  const client = createQueryClient();
  client.setQueryDefaults(preferencesQuery.queryKey, preferencesQuery);
  client.setQueryData(preferencesQuery.queryKey, {
    values: { lastViewedAccountId: 1 },
    limits: {},
  } as never);
  setAccountScope(client, 2);
  setAccountScope(client, 3);
  first.reject({ kind: "storageUnavailable" });
  await readStarted[0]?.promise;
  await client.getQueryCache().find({ queryKey: preferencesQuery.queryKey })?.promise;
  expect(client.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId).toBe(1);

  second.resolve();
  await readStarted[1]?.promise;
  await client.getQueryCache().find({ queryKey: preferencesQuery.queryKey })?.promise;
  expect(client.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId).toBe(3);
  client.clear();
});
