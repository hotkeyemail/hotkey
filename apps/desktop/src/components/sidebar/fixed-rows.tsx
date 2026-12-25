import { SidebarGroup, SidebarMenu, SidebarMenuButton, SidebarMenuItem } from "@hotkey/ui";
import { useQueries, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Fragment } from "react";
import type { AccountScope } from "../../lib/account-scope";
import {
  type UnifiedRole,
  unifiedUnreadQuery,
  unreadCountOf,
  unreadCountsQuery,
} from "../../lib/conversations";
import { mergedRoleOf } from "../../lib/current-view";
import { mailboxesQuery, showsUnreadCount } from "../../lib/mailboxes";
import type { Account, MailboxRole } from "../../lib/tauri/generated/bindings";
import { SidebarOutboxRow } from "./outbox-row";
import { SidebarRemindersRow } from "./reminders-row";
import { type FixedRole, fixedRoles, rows } from "./role-icons";
import { UnreadCount } from "./unread-count";
import type { SidebarView } from "./view-state";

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
              active = view.list !== null && mergedRoleOf(view.list) === merged;
            } else if (role === "inbox") {
              link = <Link to="/" search={{ account: single?.id }} />;
              active =
                view.list?.kind === "mailbox" &&
                view.list.mailboxId === undefined &&
                view.list.accountId === single?.id;
              unread = unreadCountOf(
                singleCounts,
                singleMailboxes?.find((candidate) => candidate.role === "inbox")?.id,
              );
            } else {
              link = <Link to="/" search={{ account: single?.id, mailbox: mailbox?.id }} />;
              active =
                mailbox !== undefined &&
                view.list?.kind === "mailbox" &&
                view.list.accountId === single?.id &&
                view.list.mailboxId === mailbox.id;
              unread = unreadCountOf(singleCounts, mailbox?.id);
            }
            return (
              <Fragment key={role}>
                <SidebarMenuItem>
                  <SidebarMenuButton render={link} isActive={active}>
                    <Icon className={role === "trash" ? "system-trash-icon" : undefined} />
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
                {role === "inbox" && <SidebarRemindersRow view={view} />}
                {role === "drafts" && (
                  <SidebarOutboxRow
                    accountIds={listed.map(({ id }) => id)}
                    accountId={single?.id}
                    active={view.inOutbox}
                  />
                )}
              </Fragment>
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
