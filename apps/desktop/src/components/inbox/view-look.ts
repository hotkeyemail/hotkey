import { FolderIcon, SearchIcon } from "@hotkey/ui/icons";
import type { UnifiedRole } from "../../lib/conversations";
import { type FolderCategory, folderCategoryOf, isUserFolder } from "../../lib/folders";
import type { Mailbox_Serialize as Mailbox } from "../../lib/tauri/generated/bindings";
import { categoryLook } from "../sidebar/folder-icons";
import { roleIcon } from "../sidebar/role-icons";
import type { TitleLook } from "./heading";

type ViewLookInput = {
  searching: boolean;
  unified: UnifiedRole | undefined;
  category: FolderCategory | undefined;
  /** The mailbox on screen, when it is one. */
  mailbox: Mailbox | undefined;
  /** A folder shown by path that has no mailbox of its own. */
  folder: string | undefined;
  /** The account's color, for a folder whose label has none. */
  accountColor: string | undefined;
};

/** The icon the list's heading shows for the view on screen. */
export function viewLook({
  searching,
  unified,
  category,
  mailbox,
  folder,
  accountColor,
}: ViewLookInput): TitleLook | undefined {
  if (searching) {
    return { Icon: SearchIcon, color: undefined };
  }
  if (unified !== undefined) {
    const Icon = roleIcon(unified);
    return Icon
      ? { Icon, color: unified === "trash" ? "var(--destructive)" : undefined }
      : undefined;
  }
  if (category !== undefined) {
    return categoryLook(category);
  }
  if (mailbox === undefined) {
    // The Inbox, or a folder that exists only as the parent of others.
    const Icon = folder === undefined ? roleIcon("inbox") : FolderIcon;
    return Icon ? { Icon, color: folder === undefined ? undefined : accountColor } : undefined;
  }
  const Icon = roleIcon(mailbox.role);
  if (Icon) {
    return { Icon, color: mailbox.role === "trash" ? "var(--destructive)" : undefined };
  }
  if (isUserFolder(mailbox) && folderCategoryOf(mailbox) === undefined) {
    return { Icon: FolderIcon, color: mailbox.color ?? accountColor };
  }
  return { Icon: FolderIcon, color: undefined };
}
