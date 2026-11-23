import { expect, test } from "bun:test";
import { preferencesQuery } from "../preferences";
import { createQueryClient } from "../query";
import { readViewedAccount, rememberViewedAccount, resolveAccountId } from "./index";

test("no account is remembered until a view resolves one", () => {
  const queryClient = createQueryClient();
  expect(readViewedAccount(queryClient)).toBeNull();

  rememberViewedAccount(queryClient, 2);

  expect(readViewedAccount(queryClient)).toBe(2);
});

test("a remembered account survives invalidating and removing mail snapshots", async () => {
  const queryClient = createQueryClient();
  rememberViewedAccount(queryClient, 2);

  await queryClient.invalidateQueries({ queryKey: ["mail"] });
  queryClient.removeQueries({ queryKey: ["mail", 2] });

  expect(readViewedAccount(queryClient)).toBe(2);
});

test("the address wins, then the account viewed last, then the first", () => {
  expect(resolveAccountId([1, 2, 3], 3, 2)).toBe(3);
  expect(resolveAccountId([1, 2, 3], undefined, 2)).toBe(2);
  expect(resolveAccountId([1, 2, 3], undefined, null)).toBe(1);
  expect(resolveAccountId([], undefined, null)).toBeUndefined();
});

test("an account that is no longer connected is not returned to", () => {
  expect(resolveAccountId([1, 3], undefined, 2)).toBe(1);
});

test("the account Rust remembered is used until this session views another, without changing the scope", () => {
  const queryClient = createQueryClient();
  queryClient.setQueryData(preferencesQuery.queryKey, {
    values: { lastViewedAccountId: 4 },
    limits: {},
  } as never);
  expect(readViewedAccount(queryClient)).toBe(4);

  rememberViewedAccount(queryClient, 2);

  expect(readViewedAccount(queryClient)).toBe(2);
  // Viewing another account's folder is not choosing it in the sidebar.
  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.lastViewedAccountId).toBe(4);
});

test("an account read from the stored scope is kept after All Accounts clears the scope", () => {
  const queryClient = createQueryClient();
  queryClient.setQueryData(preferencesQuery.queryKey, {
    values: { lastViewedAccountId: 2 },
    limits: {},
  } as never);
  rememberViewedAccount(queryClient, 2);

  queryClient.setQueryData(preferencesQuery.queryKey, {
    values: { lastViewedAccountId: null },
    limits: {},
  } as never);

  expect(readViewedAccount(queryClient)).toBe(2);
});
