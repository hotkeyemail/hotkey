import type { ListScope } from "../../../lib/conversations";
import { isMergedList } from "../../../lib/current-view";
import type { FolderNode } from "../../../lib/folders";

/**
 * Whether the list on screen is this folder's, by its mailbox or, without one, by its path.
 * Two accounts can give their mailboxes the same ID, so the account always has to match.
 */
export function isViewedFolder(
  node: FolderNode,
  accountId: number,
  list: ListScope | null,
): boolean {
  if (list === null || isMergedList(list) || list.accountId !== accountId) {
    return false;
  }
  return node.mailbox
    ? list.kind === "mailbox" && list.mailboxId === node.mailbox.id
    : list.kind === "folder" && list.path.toLowerCase() === node.key;
}
