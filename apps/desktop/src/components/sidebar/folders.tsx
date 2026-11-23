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
  MoreHorizontalIcon,
} from "@hotkey/ui/icons";
import { useQueries, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type CSSProperties, type ReactElement, useState } from "react";
import { accountColorValue } from "../../lib/account-profile";
import type { AccountScope } from "../../lib/account-scope";
import { unreadCountOf, unreadCountsQuery } from "../../lib/conversations";
import { folderManagementUnavailable } from "../../lib/folder-actions";
import {
  type FolderNode,
  folderAndDescendants,
  folderTarget,
  folderTree,
  folderUnread,
  isFolderExpanded,
  setFolderExpanded,
} from "../../lib/folders";
import { useAccountStatus } from "../../lib/mail";
import { mailboxesQuery } from "../../lib/mailboxes";
import { anchorBelow, type NativeMenuItem, popUpMenu } from "../../lib/native-menu";
import type {
  Account,
  ExpandedFolder,
  MailboxUnreadCount,
} from "../../lib/tauri/generated/bindings";
import { AccountDot } from "../account-mark";
import { useUiPreferences } from "../ui-preferences";
import { DeleteFolderDialog } from "./delete-folder";
import { NewFolderRow } from "./new-folder";
import { RenameFolderRow } from "./rename-folder";
import { UnreadCount } from "./unread-count";
import type { SidebarView } from "./view-state";

type SidebarFoldersProps = {
  accounts: Account[];
  scope: AccountScope;
  view: SidebarView;
};

/** What the person is doing to a folder right now, if anything. */
type Editing =
  | { kind: "create"; accountId: number | null; parent: string | null }
  | { kind: "rename"; accountId: number; key: string }
  | { kind: "delete"; accountId: number; node: FolderNode };

/**
 * The folders the person made, below the fixed rows. Under All Accounts every account's folders
 * are listed, grouped by account; under one account only its own. The list scrolls on its own
 * and fades into the status text below it. Each folder has a native menu (New subfolder, Rename,
 * Delete); changes ask the provider, so they are offered only for an account that is connected.
 */
export function SidebarFolders({ accounts, scope, view }: SidebarFoldersProps) {
  const listed =
    scope.kind === "account" ? accounts.filter((a) => a.id === scope.accountId) : accounts;
  const mailboxes = useQueries({ queries: listed.map((account) => mailboxesQuery(account.id)) });
  const counts = useQueries({ queries: listed.map((account) => unreadCountsQuery(account.id)) });
  const status = useAccountStatus();
  const { stored } = useUiPreferences();
  const expanded = stored.values.expandedFolders ?? [];
  const [editing, setEditing] = useState<Editing | null>(null);
  const trees = mailboxes.map((query) => folderTree(query.data ?? []));
  const showAccount = scope.kind === "all" && accounts.length > 1;
  const unavailable = (account: Account) =>
    folderManagementUnavailable(
      account.appearance.name,
      account.canOrganize,
      status.data?.accounts.find((item) => item.id === account.id),
    );
  const manageable = listed.filter((account) => unavailable(account) === undefined);
  const addUnavailable =
    manageable.length === 0 ? (listed[0] ? unavailable(listed[0]) : "No account.") : undefined;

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
                disabled={addUnavailable !== undefined}
                onClick={() => setEditing({ kind: "create", accountId: null, parent: null })}
              />
            }
          >
            <FolderAddIcon size={14} />
          </TooltipTrigger>
          <TooltipContent side="right">{addUnavailable ?? "New folder"}</TooltipContent>
        </Tooltip>
      </div>
      <div className="folders-scroll">
        {editing?.kind === "create" && (
          <NewFolderRow
            accounts={manageable}
            parent={editing.parent}
            defaultAccountId={
              editing.accountId ?? (listed.length === 1 ? listed[0]?.id : view.accountId)
            }
            onDone={() => setEditing(null)}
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
                unavailable={unavailable(account)}
                editing={editing}
                setEditing={setEditing}
              />
            ))}
          </SidebarMenu>
        </nav>
      </div>
      {editing?.kind === "delete" && (
        <DeleteFolderDialog
          account={listed.find((account) => account.id === editing.accountId)}
          node={editing.node}
          onClose={() => setEditing(null)}
        />
      )}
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
  /** Why this account's folders cannot be changed now, if they cannot. */
  unavailable: string | undefined;
  editing: Editing | null;
  setEditing: (editing: Editing | null) => void;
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

/** The native menu of a folder. Changes the provider would have to accept are disabled offline. */
function folderMenu(
  node: FolderNode,
  account: Account,
  unavailable: string | undefined,
  setEditing: (editing: Editing | null) => void,
): NativeMenuItem[] {
  const enabled = unavailable === undefined;
  return [
    {
      kind: "item",
      text: "New subfolder",
      enabled,
      action: () => setEditing({ kind: "create", accountId: account.id, parent: node.path }),
    },
    {
      kind: "item",
      text: "Rename",
      enabled,
      action: () => setEditing({ kind: "rename", accountId: account.id, key: node.key }),
    },
    { kind: "separator" },
    {
      kind: "item",
      text: "Delete…",
      enabled,
      action: () => setEditing({ kind: "delete", accountId: account.id, node }),
    },
  ];
}

function FolderItems(props: FolderItemsProps) {
  const { account, nodes, depth, expanded, counts, view, showAccount, unavailable } = props;
  const { editing, setEditing } = props;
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
    const renaming =
      editing?.kind === "rename" && editing.accountId === account.id && editing.key === node.key;
    const openMenu = (anchor?: Element) =>
      void popUpMenu(
        folderMenu(node, account, unavailable, setEditing),
        anchor ? anchorBelow(anchor) : undefined,
      ).catch(() => undefined);
    const row = renaming ? (
      <RenameFolderRow
        account={account}
        node={node}
        depth={depth}
        onDone={() => setEditing(null)}
      />
    ) : (
      // biome-ignore lint/a11y/noStaticElementInteractions: the menu key and right-click open the native menu; the row's own link and buttons are the interactive parts
      <div
        className="folder-row"
        data-active={active || undefined}
        style={{ "--folder-depth": depth, "--folder-color": color } as CSSProperties}
        onContextMenu={(event) => {
          event.preventDefault();
          openMenu();
        }}
      >
        {hasChildren ? (
          <button
            type="button"
            className="folder-toggle"
            aria-expanded={open}
            aria-label={`${open ? "Collapse" : "Expand"} ${node.name}`}
            onClick={() => setFolderExpanded(queryClient, account.id, node.path, !open)}
            onKeyDown={(event) => {
              if (event.key === "ArrowRight" && !open) {
                setFolderExpanded(queryClient, account.id, node.path, true);
              } else if (event.key === "ArrowLeft" && open) {
                setFolderExpanded(queryClient, account.id, node.path, false);
              }
            }}
          >
            {glyph}
          </button>
        ) : (
          <span className="folder-toggle" aria-hidden="true">
            {glyph}
          </span>
        )}
        <SidebarMenuButton
          className="folder-link"
          render={<Link to="/" search={{ account: account.id, ...folderTarget(node) }} />}
          isActive={active}
        >
          <span className="folder-name">{node.name}</span>
          {showAccount && ownColor !== undefined && <AccountDot appearance={account.appearance} />}
          <UnreadCount count={folderUnread(node, (id) => unreadCountOf(counts, id))} />
        </SidebarMenuButton>
        <button
          type="button"
          className="folder-more"
          aria-label={`Actions for ${node.name}`}
          aria-haspopup="menu"
          onClick={(event) => openMenu(event.currentTarget)}
        >
          <MoreHorizontalIcon size={14} />
        </button>
      </div>
    );
    return (
      <SidebarMenuItem key={node.key}>
        {showAccount && !renaming ? (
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
