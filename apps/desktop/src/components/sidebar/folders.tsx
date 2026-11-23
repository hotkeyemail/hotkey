import {
  Button,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@hotkey/ui";
import {
  Folder2FillIcon,
  Folder2LineIcon,
  FolderAddIcon,
  FolderOpenLineIcon,
} from "@hotkey/ui/icons";
import { useQueries, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type CSSProperties, type ReactElement, useState } from "react";
import { accountColorValue } from "../../lib/account-profile";
import type { AccountScope } from "../../lib/account-scope";
import { unreadCountOf, unreadCountsQuery } from "../../lib/conversations";
import {
  type FolderNode,
  folderAndDescendants,
  folderTarget,
  folderTree,
  folderUnread,
  isFolderExpanded,
  setFolderExpanded,
} from "../../lib/folders";
import { mailboxesQuery } from "../../lib/mailboxes";
import type {
  Account,
  ExpandedFolder,
  MailboxUnreadCount,
} from "../../lib/tauri/generated/bindings";
import { AccountDot } from "../account-mark";
import { useUiPreferences } from "../ui-preferences";
import { NewFolderRow } from "./new-folder";
import { UnreadCount } from "./unread-count";
import type { SidebarView } from "./view-state";

type SidebarFoldersProps = {
  accounts: Account[];
  scope: AccountScope;
  view: SidebarView;
};

/**
 * The folders the person made, below the fixed rows. Under All Accounts every account's folders
 * are listed, grouped by account; under one account only its own. The list scrolls on its own
 * and fades into the status text below it.
 */
export function SidebarFolders({ accounts, scope, view }: SidebarFoldersProps) {
  const listed =
    scope.kind === "account" ? accounts.filter((a) => a.id === scope.accountId) : accounts;
  const mailboxes = useQueries({ queries: listed.map((account) => mailboxesQuery(account.id)) });
  const counts = useQueries({ queries: listed.map((account) => unreadCountsQuery(account.id)) });
  const { stored } = useUiPreferences();
  const expanded = stored.values.expandedFolders ?? [];
  const [creating, setCreating] = useState<{ parent: string | null } | null>(null);
  const trees = mailboxes.map((query) => folderTree(query.data ?? []));
  const showAccount = scope.kind === "all" && accounts.length > 1;

  return (
    <section className="sidebar-folders" aria-label="Folders">
      <div className="folders-heading">
        <span className="section-label">Folders</span>
        <Tooltip>
          <TooltipTrigger
            render={
              <Button
                variant="ghost"
                size="icon-xs"
                className="folders-add"
                aria-label="New folder"
                onClick={() => setCreating({ parent: null })}
              />
            }
          >
            <FolderAddIcon size={14} />
          </TooltipTrigger>
          <TooltipContent side="right">New folder</TooltipContent>
        </Tooltip>
      </div>
      <div className="folders-scroll">
        {creating && (
          <NewFolderRow
            accounts={listed}
            parent={creating.parent}
            defaultAccountId={listed.length === 1 ? listed[0]?.id : view.accountId}
            onDone={() => setCreating(null)}
          />
        )}
        <nav aria-label="Folders">
          <SidebarMenu>
            {listed.map((account, index) => (
              <FolderItems
                key={account.id}
                account={account}
                nodes={trees[index] ?? []}
                depth={0}
                expanded={expanded}
                counts={counts[index]?.data}
                view={view}
                showAccount={showAccount}
              />
            ))}
          </SidebarMenu>
        </nav>
      </div>
    </section>
  );
}

type FolderItemsProps = {
  account: Account;
  nodes: FolderNode[];
  depth: number;
  expanded: readonly ExpandedFolder[];
  counts: MailboxUnreadCount[] | undefined;
  view: SidebarView;
  showAccount: boolean;
};

/** Whether the folder on screen is this one or lies below it, so its parents stay open. */
function holdsCurrentView(node: FolderNode, accountId: number, view: SidebarView): boolean {
  return (
    view.accountId === accountId &&
    folderAndDescendants(node).some((candidate) =>
      candidate.mailbox
        ? view.mailboxId === candidate.mailbox.id
        : view.folder?.toLowerCase() === candidate.key,
    )
  );
}

function FolderItems(props: FolderItemsProps) {
  const { account, nodes, depth, expanded, counts, view, showAccount } = props;
  const queryClient = useQueryClient();
  return nodes.map((node) => {
    const hasChildren = node.children.length > 0;
    const open =
      hasChildren &&
      (isFolderExpanded(expanded, account.id, node.key) ||
        holdsCurrentView(node, account.id, view));
    const active =
      view.inInbox &&
      view.accountId === account.id &&
      (node.mailbox ? view.mailboxId === node.mailbox.id : view.folder?.toLowerCase() === node.key);
    // The label's own color wins; without one the account's color tells the accounts apart.
    const ownColor = node.mailbox?.color ?? undefined;
    const color = ownColor ?? accountColorValue(account.appearance.color);
    const glyph = hasChildren ? (
      open ? (
        <FolderOpenLineIcon key="open" size={15} className="folder-glyph" />
      ) : (
        <Folder2FillIcon key="closed" size={15} className="folder-glyph" />
      )
    ) : (
      <Folder2LineIcon key="leaf" size={15} className="folder-glyph" />
    );
    const row = (
      <div
        className="folder-row"
        data-active={active || undefined}
        style={{ "--folder-depth": depth, "--folder-color": color } as CSSProperties}
      >
        {hasChildren ? (
          <button
            type="button"
            className="folder-toggle"
            aria-expanded={open}
            aria-label={`${open ? "Collapse" : "Expand"} ${node.name}`}
            onClick={() => setFolderExpanded(queryClient, account.id, node.path, !open)}
          >
            {glyph}
          </button>
        ) : (
          <span className="folder-toggle" aria-hidden="true">
            {glyph}
          </span>
        )}
        <SidebarMenuButton
          render={<Link to="/" search={{ account: account.id, ...folderTarget(node) }} />}
          isActive={active}
        >
          <span className="folder-name">{node.name}</span>
          {showAccount && ownColor !== undefined && <AccountDot appearance={account.appearance} />}
          <UnreadCount count={folderUnread(node, (id) => unreadCountOf(counts, id))} />
        </SidebarMenuButton>
      </div>
    );
    return (
      <SidebarMenuItem key={node.key}>
        {showAccount ? (
          <Tooltip>
            <TooltipTrigger render={row as ReactElement} />
            <TooltipContent side="right">{account.appearance.name}</TooltipContent>
          </Tooltip>
        ) : (
          row
        )}
        {hasChildren && (
          <div className="folder-collapse" data-open={open}>
            <SidebarMenu className="folder-children" inert={!open}>
              <FolderItems {...props} nodes={node.children} depth={depth + 1} />
            </SidebarMenu>
          </div>
        )}
      </SidebarMenuItem>
    );
  });
}
