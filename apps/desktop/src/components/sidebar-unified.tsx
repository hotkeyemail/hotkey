import { SidebarGroup, SidebarMenu, SidebarMenuButton, SidebarMenuItem } from "@hotkey/ui";
import { MailIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { unifiedUnreadQuery } from "../lib/conversations";

/** How many conversations are unread, as a count beside a sidebar entry. Nothing when none. */
export function UnreadCount({ count }: { count: number }) {
  if (count === 0) {
    return null;
  }
  return (
    <span className="nav-count">
      <span aria-hidden="true">{count}</span>
      <span className="sr-only">{`, ${count} unread`}</span>
    </span>
  );
}

/**
 * The entry for every account's Inbox together, above the per-account mailboxes. With one
 * account it would only repeat that account's Inbox, so it appears from the second.
 */
export function SidebarUnified({
  accountCount,
  active,
}: {
  accountCount: number;
  active: boolean;
}) {
  const unread = useQuery({ ...unifiedUnreadQuery(), enabled: accountCount > 1 });
  if (accountCount < 2) {
    return null;
  }
  return (
    <SidebarGroup>
      <nav aria-label="All accounts" className="main-nav">
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton
              render={<Link to="/" search={{ unified: true }} />}
              isActive={active}
            >
              <MailIcon />
              <span>All inboxes</span>
              <UnreadCount count={unread.data ?? 0} />
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </nav>
    </SidebarGroup>
  );
}
