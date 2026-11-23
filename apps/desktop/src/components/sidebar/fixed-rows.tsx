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
import type { AccountScope } from "../../lib/account-scope";
import {
  type UnifiedRole,
  unifiedUnreadQuery,
  unreadCountOf,
  unreadCountsQuery,
} from "../../lib/conversations";
import { mailboxesQuery, showsUnreadCount } from "../../lib/mailboxes";
import type { Account, MailboxRole } from "../../lib/tauri/generated/bindings";
import { UnreadCount } from "./unread-count";
import type { SidebarView } from "./view-state";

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
const rows: Record<FixedRole, { title: string; Icon: ComponentType<IconProps> }> = {
  inbox: { title: "Inbox", Icon: InboxIcon },
  starred: { title: "Starred", Icon: StarIcon },
  drafts: { title: "Drafts", Icon: DraftIcon },
  sent: { title: "Sent", Icon: SentIcon },
  archive: { title: "Archive", Icon: ArchiveIcon },
  spam: { title: "Spam", Icon: SpamIcon },
  trash: { title: "Trash", Icon: TrashIcon },
};

/** Whether a role is one of the merged lists Rust offers across accounts. */
function mergedRole(role: FixedRole): UnifiedRole | undefined {
  return role === "drafts" ? undefined : role;
}

type FixedRowsProps = {
  accounts: Account[];
  scope: AccountScope;
  view: SidebarView;
};

/**
 * The basic folders every provider has: Inbox, Starred, Drafts, Sent, Archive, Spam and Trash.
 * Under All Accounts a row lists that role from every account; under one account it lists that
 * account's own mailbox. A row is hidden only when none of the listed accounts has the role.
 */
export function SidebarFixedRows({ accounts, scope, view }: FixedRowsProps) {
  const listed =
    scope.kind === "account" ? accounts.filter((a) => a.id === scope.accountId) : accounts;
  const mailboxes = useQueries({ queries: listed.map((account) => mailboxesQuery(account.id)) });
  const counts = useQueries({ queries: listed.map((account) => unreadCountsQuery(account.id)) });
  const hasRole = (role: MailboxRole) =>
    mailboxes.some((query) => query.data?.some((mailbox) => mailbox.role === role));
  const single = scope.kind === "account" ? listed[0] : undefined;
  const singleMailboxes = single ? mailboxes[0]?.data : undefined;
  const singleCounts = single ? counts[0]?.data : undefined;
  // Drafts are kept per account, so under All Accounts they open the account last viewed.
  const draftsAccount = single?.id ?? view.accountId ?? accounts[0]?.id;

  return (
    <SidebarGroup>
      <nav aria-label="Main navigation" className="main-nav">
        <SidebarMenu>
          {fixedRoles.map((role) => {
            if (role !== "inbox" && role !== "drafts" && !hasRole(role)) {
              return null;
            }
            const { title, Icon } = rows[role];
            const merged = mergedRole(role);
            const mailbox = singleMailboxes?.find((candidate) => candidate.role === role);
            let link: React.ReactElement;
            let active: boolean;
            let unread = 0;
            if (role === "drafts") {
              link = <Link to="/drafts" search={{ account: draftsAccount }} />;
              active = view.inDrafts;
            } else if (scope.kind === "all" && merged) {
              link = <Link to="/" search={merged === "inbox" ? {} : { unified: merged }} />;
              active = view.unified === merged;
            } else if (role === "inbox") {
              link = <Link to="/" search={{ account: single?.id }} />;
              active =
                view.inInbox &&
                view.unified === undefined &&
                view.category === undefined &&
                view.folder === undefined &&
                view.mailboxId === undefined &&
                view.accountId === single?.id;
              unread = unreadCountOf(
                singleCounts,
                singleMailboxes?.find((candidate) => candidate.role === "inbox")?.id,
              );
            } else {
              link = <Link to="/" search={{ account: single?.id, mailbox: mailbox?.id }} />;
              active = view.inInbox && mailbox !== undefined && view.mailboxId === mailbox.id;
              unread = unreadCountOf(singleCounts, mailbox?.id);
            }
            return (
              <SidebarMenuItem key={role}>
                <SidebarMenuButton render={link} isActive={active}>
                  <Icon />
                  <span>{title}</span>
                  {role !== "drafts" &&
                    showsUnreadCount(role) &&
                    (scope.kind === "all" && merged ? (
                      <MergedUnread role={merged} />
                    ) : (
                      <UnreadCount count={unread} />
                    ))}
                </SidebarMenuButton>
              </SidebarMenuItem>
            );
          })}
        </SidebarMenu>
      </nav>
    </SidebarGroup>
  );
}

/** Conversations with unread mail in a role across every account. */
function MergedUnread({ role }: { role: UnifiedRole }) {
  const unread = useQuery(unifiedUnreadQuery(role));
  return <UnreadCount count={unread.data ?? 0} />;
}
