import { expect, test } from "bun:test";
import { folderTree } from "../../lib/folders";
import { ancestorsOfView } from "./folders";
import type { SidebarView } from "./view-state";

const view: SidebarView = {
  accountId: 1,
  inInbox: true,
  inDrafts: false,
  inOutbox: false,
  mailboxId: 2,
  folder: undefined,
  unified: undefined,
  category: undefined,
};
const tree = folderTree([
  { id: 1, name: "Work", role: null, kind: { kind: "label" }, color: null },
  { id: 2, name: "Work/Receipts", role: null, kind: { kind: "label" }, color: null },
]);

test("a folder reveal stays unresolved until the selected mailbox has loaded", () => {
  expect(ancestorsOfView([], 1, view)).toBeNull();
  expect(ancestorsOfView(tree, 1, view)?.map((node) => node.path)).toEqual(["Work"]);
});

test("revealing a selected parent never forces that parent itself open", () => {
  expect(ancestorsOfView(tree, 1, { ...view, mailboxId: 1 })).toEqual([]);
});
