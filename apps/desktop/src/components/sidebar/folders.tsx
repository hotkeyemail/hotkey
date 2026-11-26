import {
  Button,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@hotkey/ui";
import { Folder2FillIcon, FolderAddFillIcon, FolderOpenFillIcon } from "@hotkey/ui/icons";
import { useQueries, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type CSSProperties, type ReactElement, useEffect, useRef, useState } from "react";
import { accountColorValue } from "../../lib/account-profile";
import type { AccountScope } from "../../lib/account-scope";
import { unreadCountOf, unreadCountsQuery } from "../../lib/conversations";
import { folderManagementUnavailable } from "../../lib/folder-actions";
import {
  type FolderNode,
  folderTarget,
  folderTree,
  folderUnread,
  isFolderExpanded,
  setFolderExpanded,
} from "../../lib/folders";
import { mailboxesQuery } from "../../lib/mailboxes";
import { type NativeMenuItem, popUpMenu } from "../../lib/native-menu";
import type {
  Account,
  ExpandedFolder,
  MailboxUnreadCount,
} from "../../lib/tauri/generated/bindings";
import { useAccountStatus } from "../accounts/hooks/use-account-status";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { DeleteFolderDialog } from "./delete-folder";
import { FolderNameDialog } from "./folder-name-dialog";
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
  | { kind: "rename"; accountId: number; node: FolderNode }
  | { kind: "delete"; accountId: number; node: FolderNode };

/**
 * The folders the person made, below the fixed rows. Under All Accounts every account's folders
 * are listed, grouped by account; under one account only its own. The list scrolls on its own
 * and fades out at its foot. Each folder has a native menu, opened by right-click, Shift+F10 or
 * the menu key; changes ask the provider, so they are offered only for an account that is
 * connected.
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
  const queryClient = useQueryClient();
  // Reveal each viewed target once, after its mailbox data is available. Later manual
  // collapses stay in force until the person opens a different target.
  const revealed = useRef<{ target: string; done: boolean } | null>(null);
  useEffect(() => {
    const target = JSON.stringify([view.inInbox, view.accountId, view.mailboxId, view.folder]);
    if (revealed.current?.target !== target) {
      revealed.current = { target, done: false };
    }
    if (revealed.current.done) {
      return;
    }
    const index = listed.findIndex((account) => account.id === view.accountId);
    if (index < 0 || !mailboxes[index]?.isSuccess || mailboxes[index]?.isFetching) {
      return;
    }
    const account = listed[index];
    if (!account) {
      return;
    }
    const ancestors = ancestorsOfView(trees[index] ?? [], account.id, view);
    if (ancestors === null) {
      return;
    }
    revealed.current.done = true;
    for (const ancestor of ancestors) {
      setFolderExpanded(queryClient, account.id, ancestor.path, true);
    }
  }, [listed, mailboxes, queryClient, trees, view]);
  const renaming =
    editing?.kind === "rename"
      ? listed.find((account) => account.id === editing.accountId)
      : undefined;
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
            <FolderAddFillIcon size={14} />
          </TooltipTrigger>
          <TooltipContent side="right">{addUnavailable ?? "New folder"}</TooltipContent>
        </Tooltip>
      </div>
      <div className="folders-scroll">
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
      {editing?.kind === "create" && manageable.length > 0 && (
        <FolderNameDialog
          key={`create:${editing.accountId ?? "all"}:${editing.parent ?? "root"}`}
          kind="create"
          accounts={manageable}
          parent={editing.parent}
          defaultAccountId={
            editing.accountId ?? (listed.length === 1 ? listed[0]?.id : view.accountId)
          }
          onClose={() => setEditing(null)}
        />
      )}
      {editing?.kind === "rename" && renaming && (
        <FolderNameDialog
          kind="rename"
          account={renaming}
          node={editing.node}
          onClose={() => setEditing(null)}
        />
      )}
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

/** The folders above the one on screen, outermost first, for the account that holds it. */
export function ancestorsOfView(
  nodes: FolderNode[],
  accountId: number,
  view: SidebarView,
): FolderNode[] | null {
  if (view.accountId !== accountId || !view.inInbox) {
    return null;
  }
  const isViewed = (node: FolderNode) =>
    node.mailbox ? view.mailboxId === node.mailbox.id : view.folder?.toLowerCase() === node.key;
  const search = (level: FolderNode[], above: FolderNode[]): FolderNode[] | null => {
    for (const node of level) {
      if (isViewed(node)) {
        return above;
      }
      const found = search(node.children, [...above, node]);
      if (found) {
        return found;
      }
    }
    return null;
  };
  return search(nodes, []);
}

/** The native menu of a folder. Changes the provider would have to accept are disabled offline. */
function folderMenu(
  node: FolderNode,
  account: Account,
  unavailable: string | undefined,
  setEditing: (editing: Editing | null) => void,
): NativeMenuItem[] {
  const enabled = unavailable === undefined;
  // Actions still to be built, shown disabled so the menu previews what is coming.
  const placeholder = (text: string): NativeMenuItem => ({
    kind: "item",
    text,
    enabled: false,
    action: () => undefined,
  });
  return [
    placeholder("Mark all as read"),
    placeholder("Sync this folder"),
    { kind: "separator" },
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
      action: () => setEditing({ kind: "rename", accountId: account.id, node }),
    },
    placeholder("Change color…"),
    placeholder("Change icon…"),
    placeholder("Move to…"),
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
  const { setEditing } = props;
  const queryClient = useQueryClient();
  return nodes.map((node) => {
    const hasChildren = node.children.length > 0;
    const open = hasChildren && isFolderExpanded(expanded, account.id, node.key);
    const active =
      view.inInbox &&
      view.accountId === account.id &&
      (node.mailbox ? view.mailboxId === node.mailbox.id : view.folder?.toLowerCase() === node.key);
    // The label's own color wins; without one the account's color tells the accounts apart.
    const ownColor = node.mailbox?.color ?? undefined;
    const color = ownColor ?? accountColorValue(account.appearance.color);
    // Every folder is the filled icon; one that is open shows the open folder.
    const glyph = open ? (
      <FolderOpenFillIcon key="open" size={15} className="folder-glyph" />
    ) : (
      <Folder2FillIcon key="closed" size={15} className="folder-glyph" />
    );
    const openMenu = () =>
      void popUpMenu(folderMenu(node, account, unavailable, setEditing)).catch(() => undefined);
    const toggle = () => setFolderExpanded(queryClient, account.id, node.path, !open);
    // A parent that is only a container has nothing of its own to open.
    const onlyToggles = hasChildren && node.mailbox === null;
    const row = (
      // biome-ignore lint/a11y/noStaticElementInteractions: the menu key and right-click open the native menu; the row's own link and buttons are the interactive parts
      <div
        className="folder-item"
        style={{ "--folder-depth": depth, "--folder-color": color } as CSSProperties}
        onContextMenu={(event) => {
          event.preventDefault();
          openMenu();
        }}
        onKeyDown={(event) => {
          if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
            event.preventDefault();
            openMenu();
          }
        }}
      >
        <SidebarMenuButton
          className="folder-link"
          render={
            onlyToggles ? (
              <button type="button" />
            ) : (
              <Link to="/" search={{ account: account.id, ...folderTarget(node) }} />
            )
          }
          isActive={active}
          aria-expanded={hasChildren ? open : undefined}
          onClick={(event) => {
            if (!hasChildren) {
              return;
            }
            // A parent with its own mail opens it and shows its folders; clicking it again
            // while it is open on screen folds them away. Any other parent only folds.
            if (onlyToggles || (open && active)) {
              event.preventDefault();
              toggle();
            } else if (!open) {
              toggle();
            }
          }}
          onKeyDown={(event) => {
            if (hasChildren && event.key === "ArrowRight" && !open) {
              toggle();
            } else if (hasChildren && event.key === "ArrowLeft" && open) {
              toggle();
            }
          }}
        >
          <span className="folder-glyph-box">{glyph}</span>
          <span className="folder-name">{node.name}</span>
          {hasChildren && (
            <span className="sr-only">
              {open ? ", open, has folders inside" : ", closed, has folders inside"}
            </span>
          )}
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
