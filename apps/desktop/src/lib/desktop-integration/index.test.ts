import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";

let actual = { launchAtLogin: "disabled", canRegisterLogin: true, notificationProblem: null };
let failAfterChange = false;
let reads = 0;
const core = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...core,
  invoke: async (command: string, args?: { enabled: boolean }) => {
    if (command === "desktop_settings") {
      reads++;
      return actual;
    }
    if (command === "set_launch_at_login") {
      actual = { ...actual, launchAtLogin: args?.enabled ? "enabled" : "disabled" };
      if (failAfterChange) {
        throw { kind: "startupUnconfirmed" };
      }
      return actual;
    }
    return null;
  },
}));
const { createQueryClient } = await import("../query");
const { desktopSettingsQuery, launchAtLoginMutation } = await import("./index");
beforeEach(() => {
  actual = { launchAtLogin: "disabled", canRegisterLogin: true, notificationProblem: null };
  failAfterChange = false;
  reads = 0;
});

test("login toggles use the OS acknowledgement rather than predicting success", async () => {
  const client = createQueryClient();
  await client.fetchQuery(desktopSettingsQuery);
  const mutation = new MutationObserver(client, launchAtLoginMutation(client));
  await mutation.mutate(true);
  expect(client.getQueryData(desktopSettingsQuery.queryKey)?.launchAtLogin).toBe("enabled");
  await mutation.mutate(false);
  expect(client.getQueryData(desktopSettingsQuery.queryKey)?.launchAtLogin).toBe("disabled");
});

test("an uncertain login change re-reads the OS so the UI does not lie", async () => {
  const client = createQueryClient();
  await client.fetchQuery(desktopSettingsQuery);
  failAfterChange = true;
  const mutation = new MutationObserver(client, launchAtLoginMutation(client));
  await expect(mutation.mutate(true)).rejects.toThrow("could not confirm");
  expect(reads).toBe(2);
  expect(client.getQueryData(desktopSettingsQuery.queryKey)?.launchAtLogin).toBe("enabled");
});

test("a clicked alert opens the narrowest view its mail allows and replaces stale filters", async () => {
  const { notificationSearch } = await import("./index");
  expect(notificationSearch({ kind: "conversation", accountId: 2, threadId: 9 })).toEqual({
    account: 2,
    thread: 9,
  });
  expect(notificationSearch({ kind: "accountInbox", accountId: 2 })).toEqual({ account: 2 });
  expect(notificationSearch({ kind: "inbox" })).toEqual({ unified: "inbox" });
});
