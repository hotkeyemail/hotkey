import { expect, mock, test } from "bun:test";

mock.module("@tauri-apps/api/core", () => ({ invoke: async () => null }));
const { createQueryClient } = await import("../query");
const { preferencesQuery } = await import("../preferences");
const { isAccountCollapsed, setAccountCollapsed, sidebarLayoutOptions, withAccountCollapsed } =
  await import("./index");

test("account sections start unfolded", () => {
  expect(isAccountCollapsed([], 3)).toBe(false);
  expect(isAccountCollapsed([2, 3], 3)).toBe(true);
});

test("folding adds the account once and keeps the list sorted", () => {
  expect(withAccountCollapsed([2, 9], 5, true)).toEqual([2, 5, 9]);
  expect(withAccountCollapsed([2, 5], 5, true)).toEqual([2, 5]);
});

test("unfolding removes only that account", () => {
  expect(withAccountCollapsed([2, 5], 5, false)).toEqual([2]);
  expect(withAccountCollapsed([2], 7, false)).toEqual([2]);
});

test("both layouts are offered, with the per-account layout first", () => {
  expect(sidebarLayoutOptions.map((option) => option.value)).toEqual(["accounts", "grouped"]);
});

test("a refetch still running does not undo a fold made after it started", async () => {
  const queryClient = createQueryClient();
  const stored = { values: { collapsedAccounts: [3] }, limits: {} };
  queryClient.setQueryData(preferencesQuery.queryKey, stored as never);
  let release: (value: unknown) => void = () => undefined;
  void queryClient
    .fetchQuery({
      ...preferencesQuery,
      staleTime: 0,
      queryFn: () => new Promise((resolve) => (release = resolve)),
    })
    .catch(() => undefined);

  setAccountCollapsed(queryClient, 3, false);
  release(stored);
  await Bun.sleep(0);

  expect(queryClient.getQueryData(preferencesQuery.queryKey)?.values.collapsedAccounts).toEqual([]);
});
