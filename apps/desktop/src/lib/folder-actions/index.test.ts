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
  handle = async (command) => (command === "create_folder" ? 12 : []);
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
  expect(calls).toEqual(["create_folder", "mailboxes"]);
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

  expect(calls).toEqual(["rename_folder", "mailboxes", "delete_folder", "mailboxes"]);
  expect(requests[0]).toEqual({ request: { accountId: 1, mailboxId: 7, name: "Invoices" } });
  expect(requests[2]).toEqual({ accountId: 1, mailboxId: 7 });
});

test("a refused or unreachable folder change is explained and the list is still re-read", async () => {
  handle = async (command) => {
    if (command === "create_folder") {
      throw { kind: "folderRejected" };
    }
    return [];
  };
  const queryClient = createQueryClient();
  const unsubscribe = await showMailboxes(queryClient);

  const failure = await new MutationObserver(queryClient, createFolderMutation(queryClient))
    .mutate({ accountId: 1, name: "Taken" })
    .catch((error: unknown) => error);
  unsubscribe();

  expect(describeError(failure)).toContain("folder change was refused");
  expect(calls).toEqual(["create_folder", "mailboxes"]);
  expect(describeError({ kind: "providerUnreachable" })).toContain("nothing was changed");
});

const { buildFolderTree } = await import("../folders");
const { deletionOrder, folderManagementUnavailable, renamedFolders } = await import("./index");

function labelNamed(id: number, name: string) {
  return { id, name, role: null, kind: { kind: "label" as const }, color: null };
}

test("renaming a folder renames the folders below it and keeps the rest of their paths", () => {
  const tree = buildFolderTree([
    labelNamed(1, "Clients"),
    labelNamed(2, "Clients/Acme"),
    labelNamed(3, "Clients/Acme/Invoices"),
    labelNamed(4, "Other"),
  ]);
  const clients = tree.find((node) => node.name === "Clients");
  expect(renamedFolders(clients as never, "Customers")).toEqual([
    { mailboxId: 1, name: "Customers" },
    { mailboxId: 2, name: "Customers/Acme" },
    { mailboxId: 3, name: "Customers/Acme/Invoices" },
  ]);
  const acme = clients?.children[0];
  expect(renamedFolders(acme as never, "Beta")).toEqual([
    { mailboxId: 2, name: "Clients/Beta" },
    { mailboxId: 3, name: "Clients/Beta/Invoices" },
  ]);
});

test("a folder that exists only as a parent has nothing of its own to rename or delete", () => {
  const tree = buildFolderTree([labelNamed(5, "Work/Reports")]);
  const work = tree[0];
  expect(work?.mailbox).toBeNull();
  expect(renamedFolders(work as never, "Jobs")).toEqual([{ mailboxId: 5, name: "Jobs/Reports" }]);
  expect(deletionOrder(work as never)).toEqual([5]);
});

test("deleting starts with the deepest folder", () => {
  const tree = buildFolderTree([
    labelNamed(1, "A"),
    labelNamed(2, "A/B"),
    labelNamed(3, "A/B/C"),
    labelNamed(4, "A/D"),
  ]);
  const order = deletionOrder(tree[0] as never);
  expect(order[0]).toBe(3);
  expect(order.at(-1)).toBe(1);
  expect(new Set(order)).toEqual(new Set([1, 2, 3, 4]));
});

test("folders can be changed only for a connected, online account that can organize", () => {
  const status = (authentication: string, connection = "online") =>
    ({ authentication, connection }) as never;
  expect(folderManagementUnavailable("Work", true, status("authenticated"))).toBeUndefined();
  expect(folderManagementUnavailable("Work", false, status("authenticated"))).toContain("cannot");
  expect(folderManagementUnavailable("Work", true, status("disconnected"))).toContain("Connect");
  expect(folderManagementUnavailable("Work", true, status("reconnectRequired"))).toContain(
    "Reconnect",
  );
  expect(folderManagementUnavailable("Work", true, status("authenticated", "offline"))).toContain(
    "offline",
  );
  expect(folderManagementUnavailable("Work", true, undefined)).toContain("Connect");
});

test("retrying a partial folder deletion skips already-absent children and finishes the parent", async () => {
  const { deleteFolderTreeMutation } = await import("./index");
  const deleted = new Set<number>();
  let failChild = true;
  handle = async (command, args) => {
    if (command !== "delete_folder") {
      return [];
    }
    const id = args?.mailboxId as number;
    if (deleted.has(id)) {
      throw { kind: "mailboxNotFound" };
    }
    if (id === 2 && failChild) {
      failChild = false;
      throw { kind: "providerUnreachable" };
    }
    deleted.add(id);
    return null;
  };
  const client = createQueryClient();
  const mutation = new MutationObserver(client, deleteFolderTreeMutation(client));
  const request = { accountId: 1, mailboxIds: [3, 2, 1] };
  await expect(mutation.mutate(request)).rejects.toThrow();
  expect([...deleted]).toEqual([3]);
  await mutation.mutate(request);
  expect([...deleted]).toEqual([3, 2, 1]);
  client.clear();
});

test("creating a folder waits for the move and retains its ID after a refused move", async () => {
  const { createAndMoveFolder } = await import("./index");
  let finishMove!: (value: boolean) => void;
  const move = new Promise<boolean>((resolve) => {
    finishMove = resolve;
  });
  let settled = false;
  const pending = createAndMoveFolder(
    " Receipts ",
    async () => 42,
    async () => move,
    () => true,
  ).then((result) => {
    settled = true;
    return result;
  });
  await Promise.resolve();
  expect(settled).toBe(false);
  finishMove(false);
  const result = await pending;
  expect(result.folder).toEqual({ id: 42, name: "Receipts" });
  expect(result.error).toContain("conversation could not be moved");
});

test("a bracketed part, which the sidebar would hide, is refused before creating", async () => {
  const { folderNameProblem } = await import("./index");
  expect(folderNameProblem("Clients/[2026]")).toBeDefined();
  expect(folderNameProblem(" [Archive] ")).toBeDefined();
  expect(folderNameProblem("Clients/2026")).toBeUndefined();
  expect(folderNameProblem("Notes [draft")).toBeUndefined();
});

test("selection changes during creation keep the new folder without moving the old conversation", async () => {
  const { createAndMoveFolder, MOVE_SELECTION_CHANGED } = await import("./index");
  let current = true;
  const move = mock(async () => true);
  const result = await createAndMoveFolder(
    "Receipts",
    async () => {
      current = false;
      return 42;
    },
    move,
    () => current,
  );
  expect(move).not.toHaveBeenCalled();
  expect(result).toEqual({
    folder: { id: 42, name: "Receipts" },
    error: `Created Receipts. ${MOVE_SELECTION_CHANGED}`,
  });
});
