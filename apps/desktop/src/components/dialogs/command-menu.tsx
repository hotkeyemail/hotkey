import { CommandEmpty, CommandGroup, CommandItem, CommandShortcut } from "@hotkey/ui";
import {
  ArchiveIcon,
  CalendarIcon,
  CameraIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronLeftIcon,
  ChevronUpIcon,
  CircleIcon,
  ClockIcon,
  CloseIcon,
  CloudOffIcon,
  DraftIcon,
  FolderAddIcon,
  FolderIcon,
  ForwardIcon,
  GlobeIcon,
  type IconProps,
  InboxIcon,
  KeyboardIcon,
  KeyIcon,
  PaperclipIcon,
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
  UserUnfollowIcon,
} from "@hotkey/ui/icons";
import { useNavigate } from "@tanstack/react-router";
import { type ComponentType, useState, useSyncExternalStore } from "react";
import {
  type ActionId,
  accountCommandIds,
  accountNumberOf,
  actionCatalog,
  type CommandId,
  rankItems,
  settleModelRows,
} from "../../lib/shortcuts";
import { useAccounts } from "../accounts/hooks/use-accounts";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useDebugBuild } from "../shell/hooks/use-debug-build";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { folderLook, iconStyle } from "../sidebar/folder-icons";
import { useFolderResults } from "./hooks/use-folder-results";
import { ModelBadge } from "./model-badge";
import { PaletteCommand } from "./palette-command";

const suggestionIcons = {
  draft: DraftIcon,
  send: SentIcon,
  discard: TrashIcon,
  unsubscribe: UserUnfollowIcon,
  calendar: CalendarIcon,
  search: SearchIcon,
  meeting: CameraIcon,
  link: GlobeIcon,
  reminder: ClockIcon,
  attachment: PaperclipIcon,
};

const actionIcons: Record<ActionId, ComponentType<IconProps>> = {
  checkForUpdates: RefreshCwIcon,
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
  goReminders: ClockIcon,
  switchAccount: UserRoundIcon,
  moveToFolder: FolderIcon,
  createFolder: FolderAddIcon,
  createSubfolder: FolderAddIcon,
  renameFolder: PencilIcon,
  deleteFolder: TrashIcon,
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
  toggleSelect: CheckIcon,
  extendNext: ChevronDownIcon,
  extendPrevious: ChevronUpIcon,
  selectAll: CheckIcon,
  reply: ReplyIcon,
  replyAll: ReplyAllIcon,
  forward: ForwardIcon,
  star: StarIcon,
  archive: ArchiveIcon,
  trash: TrashIcon,
  spam: SpamIcon,
  remind: ClockIcon,
  toggleRead: CircleIcon,
  markRead: CheckIcon,
  markUnread: CircleIcon,
  undo: ChevronLeftIcon,
  dismissToast: CloseIcon,
  send: SentIcon,
  syncNow: RefreshCwIcon,
  toggleDownloads: CloudOffIcon,
  openDeveloperTools: TerminalIcon,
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

export function CommandMenu() {
  const shortcuts = useShortcuts();
  const [query, setQuery] = useState("");
  const [overlayHost, setOverlayHost] = useState<HTMLElement | null>(null);
  const folders = useFolderResults(query);
  const navigate = useNavigate();
  const { setOverlay } = useUiPreferences();
  const debugBuild = useDebugBuild();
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
  const live = useSyncExternalStore(
    shortcuts.suggestionStore.subscribe,
    shortcuts.suggestionStore.snapshot,
  );
  const [opened] = useState(() => ({
    suggestions: shortcuts.suggestionStore.snapshot(),
    actionBoosts: shortcuts.suggestionStore.actionBoosts(),
  }));
  const suggestions = settleModelRows(live, opened.suggestions);
  const items = rankItems({
    actionBoosts: opened.actionBoosts,
    suggestions,
    context: shortcuts.context,
    query,
    titles: { ...registeredTitles, ...accountTitles },
    unavailable: shortcuts.unavailable,
    offered: (action) =>
      (debugBuild || action.id !== "openDeveloperTools") &&
      (action.id !== "send" || !suggestions.some(({ icon }) => icon === "send")) &&
      (action.id !== "trash" || !suggestions.some(({ icon }) => icon === "discard")) &&
      (accountNumberOf(action.id as CommandId) === undefined || action.id in accountTitles),
  });
  return (
    <PaletteCommand
      label="Find a command"
      icon={<SearchIcon size={20} className="size-5" />}
      input={{ placeholder: "What would you like to do?", value: query, onValueChange: setQuery }}
      hint="↵ to run · Esc to close"
      overlayRef={setOverlayHost}
      notice={
        shortcuts.notice && (
          <p className="palette-notice" role="alert">
            {shortcuts.notice}
          </p>
        )
      }
    >
      <CommandEmpty>No matching commands.</CommandEmpty>
      <CommandGroup>
        {items.map((item) => {
          if (item.kind === "suggestion") {
            const { icon } = item.suggestion;
            const Icon = icon ? suggestionIcons[icon] : KeyIcon;
            return (
              <CommandItem
                key={item.suggestion.id}
                title={item.suggestion.evidence}
                value={`suggestion:${item.suggestion.id}`}
                onSelect={() => shortcuts.runSuggestion(item.suggestion.id)}
              >
                <Icon />
                <span className="command-description">
                  {item.suggestion.title}
                  {icon && (
                    <span className="command-suggestion-subject">
                      {" "}
                      · {item.suggestion.evidence}
                    </span>
                  )}
                </span>
                {(item.suggestion.fromModel || (item.suggestion.boost ?? 0) > 0) && (
                  <ModelBadge host={overlayHost} />
                )}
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
              {(opened.actionBoosts[action.id] ?? 0) > 0 && <ModelBadge host={overlayHost} />}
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
    </PaletteCommand>
  );
}
