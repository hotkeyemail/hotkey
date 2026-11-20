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
import { type ComponentType, useState } from "react";
import { useDebugBuild } from "../../lib/preferences";
import { type ActionId, paletteActions } from "../../lib/shortcuts/core";
import { useShortcuts } from "../shortcuts/provider";

// Exhaustive so new actions must choose a recognizable icon instead of a fallback.
const actionIcons: Record<ActionId, ComponentType<IconProps>> = {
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
  openLabels: FolderIcon,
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

export function CommandMenu() {
  const shortcuts = useShortcuts();
  const [query, setQuery] = useState("");
  const debugBuild = useDebugBuild();
  // Developer tools exist only in debug builds, so release builds do not offer them.
  const actions = paletteActions(shortcuts.context, query).filter(
    (action) => debugBuild || action.id !== "openDeveloperTools",
  );
  return (
    <Command label="Find a command" loop shouldFilter={false}>
      <div className="palette-search">
        <SearchIcon />
        <CommandInput
          autoFocus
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
          {actions.map((action) => {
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
                  {reason && <small className="command-reason">{reason}</small>}
                </span>
                {action.shortcut && (
                  <CommandShortcut>{shortcuts.label(action.shortcut)}</CommandShortcut>
                )}
              </CommandItem>
            );
          })}
        </CommandGroup>
      </CommandList>
      <footer className="dialog-foot">
        ↑ ↓ to navigate <span>↵ to run · Esc to close</span>
      </footer>
    </Command>
  );
}
