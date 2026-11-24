import {
  ArchiveIcon,
  DraftIcon,
  type IconProps,
  InboxIcon,
  SentIcon,
  SpamIcon,
  StarIcon,
  TrashIcon,
} from "@hotkey/ui/icons";
import type { ComponentType } from "react";

/** The rows every provider shows, in the order they are listed. */
export const fixedRoles = [
  "inbox",
  "starred",
  "drafts",
  "sent",
  "archive",
  "spam",
  "trash",
] as const;
export type FixedRole = (typeof fixedRoles)[number];

// Exhaustive so a new row must choose its icon and title.
export const rows: Record<FixedRole, { title: string; Icon: ComponentType<IconProps> }> = {
  inbox: { title: "Inbox", Icon: InboxIcon },
  starred: { title: "Starred", Icon: StarIcon },
  drafts: { title: "Drafts", Icon: DraftIcon },
  sent: { title: "Sent", Icon: SentIcon },
  archive: { title: "Archive", Icon: ArchiveIcon },
  spam: { title: "Spam", Icon: SpamIcon },
  trash: { title: "Trash", Icon: TrashIcon },
};

/** The icon of a mailbox role, when the sidebar's fixed rows have one. */
export function roleIcon(role: string | null | undefined): ComponentType<IconProps> | undefined {
  return fixedRoles.find((candidate) => candidate === role)
    ? rows[role as FixedRole].Icon
    : undefined;
}
