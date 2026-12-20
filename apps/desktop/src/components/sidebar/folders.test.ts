import { expect, test } from "bun:test";
import type { ListScope } from "../../lib/conversations";
import { folderTree } from "../../lib/folders";
import { ancestorsOfView } from "./folders";

const receipts: ListScope = { kind: "mailbox", accountId: 1, mailboxId: 2 };
const tree = folderTree([
  { id: 1, name: "Work", role: null, kind: { kind: "label" }, color: null },
  { id: 2, name: "Work/Receipts", role: null, kind: { kind: "label" }, color: null },
]);

test("a folder reveal stays unresolved until the selected mailbox has loaded", () => {
  expect(ancestorsOfView([], 1, receipts)).toBeNull();
  expect(ancestorsOfView(tree, 1, receipts)?.map((node) => node.path)).toEqual(["Work"]);
});

test("a mailbox with the same ID in another account is another folder", () => {
  expect(ancestorsOfView(tree, 2, receipts)).toBeNull();
});

test("revealing a selected parent never forces that parent itself open", () => {
  expect(ancestorsOfView(tree, 1, { ...receipts, mailboxId: 1 })).toEqual([]);
});

test("a parent without a mailbox is matched by its path, in its own account only", () => {
  const nested = folderTree([
    { id: 2, name: "Work/Receipts/2026", role: null, kind: { kind: "label" }, color: null },
  ]);
  const folder: ListScope = { kind: "folder", accountId: 1, path: "work/receipts" };
  expect(ancestorsOfView(nested, 1, folder)?.map((node) => node.path)).toEqual(["Work"]);
  expect(ancestorsOfView(nested, 2, folder)).toBeNull();
  expect(ancestorsOfView(nested, 1, { kind: "unifiedInbox" })).toBeNull();
});
