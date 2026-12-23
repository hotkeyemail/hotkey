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
import { type CSSProperties, type ReactElement, useEffect, useRef } from "react";
import { accountColorValue } from "../../lib/account-profile";
import type { AccountScope } from "../../lib/account-scope";
import { type ListScope, unreadCountOf, unreadCountsQuery } from "../../lib/conversations";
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
import type { FolderAction } from "../../lib/shortcuts";
import type {
  Account,
  ExpandedFolder,
  MailboxUnreadCount,
} from "../../lib/tauri/generated/bindings";
import { useAccountStatus } from "../accounts/hooks/use-account-status";
import { isViewedFolder } from "../folders/helpers/viewed-folder";
import { useFolderWorkflow } from "../folders/hooks/use-folder-workflow";
import {
  type FolderCommand,
  type FolderDestination,
  type FoldersView,
  folderCommandUnavailable,
} from "../folders/workflow";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useShortcutActions } from "../shortcuts/hooks/use-shortcut-actions";
import { UnreadCount } from "./unread-count";
import type { SidebarView } from "./view-state";

const folderCommands: readonly FolderCommand[] = [
  "createFolder",
  "createSubfolder",
  "renameFolder",
  "deleteFolder",
];

type SidebarFoldersProps = {
  accounts: Account[];
  scope: AccountScope;
  view: SidebarView;
};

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
  const workflow = useFolderWorkflow();
  const expanded = stored.values.expandedFolders ?? [];
  const trees = mailboxes.map((query) => folderTree(query.data ?? []));
  const showAccount = scope.kind === "all" && accounts.length > 1;
  const queryClient = useQueryClient();
  const revealed = useRef<{ target: string; done: boolean } | null>(null);
  useEffect(() => {
    const target = JSON.stringify([view.accountId, view.list]);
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
    const ancestors = ancestorsOfView(trees[index] ?? [], account.id, view.list);
    if (ancestors === null) {
      return;
    }
    revealed.current.done = true;
    for (const ancestor of ancestors) {
      setFolderExpanded(queryClient, account.id, ancestor.path, true);
    }
  }, [listed, mailboxes, queryClient, trees, view]);
  const foldersView: FoldersView = {
    accounts: listed.map((account, index) => ({
      account,
      status: status.data?.accounts.find((item) => item.id === account.id),
      folders: trees[index] ?? [],
    })),
    accountId: view.accountId,
    list: view.list,
  };
  const start = (command: FolderCommand, destination?: FolderDestination) =>
    workflow.start(command, foldersView, destination);
  const addUnavailable = folderCommandUnavailable("createFolder", foldersView);
  useShortcutActions(
    folderCommands.map((command) => [
      command,
      { run: () => start(command), unavailable: folderCommandUnavailable(command, foldersView) },
    ]),
  );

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
                onClick={(event) => {
                  event.currentTarget.focus();
                  start("createFolder");
                }}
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
                foldersView={foldersView}
                start={start}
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
  foldersView: FoldersView;
  start: (action: FolderAction, destination: FolderDestination) => void;
};

/** The folders above the one on screen, outermost first, for the account that holds it. */
export function ancestorsOfView(
  nodes: FolderNode[],
  accountId: number,
  list: ListScope | null,
): FolderNode[] | null {
  const search = (level: FolderNode[], above: FolderNode[]): FolderNode[] | null => {
    for (const node of level) {
      if (isViewedFolder(node, accountId, list)) {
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
  destination: FolderDestination,
  view: FoldersView,
  start: FolderItemsProps["start"],
): NativeMenuItem[] {
  const change = (action: FolderAction, text: string): NativeMenuItem => ({
    kind: "item",
    text,
    enabled: folderCommandUnavailable(action, view, destination) === undefined,
    action: () => start(action, destination),
  });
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
    change("createSubfolder", "New subfolder"),
    change("renameFolder", "Rename"),
    placeholder("Change color…"),
    placeholder("Change icon…"),
    placeholder("Move to…"),
    { kind: "separator" },
    change("deleteFolder", "Delete…"),
  ];
}

function FolderItems(props: FolderItemsProps) {
  const { account, nodes, depth, expanded, counts, view, showAccount } = props;
  const { foldersView, start } = props;
  const queryClient = useQueryClient();
  return nodes.map((node) => {
    const hasChildren = node.children.length > 0;
    const open = hasChildren && isFolderExpanded(expanded, account.id, node.key);
    const active = isViewedFolder(node, account.id, view.list);
    const ownColor = node.mailbox?.color ?? undefined;
    const color = ownColor ?? accountColorValue(account.appearance.color);
    const glyph = open ? (
      <FolderOpenFillIcon key="open" size={15} className="folder-glyph" />
    ) : (
      <Folder2FillIcon key="closed" size={15} className="folder-glyph" />
    );
    const openMenu = () =>
      void popUpMenu(folderMenu({ account, node }, foldersView, start)).catch(() => undefined);
    const toggle = () => setFolderExpanded(queryClient, account.id, node.path, !open);
    const onlyToggles = hasChildren && node.mailbox === null;
    const row = (
      // biome-ignore lint/a11y/noStaticElementInteractions: the menu key and right-click open the native menu; the row's own link and buttons are the interactive parts
      <div
        className="folder-item"
        style={{ "--folder-depth": depth, "--folder-color": color } as CSSProperties}
        onContextMenu={(event) => {
          event.preventDefault();
          event.currentTarget.querySelector<HTMLElement>(".folder-link")?.focus();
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
