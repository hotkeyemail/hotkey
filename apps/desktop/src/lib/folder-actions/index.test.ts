import { beforeEach, expect, mock, test } from "bun:test";
import { MutationObserver, QueryObserver } from "@tanstack/react-query";

type Handler = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let calls: string[] = [];
let requests: unknown[] = [];
let handle: Handler = async () => null;
const tauriCore = { ...(await import("@tauri-apps/api/core")) };
mock.module("@tauri-apps/api/core", () => ({
  ...tauriCore,
  invoke: (command: string, args?: Record<string, unknown>) => {
    calls.push(command);
    requests.push(args);
    return handle(command, args);
  },
}));
const { describeError } = await import("../error");
const { mailboxesQuery } = await import("../mailboxes");
const { createQueryClient } = await import("../query");
const { createFolderMutation, deleteFolderMutation, renameFolderMutation } = await import(
  "./index"
);

beforeEach(() => {
  calls = [];
  requests = [];
  handle = async () => null;
});

/** Shows account 1's mailbox list, as the sidebar does, and clears recorded calls. */
async function showMailboxes(queryClient: ReturnType<typeof createQueryClient>) {
  const observer = new QueryObserver(queryClient, mailboxesQuery(1));
  const unsubscribe = observer.subscribe(() => {});
  await observer.refetch();
  calls = [];
  requests = [];
  return unsubscribe;
}

test("creating a folder asks Rust and then reads the account's mailboxes again", async () => {
  handle = async (command) => (command === "create_label" ? 12 : []);
  const queryClient = createQueryClient();
  const unsubscribe = await showMailboxes(queryClient);

  const created = await new MutationObserver(queryClient, createFolderMutation(queryClient)).mutate(
    {
      accountId: 1,
      name: "Receipts",
    },
  );
  unsubscribe();

  expect(created).toBe(12);
  expect(calls).toEqual(["create_label", "mailboxes"]);
  expect(requests[0]).toEqual({ request: { accountId: 1, name: "Receipts" } });
});

test("renaming and deleting send the mailbox and refresh the list", async () => {
  handle = async (command) => (command === "mailboxes" ? [] : null);
  const queryClient = createQueryClient();
  const unsubscribe = await showMailboxes(queryClient);

  await new MutationObserver(queryClient, renameFolderMutation(queryClient)).mutate({
    accountId: 1,
    mailboxId: 7,
    name: "Invoices",
  });
  await new MutationObserver(queryClient, deleteFolderMutation(queryClient)).mutate({
    accountId: 1,
    mailboxId: 7,
  });
  unsubscribe();

  expect(calls).toEqual(["rename_label", "mailboxes", "delete_label", "mailboxes"]);
  expect(requests[0]).toEqual({ request: { accountId: 1, mailboxId: 7, name: "Invoices" } });
  expect(requests[2]).toEqual({ accountId: 1, mailboxId: 7 });
});

test("a refused or unreachable label change is explained and the list is still re-read", async () => {
  handle = async (command) => {
    if (command === "create_label") {
      throw { kind: "labelRejected" };
    }
    return [];
  };
  const queryClient = createQueryClient();
  const unsubscribe = await showMailboxes(queryClient);

  const failure = await new MutationObserver(queryClient, createFolderMutation(queryClient))
    .mutate({ accountId: 1, name: "Taken" })
    .catch((error: unknown) => error);
  unsubscribe();

  expect(describeError(failure)).toContain("label name cannot be used");
  expect(calls).toEqual(["create_label", "mailboxes"]);
  expect(describeError({ kind: "providerUnreachable" })).toContain("nothing was changed");
});
