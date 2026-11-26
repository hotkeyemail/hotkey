import type { UnifiedRole } from "../../lib/conversations";
import type { FolderCategory } from "../../lib/folders";

/** What the window shows, as the sidebar needs it to mark the active row. */
export type SidebarView = {
  /** The account whose mailbox, folder or Drafts is on screen. */
  accountId: number | null;
  inInbox: boolean;
  inDrafts: boolean;
  inOutbox: boolean;
  /** The mailbox on screen, or `undefined` for an Inbox or a merged role. */
  mailboxId: number | undefined;
  /** The folder on screen by path, when it has no mailbox of its own. */
  folder: string | undefined;
  /** The role on screen merged across accounts, including the merged Inbox. */
  unified: UnifiedRole | undefined;
  category: FolderCategory | undefined;
};
