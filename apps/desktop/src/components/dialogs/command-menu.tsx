import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@hotkey/ui";
import {
  ArchiveIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronLeftIcon,
  ChevronUpIcon,
  CircleIcon,
  CloudOffIcon,
  DraftIcon,
  FolderIcon,
  ForwardIcon,
  type IconProps,
  InboxIcon,
  KeyboardIcon,
  KeyIcon,
  PencilIcon,
  RefreshCwIcon,
  ReplyAllIcon,
  ReplyIcon,
  SearchIcon,
  SentIcon,
  SettingsIcon,
  SideBarIcon,
  SpamIcon,
  StarIcon,
  TerminalIcon,
  TrashIcon,
  UserRoundIcon,
} from "@hotkey/ui/icons";
import { useQueries } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { type ComponentType, useState, useSyncExternalStore } from "react";
import { type FolderEntry, folderEntries } from "../../lib/folders";
import { searchBy } from "../../lib/fuzzy";
import { useAccounts } from "../../lib/mail";
import { mailboxesQuery } from "../../lib/mailboxes";
import { useDebugBuild } from "../../lib/preferences";
import {
  type ActionId,
  accountCommandIds,
  accountNumberOf,
  actionCatalog,
  type CommandId,
} from "../../lib/shortcuts/core";
import { rankItems } from "../../lib/shortcuts/palette";
import { AccountIconMenu } from "../accounts/icon-menu";
import { useShortcuts } from "../shortcuts/provider";
import { folderLook, iconStyle } from "../sidebar/folder-icons";
import { useUiPreferences } from "../ui-preferences";

// Exhaustive so new actions must choose a recognizable icon instead of a fallback.
const actionIcons: Record<ActionId, ComponentType<IconProps>> = {
  checkForUpdates: RefreshCwIcon,
  changeAccountIcon: UserRoundIcon,
  toggleSidebar: SideBarIcon,
  exitSettings: ChevronLeftIcon,
  listTop: ChevronUpIcon,
  commands: TerminalIcon,
  compose: PencilIcon,
  settings: SettingsIcon,
  shortcuts: KeyboardIcon,
  inbox: InboxIcon,
  goStarred: StarIcon,
  goSent: SentIcon,
  goDrafts: DraftIcon,
  goTrash: TrashIcon,
  goSpam: SpamIcon,
  switchAccount: UserRoundIcon,
  moveToFolder: FolderIcon,
  showAllAccounts: UserRoundIcon,
  showAccount1: UserRoundIcon,
  showAccount2: UserRoundIcon,
  showAccount3: UserRoundIcon,
  showAccount4: UserRoundIcon,
  showAccount5: UserRoundIcon,
  showAccount6: UserRoundIcon,
  showAccount7: UserRoundIcon,
  showAccount8: UserRoundIcon,
  showAccount9: UserRoundIcon,
  search: SearchIcon,
  next: ChevronDownIcon,
  previous: ChevronUpIcon,
  first: ChevronUpIcon,
  last: ChevronDownIcon,
  reply: ReplyIcon,
  replyAll: ReplyAllIcon,
  forward: ForwardIcon,
  star: StarIcon,
  archive: ArchiveIcon,
  trash: TrashIcon,
  spam: SpamIcon,
  toggleRead: CircleIcon,
  markRead: CheckIcon,
  markUnread: CircleIcon,
  undo: ChevronLeftIcon,
  send: SentIcon,
  syncNow: RefreshCwIcon,
  toggleDownloads: CloudOffIcon,
  openDeveloperTools: TerminalIcon,
  // Composer formatting commands are hidden from the palette (`hideFromPalette`), so
  // these icons are never rendered; they only satisfy the exhaustive record.
  toggleBold: PencilIcon,
  toggleItalic: PencilIcon,
  insertLink: PencilIcon,
  toggleInlineCode: PencilIcon,
  toggleBulletedList: PencilIcon,
  toggleNumberedList: PencilIcon,
  toggleQuote: PencilIcon,
  indentListItem: PencilIcon,
  outdentListItem: PencilIcon,
};

/** The most folders the palette lists at once; typing narrows them. */
const MAX_FOLDER_RESULTS = 8;

/**
 * The folders of every account that match what was typed, best first. Nothing is listed before
 * typing, so the commands stay the first thing the palette shows.
 */
function useFolderResults(query: string): (FolderEntry & { accountLabel: string | undefined })[] {
  const { accounts } = useAccounts();
  const lists = useQueries({ queries: accounts.map((account) => mailboxesQuery(account.id)) });
  if (query.trim() === "") {
    return [];
  }
  const entries = accounts.flatMap((account, index) =>
    folderEntries(account.id, lists[index]?.data ?? []).map((entry) => ({
      ...entry,
      accountLabel: accounts.length > 1 ? account.appearance.name : undefined,
    })),
  );
  return searchBy(entries, query, (entry) => entry.title).slice(0, MAX_FOLDER_RESULTS);
}

export function CommandMenu() {
  const shortcuts = useShortcuts();
  const [query, setQuery] = useState("");
  const folders = useFolderResults(query);
  const navigate = useNavigate();
  const { accountIconTarget, setOverlay } = useUiPreferences();
  const debugBuild = useDebugBuild();
  // Developer tools exist only in debug builds, so release builds do not offer them.
  const { accounts } = useAccounts();
  const accountTitles = Object.fromEntries(
    accountCommandIds.flatMap((id, index) => {
      const account = accounts[index];
      return account ? [[id, `Show ${account.appearance.name}`]] : [];
    }),
  );
  const registeredTitles = Object.fromEntries(
    actionCatalog.flatMap((action) => {
      const title = shortcuts.title(action.id);
      return title ? [[action.id, title]] : [];
    }),
  );
  const suggestions = useSyncExternalStore(
    shortcuts.suggestionStore.subscribe,
    shortcuts.suggestionStore.snapshot,
  );
  const items = rankItems({
    suggestions,
    context: shortcuts.context,
    query,
    titles: { ...registeredTitles, ...accountTitles },
    unavailable: shortcuts.unavailable,
    offered: (action) =>
      (debugBuild || action.id !== "openDeveloperTools") &&
      (accountNumberOf(action.id as CommandId) === undefined || action.id in accountTitles),
  });
  if (accountIconTarget !== null) {
    return (
      <AccountIconMenu
        accounts={accounts}
        target={accountIconTarget}
        onBack={() => setOverlay(accountIconTarget === "choose" ? "commands" : null)}
        onSaved={() => setOverlay(null)}
      />
    );
  }
  return (
    <Command label="Find a command" loop shouldFilter={false}>
      <div className="palette-search">
        <SearchIcon size={20} className="size-5" />
        <CommandInput
          autoFocus
          className="h-16 text-base"
          aria-label="Find a command"
          placeholder="What would you like to do?"
          value={query}
          onValueChange={setQuery}
        />
        <kbd>esc</kbd>
      </div>
      {shortcuts.notice && (
        <p className="palette-notice" role="alert">
          {shortcuts.notice}
        </p>
      )}
      <CommandList>
        <CommandEmpty>No matching commands.</CommandEmpty>
        <CommandGroup>
          {items.map((item) => {
            if (item.kind === "suggestion") {
              return (
                <CommandItem
                  key={item.suggestion.id}
                  title={item.suggestion.evidence}
                  value={`suggestion:${item.suggestion.id}`}
                  onSelect={() => shortcuts.runSuggestion(item.suggestion.id)}
                >
                  <KeyIcon />
                  <span className="command-description">{item.suggestion.title}</span>
                </CommandItem>
              );
            }
            const { action } = item;
            const reason = shortcuts.unavailable(action.id);
            const Icon = actionIcons[action.id];
            return (
              <CommandItem
                key={action.id}
                disabled={!!reason}
                title={reason}
                value={action.id}
                onSelect={() => shortcuts.execute(action.id)}
              >
                <Icon />
                <span className="command-description">
                  {action.title}
                  {action.matchedAlias && (
                    <small className="command-alias">({action.matchedAlias})</small>
                  )}
                  {reason && <small className="command-reason">{reason}</small>}
                </span>
                {shortcuts.hint(action.id) && (
                  <CommandShortcut>{shortcuts.hint(action.id)}</CommandShortcut>
                )}
              </CommandItem>
            );
          })}
        </CommandGroup>
        {folders.length > 0 && (
          <CommandGroup heading="Go to a folder">
            {folders.map((folder) => {
              const { Icon, color } = folder.mailbox
                ? folderLook(folder.mailbox)
                : { Icon: FolderIcon, color: undefined };
              return (
                <CommandItem
                  key={folder.key}
                  value={`folder:${folder.key}`}
                  onSelect={() => {
                    setOverlay(null);
                    void navigate({
                      to: "/",
                      search: { account: folder.accountId, ...folder.target },
                    });
                  }}
                >
                  <Icon style={iconStyle(color)} />
                  <span className="command-description">
                    {folder.title}
                    {folder.accountLabel && (
                      <small className="command-reason">{folder.accountLabel}</small>
                    )}
                  </span>
                </CommandItem>
              );
            })}
          </CommandGroup>
        )}
      </CommandList>
      <footer className="dialog-foot">
        ↑ ↓ to navigate <span>↵ to run · Esc to close</span>
      </footer>
    </Command>
  );
}
