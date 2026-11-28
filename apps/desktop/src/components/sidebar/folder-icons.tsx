import {
  BellIcon,
  FlagIcon,
  FolderIcon,
  type IconProps,
  MessageIcon,
  MessagesIcon,
  TagIcon,
  UsersIcon,
} from "@hotkey/ui/icons";
import type { ComponentType, CSSProperties } from "react";
import { type FolderCategory, folderCategoryOf } from "../../lib/folders";
import type { Mailbox_Serialize } from "../../lib/tauri/generated/bindings";

type FolderLook = { Icon: ComponentType<IconProps>; color: string | undefined };

const categoryLooks: Record<FolderCategory, FolderLook> = {
  social: { Icon: UsersIcon, color: "var(--folder-social)" },
  promotions: { Icon: TagIcon, color: "var(--folder-promotions)" },
  updates: { Icon: BellIcon, color: "var(--folder-updates)" },
  forums: { Icon: MessagesIcon, color: "var(--folder-forums)" },
};

/** The icon and color of an inbox category. */
export function categoryLook(category: FolderCategory): FolderLook {
  return categoryLooks[category];
}

/** The icon and color of a category, importance or chat folder, and of a label by its own color. */
export function folderLook(mailbox: Mailbox_Serialize): FolderLook {
  const category = folderCategoryOf(mailbox);
  if (category) {
    return categoryLook(category);
  }
  switch (mailbox.kind.kind) {
    case "important":
      return { Icon: FlagIcon, color: "var(--folder-important)" };
    case "chat":
      return { Icon: MessageIcon, color: undefined };
    default:
      return { Icon: FolderIcon, color: mailbox.color ?? undefined };
  }
}

/** The inline style that colors a folder's icon. */
export function iconStyle(color: string | undefined): CSSProperties | undefined {
  return color ? { color } : undefined;
}
