import {
  SidebarGroup,
  SidebarGroupLabel,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@hotkey/ui";
import {
  ArchiveIcon,
  DraftIcon,
  FolderIcon,
  type IconProps,
  InboxIcon,
  MailIcon,
  SentIcon,
  SpamIcon,
  StarIcon,
  TrashIcon,
} from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import type { ComponentType } from "react";
import { unreadCountOf, unreadCountsQuery } from "../../lib/conversations";
import {
  mailboxesQuery,
  mailboxNavigation,
  mailboxTitle,
  showsUnreadCount,
} from "../../lib/mailboxes";
import type { Account, MailboxRole } from "../../lib/tauri/generated/bindings";
import { UnreadCount } from "./unread-count";

// Exhaustive so a new role must choose its icon. The Inbox has no entry of its own in
// this list, but the record keeps the choice in one place.
const roleIcons: Record<MailboxRole, ComponentType<IconProps>> = {
  inbox: InboxIcon,
  starred: StarIcon,
  sent: SentIcon,
  drafts: DraftIcon,
  archive: ArchiveIcon,
  all: MailIcon,
  trash: TrashIcon,
  spam: SpamIcon,
};

type SidebarMailboxesProps = {
  account: Account | undefined;
  /** The mailbox being shown; the Inbox when there is none. */
  mailboxId: number | undefined;
  inInbox: boolean;
  inDrafts: boolean;
};

/**
 * The account's mailboxes as navigation: the Inbox, then the mailboxes with a fixed role
 * the account has and its stored drafts, then its own labels or folders. Rust lists them;
 * nothing is invented for roles an account lacks.
 */
export function SidebarMailboxes({ account, mailboxId, inInbox, inDrafts }: SidebarMailboxesProps) {
  const accountId = account?.id;
  const query = useQuery({
    ...mailboxesQuery(accountId ?? 0),
    enabled: accountId !== undefined,
  });
  const { places, labels } = mailboxNavigation(query.data ?? []);
  // Refreshed with the account's other snapshots whenever its mail changes.
  const unreadCounts = useQuery({
    ...unreadCountsQuery(accountId ?? 0),
    enabled: accountId !== undefined,
  }).data;
  const inboxId = query.data?.find((mailbox) => mailbox.role === "inbox")?.id;
  const labelsHeading = account?.supportsLabels ? "Labels" : "Folders";
  const showing = (id: number | undefined) => inInbox && mailboxId === id;

  return (
    <>
      <SidebarGroup>
        <nav aria-label="Main navigation" className="main-nav">
          <SidebarMenu>
            <SidebarMenuItem>
              <SidebarMenuButton
                render={<Link to="/" search={{ account: accountId }} />}
                isActive={showing(undefined)}
              >
                <InboxIcon />
                <span>Inbox</span>
                <UnreadCount count={unreadCountOf(unreadCounts, inboxId)} />
              </SidebarMenuButton>
            </SidebarMenuItem>
            {places.map((place) => {
              if (place.kind === "drafts") {
                return (
                  <SidebarMenuItem key="drafts">
                    <SidebarMenuButton
                      render={<Link to="/drafts" search={{ account: accountId }} />}
                      isActive={inDrafts}
                    >
                      <DraftIcon />
                      <span>Drafts</span>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                );
              }
              const { mailbox } = place;
              const Icon = mailbox.role ? roleIcons[mailbox.role] : FolderIcon;
              return (
                <SidebarMenuItem key={mailbox.id}>
                  <SidebarMenuButton
                    render={<Link to="/" search={{ account: accountId, mailbox: mailbox.id }} />}
                    isActive={showing(mailbox.id)}
                  >
                    <Icon />
                    <span>{mailboxTitle(mailbox)}</span>
                    {showsUnreadCount(mailbox.role) && (
                      <UnreadCount count={unreadCountOf(unreadCounts, mailbox.id)} />
                    )}
                  </SidebarMenuButton>
                </SidebarMenuItem>
              );
            })}
          </SidebarMenu>
        </nav>
        {query.isError && <p className="nav-note">Mailboxes could not be loaded.</p>}
      </SidebarGroup>
      {labels.length > 0 && (
        <SidebarGroup className="label-section">
          <SidebarGroupLabel className="section-label">{labelsHeading}</SidebarGroupLabel>
          <nav aria-label={labelsHeading}>
            <SidebarMenu>
              {labels.map((label) => (
                <SidebarMenuItem key={label.id}>
                  <SidebarMenuButton
                    render={<Link to="/" search={{ account: accountId, mailbox: label.id }} />}
                    isActive={showing(label.id)}
                  >
                    <FolderIcon />
                    <span>{label.name}</span>
                    <UnreadCount count={unreadCountOf(unreadCounts, label.id)} />
                  </SidebarMenuButton>
                </SidebarMenuItem>
              ))}
            </SidebarMenu>
          </nav>
        </SidebarGroup>
      )}
    </>
  );
}
