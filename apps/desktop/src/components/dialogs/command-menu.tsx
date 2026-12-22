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
import { type ActionId, settleModelRows } from "../../lib/shortcuts";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { folderLook, iconStyle } from "../sidebar/folder-icons";
import { useFolderResults } from "./hooks/use-folder-results";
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
  const folders = useFolderResults(query);
  const navigate = useNavigate();
  const { setOverlay } = useUiPreferences();
  const live = useSyncExternalStore(
    shortcuts.suggestionStore.subscribe,
    shortcuts.suggestionStore.snapshot,
  );
  const reading = useSyncExternalStore(
    shortcuts.suggestionStore.subscribe,
    shortcuts.suggestionStore.working,
  );
  const [opened] = useState(() => ({
    suggestions: shortcuts.suggestionStore.snapshot(),
    actionBoosts: shortcuts.suggestionStore.actionBoosts(),
  }));
  const rows = shortcuts.paletteRows({
    query,
    suggestions: settleModelRows(live, opened.suggestions),
    actionBoosts: opened.actionBoosts,
  });
  return (
    <PaletteCommand
      label="Find a command"
      icon={<SearchIcon size={20} className="size-5" />}
      input={{ placeholder: "What would you like to do?", value: query, onValueChange: setQuery }}
      hint="↵ to run · Esc to close"
      notice={
        shortcuts.notice ? (
          <p className="palette-notice" role="alert">
            {shortcuts.notice}
          </p>
        ) : (
          reading && (
            <p className="palette-notice" role="status">
              Reading this message on your device…
            </p>
          )
        )
      }
    >
      <CommandEmpty>No matching commands.</CommandEmpty>
      <CommandGroup>
        {rows.map((row) => {
          if (row.kind === "suggestion") {
            const { icon } = row.suggestion;
            const Icon = icon ? suggestionIcons[icon] : KeyIcon;
            return (
              <CommandItem
                key={row.suggestion.id}
                title={row.suggestion.evidence}
                value={`suggestion:${row.suggestion.id}`}
                onSelect={() => shortcuts.runSuggestion(row.suggestion.id)}
              >
                <Icon />
                <span className="command-description">
                  {row.suggestion.title}
                  {icon && (
                    <span className="command-suggestion-subject"> · {row.suggestion.evidence}</span>
                  )}
                </span>
              </CommandItem>
            );
          }
          const { command, matchedAlias } = row;
          const Icon = actionIcons[command.id];
          return (
            <CommandItem
              key={command.id}
              disabled={!!command.unavailable}
              title={command.unavailable}
              value={command.id}
              onSelect={() => shortcuts.execute(command.id)}
            >
              <Icon />
              <span className="command-description">
                {command.title}
                {matchedAlias && <small className="command-alias">({matchedAlias})</small>}
                {command.unavailable && (
                  <small className="command-reason">{command.unavailable}</small>
                )}
              </span>
              {command.hint && <CommandShortcut>{command.hint}</CommandShortcut>}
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
