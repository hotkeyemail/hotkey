import {
  SidebarGroup,
  SidebarGroupLabel,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@hotkey/ui";
import {
  ArchiveIcon,
  ChevronRightIcon,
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
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ComponentType, useMemo } from "react";
import { unreadCountOf, unreadCountsQuery } from "../../lib/conversations";
import {
  type FolderNode,
  folderAndDescendants,
  folderTarget,
  folderTree,
  folderUnread,
  isFolderExpanded,
  setFolderExpanded,
  systemFolders,
  systemFolderTitle,
  visibilityChoices,
} from "../../lib/folders";
import {
  mailboxesQuery,
  mailboxNavigation,
  mailboxTitle,
  showsUnreadCount,
} from "../../lib/mailboxes";
import type { Account, MailboxRole, MailboxUnreadCount } from "../../lib/tauri/generated/bindings";
import { useUiPreferences } from "../ui-preferences";
import { folderLook, iconStyle } from "./folder-icons";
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
  /** The folder being shown by path, when it has no mailbox of its own. */
  folder: string | undefined;
  inInbox: boolean;
  inDrafts: boolean;
};

/**
 * The account's mailboxes as navigation: the Inbox, then the mailboxes with a fixed role the
 * account has and its stored drafts, then its inbox categories, then its own labels as a tree of
 * folders. Rust lists them; nothing is invented for roles an account lacks.
 */
export function SidebarMailboxes({
  account,
  mailboxId,
  folder,
  inInbox,
  inDrafts,
}: SidebarMailboxesProps) {
  const accountId = account?.id;
  const query = useQuery({
    ...mailboxesQuery(accountId ?? 0),
    enabled: accountId !== undefined,
  });
  const { places } = mailboxNavigation(query.data ?? []);
  const { stored } = useUiPreferences();
  const choices = useMemo(
    () => visibilityChoices(stored.values.labelVisibility ?? [], accountId ?? 0),
    [stored.values.labelVisibility, accountId],
  );
  const mailboxes = query.data;
  const categories = useMemo(() => systemFolders(mailboxes ?? [], choices), [mailboxes, choices]);
  const tree = useMemo(() => folderTree(mailboxes ?? [], choices), [mailboxes, choices]);
  // Refreshed with the account's other snapshots whenever its mail changes.
  const unreadCounts = useQuery({
    ...unreadCountsQuery(accountId ?? 0),
    enabled: accountId !== undefined,
  }).data;
  const inboxId = query.data?.find((mailbox) => mailbox.role === "inbox")?.id;
  const labelsHeading = account?.supportsLabels ? "Labels" : "Folders";
  const showing = (id: number | undefined) => inInbox && folder === undefined && mailboxId === id;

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
            {categories.map((category) => {
              const { Icon, color } = folderLook(category);
              return (
                <SidebarMenuItem key={category.id}>
                  <SidebarMenuButton
                    render={<Link to="/" search={{ account: accountId, mailbox: category.id }} />}
                    isActive={showing(category.id)}
                  >
                    <Icon style={iconStyle(color)} />
                    <span>{systemFolderTitle(category)}</span>
                  </SidebarMenuButton>
                </SidebarMenuItem>
              );
            })}
          </SidebarMenu>
        </nav>
        {query.isError && <p className="nav-note">Mailboxes could not be loaded.</p>}
      </SidebarGroup>
      {tree.length > 0 && accountId !== undefined && (
        <SidebarGroup className="label-section">
          <SidebarGroupLabel className="section-label">{labelsHeading}</SidebarGroupLabel>
          <nav aria-label={labelsHeading}>
            <SidebarMenu>
              <FolderItems
                nodes={tree}
                depth={0}
                accountId={accountId}
                expanded={stored.values.expandedFolders ?? []}
                unreadCounts={unreadCounts}
                showing={showing}
                folder={inInbox && mailboxId === undefined ? folder : undefined}
              />
            </SidebarMenu>
          </nav>
        </SidebarGroup>
      )}
    </>
  );
}

type FolderItemsProps = {
  nodes: FolderNode[];
  depth: number;
  accountId: number;
  expanded: readonly { accountId: number; path: string }[];
  unreadCounts: MailboxUnreadCount[] | undefined;
  /** Whether the label with this ID is the view on screen. */
  showing: (mailboxId: number | undefined) => boolean;
  /** The folder on screen that has no label of its own. */
  folder: string | undefined;
};

/** Whether the folder on screen is this one or lies below it, so its parents stay open. */
function holdsCurrentView(node: FolderNode, props: FolderItemsProps): boolean {
  return folderAndDescendants(node).some((candidate) =>
    candidate.mailbox
      ? props.showing(candidate.mailbox.id)
      : props.folder?.toLowerCase() === candidate.key,
  );
}

function FolderItems(props: FolderItemsProps) {
  const { nodes, depth, accountId, expanded, unreadCounts, showing, folder } = props;
  const queryClient = useQueryClient();
  return nodes.map((node) => {
    const hasChildren = node.children.length > 0;
    const open =
      hasChildren &&
      (isFolderExpanded(expanded, accountId, node.key) || holdsCurrentView(node, props));
    const target = folderTarget(node);
    const active = node.mailbox ? showing(node.mailbox.id) : folder?.toLowerCase() === node.key;
    const { Icon, color } = node.mailbox
      ? folderLook(node.mailbox)
      : { Icon: FolderIcon, color: undefined };
    return (
      <SidebarMenuItem key={node.key}>
        <div className="folder-row" style={{ "--folder-depth": depth } as React.CSSProperties}>
          {hasChildren ? (
            <button
              type="button"
              className="folder-toggle"
              aria-expanded={open}
              aria-label={`${open ? "Collapse" : "Expand"} ${node.name}`}
              onClick={() => setFolderExpanded(queryClient, accountId, node.path, !open)}
            >
              <ChevronRightIcon
                size={12}
                className={open ? "folder-chevron open" : "folder-chevron"}
              />
            </button>
          ) : (
            <span className="folder-toggle" aria-hidden="true" />
          )}
          <SidebarMenuButton
            render={<Link to="/" search={{ account: accountId, ...target }} />}
            isActive={active}
          >
            <Icon style={iconStyle(color)} />
            <span>{node.name}</span>
            <UnreadCount count={folderUnread(node, (id) => unreadCountOf(unreadCounts, id))} />
          </SidebarMenuButton>
        </div>
        {open && (
          <SidebarMenu className="folder-children">
            <FolderItems {...props} nodes={node.children} depth={depth + 1} />
          </SidebarMenu>
        )}
      </SidebarMenuItem>
    );
  });
}
