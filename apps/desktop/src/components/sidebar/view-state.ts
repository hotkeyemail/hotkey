import type { ListScope } from "../../lib/conversations";

/** What is on screen, so the sidebar can mark its row. */
export type SidebarView = {
  /** The account whose mailbox, folder or Drafts is on screen. */
  accountId: number | null;
  /** The message list on screen, or `null` on any other screen. */
  list: ListScope | null;
  inDrafts: boolean;
  inOutbox: boolean;
};
