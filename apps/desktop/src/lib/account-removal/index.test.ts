import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let calls: string[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    calls.push(command);
    return handle(command, args);
  },
}));
const { createQueryClient } = await import("../query");
const { mailKeys } = await import("../mail");
const { describeLoss, describeRevocation, hasUnsentWork, readUnsentWork, removeAccountMutation } =
  await import("./index");

beforeEach(() => {
  calls = [];
  handle = async () => null;
});

test("the disclosure names each kind of lost work with its count", () => {
  const work = { pendingOperations: 1, unsentMessages: 2, unsyncedDrafts: 3 };

  expect(hasUnsentWork(work)).toBe(true);
  expect(describeLoss(work)).toEqual([
    "2 messages that have not been sent",
    "3 drafts that exist only on this device",
    "1 mail change that Gmail has not confirmed",
  ]);
});

test("nothing at stake is reported as no loss", () => {
  const work = { pendingOperations: 0, unsentMessages: 0, unsyncedDrafts: 0 };

  expect(hasUnsentWork(work)).toBe(false);
  expect(describeLoss(work)).toEqual([]);
});

test("a revocation that failed tells the person where to finish it", () => {
  expect(describeRevocation("failed")).toContain("myaccount.google.com");
  expect(describeRevocation("revoked")).toContain("revoked");
  expect(describeRevocation("notNeeded")).toBeNull();
});

test("an unreadable mailbox makes the loss unknown instead of zero", async () => {
  handle = async () => {
    throw { kind: "sourceUnavailable" };
  };

  await expect(readUnsentWork(1)).rejects.toThrow("The local mailbox is unavailable.");
});

test("removing an account drops everything cached for it and reloads the account lists", async () => {
  handle = async (command) => (command === "remove_account" ? "revoked" : null);
  const queryClient = createQueryClient();
  queryClient.setQueryData(mailKeys.account(1), "mail of account 1");
  queryClient.setQueryData(mailKeys.account(2), "mail of account 2");
  queryClient.setQueryData(mailKeys.accounts, [{ id: 1 }, { id: 2 }]);

  const observer = new MutationObserver(queryClient, removeAccountMutation(queryClient));
  const revocation = await observer.mutate(1);

  expect(revocation).toBe("revoked");
  expect(calls).toContain("remove_account");
  expect(queryClient.getQueryData(mailKeys.account(1))).toBeUndefined();
  expect(queryClient.getQueryData(mailKeys.account(2))).toBe("mail of account 2");
  expect(queryClient.getQueryState(mailKeys.accounts)?.isInvalidated).toBe(true);
});

test("a refused removal keeps the account's cached mail", async () => {
  handle = async (command) => {
    if (command === "remove_account") {
      throw { kind: "credentialStoreUnavailable" };
    }
    return null;
  };
  const queryClient = createQueryClient();
  queryClient.setQueryData(mailKeys.account(1), "mail of account 1");

  const observer = new MutationObserver(queryClient, removeAccountMutation(queryClient));

  await expect(observer.mutate(1)).rejects.toThrow("credential store");
  // The account is still listed from Rust's answer, so its mail stays readable.
  expect(queryClient.getQueryData(mailKeys.account(1))).toBeDefined();
});
