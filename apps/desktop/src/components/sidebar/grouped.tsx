import { SidebarGroup, SidebarMenu, SidebarMenuButton, SidebarMenuItem } from "@hotkey/ui";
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
import { useQueries, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import type { ComponentType } from "react";
import { type UnifiedRole, unifiedUnreadQuery } from "../../lib/conversations";
import { categoryTitles, type FolderCategory, mergedCategories } from "../../lib/folders";
import { mailboxesQuery, showsUnreadCount, unifiedTitle } from "../../lib/mailboxes";
import type { Account } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";
import { categoryLook, iconStyle } from "./folder-icons";
import { UnreadCount } from "./unread-count";

// Exhaustive so a new merged role must choose its icon.
const roleIcons: Record<UnifiedRole, ComponentType<IconProps>> = {
  inbox: InboxIcon,
  starred: StarIcon,
  sent: SentIcon,
  archive: ArchiveIcon,
  spam: SpamIcon,
  trash: TrashIcon,
};

/** The merged roles in the order the sidebar lists them, as the per-account layout does. */
const groupedRoles: readonly UnifiedRole[] = [
  "inbox",
  "starred",
  "sent",
  "archive",
  "spam",
  "trash",
];

function GroupedRole({
  role,
  active,
  accountCount,
}: {
  role: UnifiedRole;
  active: boolean;
  accountCount: number;
}) {
  const unread = useQuery({
    ...unifiedUnreadQuery(role),
    enabled: accountCount > 0 && showsUnreadCount(role),
  });
  const Icon = roleIcons[role];
  return (
    <SidebarMenuItem>
      <SidebarMenuButton render={<Link to="/" search={{ unified: role }} />} isActive={active}>
        <Icon />
        <span>{role === "inbox" ? "Inbox" : unifiedTitle(role)}</span>
        {showsUnreadCount(role) && <UnreadCount count={unread.data ?? 0} />}
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}

/** An inbox category merged across the accounts that have it. It shows no unread count. */
function GroupedCategory({ category, active }: { category: FolderCategory; active: boolean }) {
  const { Icon, color } = categoryLook(category);
  return (
    <SidebarMenuItem>
      <SidebarMenuButton render={<Link to="/" search={{ category }} />} isActive={active}>
        <Icon style={iconStyle(color)} />
        <span>{categoryTitles[category]}</span>
      </SidebarMenuButton>
    </SidebarMenuItem>
  );
}

type GroupedProps = {
  accounts: Account[];
  /** The merged role on screen, if the view is one. */
  activeRole: UnifiedRole | undefined;
  /** The merged inbox category on screen, if the view is one. */
  activeCategory: FolderCategory | undefined;
  /** The account Drafts belongs to: drafts are kept per account. */
  viewedAccount: Account | undefined;
  address: string | undefined;
  inDrafts: boolean;
};

/**
 * Every account's mail as one set of folders. Each folder merges its role across accounts, so
 * only roles some account has are listed; Drafts stays with the viewed account because drafts
 * are kept per account. Labels and folders of one account live in the by-account layout.
 */
export function SidebarGrouped({
  accounts,
  activeRole,
  activeCategory,
  viewedAccount,
  address,
  inDrafts,
}: GroupedProps) {
  const mailboxes = useQueries({
    queries: accounts.map((account) => mailboxesQuery(account.id)),
  });
  const { stored } = useUiPreferences();
  const categories = mergedCategories(
    accounts.flatMap((account, index) => {
      const data = mailboxes[index]?.data;
      return data ? [{ accountId: account.id, mailboxes: data }] : [];
    }),
    stored.values.labelVisibility ?? [],
  );
  const available = (role: UnifiedRole) =>
    role === "inbox" ||
    mailboxes.some((query) => query.data?.some((mailbox) => mailbox.role === role));
  return (
    <SidebarGroup>
      <nav aria-label="All accounts" className="main-nav">
        <SidebarMenu>
          {groupedRoles.filter(available).map((role) => (
            <GroupedRole
              key={role}
              role={role}
              active={activeRole === role}
              accountCount={accounts.length}
            />
          ))}
          {categories.map((category) => (
            <GroupedCategory
              key={category}
              category={category}
              active={activeCategory === category}
            />
          ))}
          {viewedAccount && (
            <SidebarMenuItem>
              <SidebarMenuButton
                render={<Link to="/drafts" search={{ account: viewedAccount.id }} />}
                isActive={inDrafts}
              >
                <DraftIcon />
                <span>Drafts</span>
                <span
                  className="nav-note-inline"
                  title={`Drafts of ${address ?? viewedAccount.label}`}
                >
                  {address ?? viewedAccount.label}
                </span>
              </SidebarMenuButton>
            </SidebarMenuItem>
          )}
        </SidebarMenu>
      </nav>
    </SidebarGroup>
  );
}
