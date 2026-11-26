import { SidebarGroup, SidebarMenu, SidebarMenuButton, SidebarMenuItem } from "@hotkey/ui";
import { useQueries, useQuery } from "@tanstack/react-query";
import { Link, linkOptions, useNavigate } from "@tanstack/react-router";
import { Fragment } from "react";
import type { AccountScope } from "../../lib/account-scope";
import {
  type UnifiedRole,
  unifiedUnreadQuery,
  unreadCountOf,
  unreadCountsQuery,
} from "../../lib/conversations";
import { mailboxesQuery, showsUnreadCount } from "../../lib/mailboxes";
import { isContextMenuKey, type NativeMenuItem, popUpMenu } from "../../lib/native-menu";
import type { Account, MailboxRole } from "../../lib/tauri/generated/bindings";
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
  const navigate = useNavigate();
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
            const mailboxTarget = linkOptions({
              to: "/",
              search:
                scope.kind === "all" && merged
                  ? merged === "inbox"
                    ? {}
                    : { unified: merged }
                  : { account: single?.id, mailbox: role === "inbox" ? undefined : mailbox?.id },
            });
            const target =
              role === "drafts"
                ? linkOptions({ to: "/drafts", search: { account: draftsAccount } })
                : mailboxTarget;

            function openMenu(anchor?: HTMLElement) {
              const items: NativeMenuItem[] = [
                { kind: "item", text: "Open", action: () => void navigate(target) },
              ];
              if (role !== "drafts") {
                items.push({
                  kind: "item",
                  text: "Show unread",
                  action: () =>
                    void navigate({
                      ...mailboxTarget,
                      search: { ...mailboxTarget.search, unread: true },
                    }),
                });
              }
              void popUpMenu(items, anchor).catch(() => undefined);
            }

            let active: boolean;
            let unread = 0;
            if (role === "drafts") {
              active = view.inDrafts;
            } else if (scope.kind === "all" && merged) {
              active = view.unified === merged;
            } else if (role === "inbox") {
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
              active = view.inInbox && mailbox !== undefined && view.mailboxId === mailbox.id;
              unread = unreadCountOf(singleCounts, mailbox?.id);
            }
            return (
              <Fragment key={role}>
                <SidebarMenuItem>
                  <SidebarMenuButton
                    render={<Link {...target} />}
                    isActive={active}
                    onContextMenu={(event) => {
                      event.preventDefault();
                      openMenu();
                    }}
                    onKeyDown={(event) => {
                      if (isContextMenuKey(event)) {
                        event.preventDefault();
                        openMenu(event.currentTarget);
                      }
                    }}
                  >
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
