import { Button, Input } from "@hotkey/ui";
import {
  InboxIcon,
  SearchIcon as Search,
  StarIcon as Star,
  CloseIcon as X,
} from "@hotkey/ui/icons";
import { Fragment } from "react";
import type { AccountScope } from "../../lib/account-scope";
import type { ListEntry, Listing } from "../../lib/conversations";
import { isContextMenuKey } from "../../lib/native-menu";
import { formatReminderTime, reminderUrgency } from "../../lib/reminders";
import { describeSearchCoverage, MAX_SEARCH_TEXT_LENGTH } from "../../lib/search";
import type {
  Account,
  AccountAppearance,
  MailboxStarColor,
} from "../../lib/tauri/generated/bindings";
import { AccountDot } from "../shell/account-mark";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { MailboxHeading } from "./heading";
import { useLoadOlderNearEnd } from "./hooks/use-load-older-near-end";
import { usePrefetchVisibleThreads } from "./hooks/use-prefetch-visible-threads";
import { useSearchDraft } from "./hooks/use-search-draft";
import { messageTime, senderName } from "./presentation";

type MailboxProps = {
  /** A page of the mailbox, or search results when `searchText` is set. */
  page: Listing;
  /** The mailbox's name: "Inbox", "Starred", a label's own name. */
  title: string;
  accounts: Account[];
  scope: AccountScope;
  account: { label: string } | undefined;
  /** One row per conversation. */
  entries: ListEntry[];
  selected: ListEntry | undefined;
  selectedKeys: ReadonlySet<string>;
  selecting: boolean;
  /** Names the account of a row. Given only where rows of several accounts are mixed. */
  accountLabelFor?: (accountId: number) => string | undefined;
  /** The color and icon of a row's account, drawn as a dot beside its name. */
  accountAppearanceFor?: (accountId: number) => AccountAppearance | undefined;
  /** The color of a row's star, when the message carries a colored star. */
  starColorFor?: (entry: ListEntry) => MailboxStarColor | undefined;
  dueFor?: (entry: ListEntry) => Date | undefined;
  remindedCount: number;
  /** What the list is searching for, or `undefined` while it shows the mailbox. */
  searchText: string | undefined;
  /** Searches for the text; empty text ends the search. */
  searchFor: (text: string) => void;
  /** A search is running; the previous results stay visible meanwhile. */
  searching: boolean;
  /** The list has not loaded yet. */
  loading: boolean;
  /** Why the list could not load, when there is nothing older to show instead. */
  loadError: string;
  retry: () => void;
  /** Rust lists and counts only unread messages. */
  unreadOnly: boolean;
  /**
   * Loads the next older conversations. Absent while there are none, or a load is running or
   * failed.
   */
  loadOlder: (() => void) | undefined;
  /** Adds the next page of older search results to the list. */
  showMoreResults: () => void;
  focusRow: (key: string) => void;
  chooseRow: (key: string, modifiers: RowModifiers) => void;
  openRowMenu: (entry: ListEntry, anchor?: HTMLElement) => void;
  searchRef: React.RefObject<HTMLInputElement | null>;
  /** The drag edge that resizes the list. */
  resizeHandle: React.ReactNode;
};
export type RowModifiers = { extend: boolean; toggle: boolean };
const plainChoice: RowModifiers = { extend: false, toggle: false };

export function Mailbox({
  page,
  title,
  accounts,
  scope,
  account,
  entries,
  selected,
  selectedKeys,
  selecting,
  accountLabelFor,
  accountAppearanceFor,
  starColorFor,
  dueFor,
  remindedCount,
  searchText,
  searchFor,
  searching,
  loading,
  loadError,
  retry,
  unreadOnly,
  loadOlder,
  showMoreResults,
  focusRow,
  chooseRow,
  openRowMenu,
  searchRef,
  resizeHandle,
}: MailboxProps) {
  const shortcuts = useShortcuts();
  const older = useLoadOlderNearEnd(loadOlder, entries.length);
  usePrefetchVisibleThreads(older.listRef, entries);

  const [draft, setDraft, searchNow] = useSearchDraft(searchText ?? "", searchFor);
  const searchNotice = page.search
    ? describeSearchCoverage(
        page.search,
        (accountId) => accounts.find((item) => item.id === accountId)?.appearance.name,
      )
    : null;
  const searchActive = searchText !== undefined;
  const countLabel = searchActive && page.search?.moreAvailable ? `${page.total}+` : page.total;
  const emptyMessage = describeEmptyList({
    searchText,
    unreadOnly,
    title,
    downloadIncomplete: page.coverage !== "complete",
  });
  return (
    <section className="mailbox" aria-label={title}>
      {resizeHandle}
      <header className="mailbox-heading" data-tauri-drag-region="deep">
        <MailboxHeading title={title} count={countLabel} accounts={accounts} scope={scope} />
        <p className="sr-only">{account?.label ?? "Your workspace"}</p>
      </header>
      <search className="page-filter">
        <Search size={14} />
        <Input
          ref={searchRef}
          type="search"
          className="h-12 border-0 bg-transparent pr-14 pl-12 text-xs shadow-none focus-visible:ring-1 focus-visible:ring-inset md:text-xs dark:bg-transparent [&::-webkit-search-cancel-button]:hidden [&::-webkit-search-decoration]:hidden"
          aria-label="Search mail"
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          placeholder="Search mail…"
          maxLength={MAX_SEARCH_TEXT_LENGTH}
          title="Filters: from:address, to:address, after:YYYY-MM-DD, before:YYYY-MM-DD, in:Inbox, has:attachment"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              // Searches right away instead of waiting for the typing pause.
              searchNow(draft);
            } else if (event.key === "Escape") {
              // Leaves the search and returns keys to the list.
              searchNow("");
              event.currentTarget.blur();
            }
          }}
        />
        {draft ? (
          <button type="button" aria-label="Clear search" onClick={() => searchNow("")}>
            <X size={13} />
          </button>
        ) : (
          <kbd>{shortcuts.label("search")}</kbd>
        )}
      </search>
      {searchNotice && (
        <p role="status" className="search-notice">
          {searchNotice}
        </p>
      )}
      {searchActive && page.search?.moreAvailable && (
        <p role="status" className="search-notice">
          {`Showing the newest ${page.total} matches. `}
          <Button variant="outline" disabled={searching} onClick={showMoreResults}>
            Show more
          </Button>
        </p>
      )}
      {searching && (
        <p role="status" className="sr-only">
          Searching…
        </p>
      )}
      {loadError ? (
        <div className="empty-state" role="alert">
          <InboxIcon />
          <h2>{searchActive ? "Search failed" : "Couldn't load this list"}</h2>
          <p>{loadError}</p>
          <Button variant="outline" onClick={retry}>
            Try again
          </Button>
        </div>
      ) : loading ? (
        <div className="empty-state" role="status">
          <p>{searchActive ? "Searching…" : "Loading…"}</p>
        </div>
      ) : !entries.length ? (
        <div className="empty-state">
          <InboxIcon />
          <h2>{searchActive ? "No matches" : "No messages to show"}</h2>
          <p>{emptyMessage}</p>
          {searchActive && (
            <Button variant="outline" onClick={() => searchNow("")}>
              Clear search
            </Button>
          )}
        </div>
      ) : (
        <div
          className="inbox-list"
          role="listbox"
          aria-label="Conversations"
          aria-multiselectable={selecting}
          ref={older.listRef}
          onScroll={older.onScroll}
        >
          {entries.map((entry, index) => (
            <Fragment key={entry.key}>
              {remindedCount > 0 && (index === 0 || index === remindedCount) && (
                <div
                  role="presentation"
                  className={`list-section ${index === 0 ? "reminded-in" : ""}`}
                >
                  {index === 0 ? "Reminded" : title}
                </div>
              )}
              <MessageRow
                entry={entry}
                accountLabel={accountLabelFor?.(entry.accountId)}
                accountAppearance={accountAppearanceFor?.(entry.accountId)}
                starColor={starColorFor?.(entry)}
                due={dueFor?.(entry)}
                reminded={index < remindedCount}
                selected={selectedKeys.has(entry.key)}
                cursor={entry.key === selected?.key}
                focusRow={focusRow}
                chooseRow={chooseRow}
                openRowMenu={openRowMenu}
              />
            </Fragment>
          ))}
        </div>
      )}
    </section>
  );
}

type MessageRowProps = {
  entry: ListEntry;
  /** The account's name, when rows of several accounts share the list. */
  accountLabel: string | undefined;
  accountAppearance: AccountAppearance | undefined;
  /** The color of the message's star; a plain star when absent. */
  starColor: MailboxStarColor | undefined;
  due: Date | undefined;
  selected: boolean;
  reminded: boolean;
  cursor: boolean;
  focusRow: (key: string) => void;
  chooseRow: (key: string, modifiers: RowModifiers) => void;
  openRowMenu: (entry: ListEntry, anchor?: HTMLElement) => void;
};

/**
 * One option of the conversation listbox. Everything inside an option is read as its name,
 * so the unread, starred and message-count states are spoken as words rather than shown only
 * as a dot, an icon and a number. The row shows the conversation's newest message.
 */
function MessageRow({
  entry,
  accountLabel,
  accountAppearance,
  starColor,
  due,
  selected,
  reminded,
  cursor,
  focusRow,
  chooseRow,
  openRowMenu,
}: MessageRowProps) {
  const item = entry.message;
  const unread = entry.unreadCount > 0;
  function handleRowKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    if (isContextMenuKey(event)) {
      event.preventDefault();
      openRowMenu(entry, event.currentTarget);
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      chooseRow(entry.key, plainChoice);
    }
  }
  function modifiersOf(event: React.MouseEvent): RowModifiers {
    return { extend: event.shiftKey, toggle: event.metaKey || event.ctrlKey };
  }
  return (
    <div
      role="option"
      aria-selected={selected}
      tabIndex={cursor ? 0 : -1}
      className={`message-row ${unread ? "unread" : ""} ${reminded ? "reminded-in" : ""}`}
      data-message={entry.key}
      data-cursor={cursor}
      onMouseDown={(event) => {
        if (event.button === 2 || event.shiftKey || event.metaKey || event.ctrlKey) {
          event.preventDefault();
        }
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        openRowMenu(entry);
      }}
      onFocus={() => focusRow(entry.key)}
      onClick={(event) => chooseRow(entry.key, modifiersOf(event))}
      onKeyDown={handleRowKeyDown}
    >
      <div className="row-sender">
        <span className={`unread-dot ${unread ? "visible" : ""}`} aria-hidden="true" />
        {unread && <span className="sr-only">Unread, </span>}
        <strong>{senderName(item.sender)}</strong>
        {entry.messageCount > 1 && (
          <span className="thread-count">
            {entry.messageCount}
            <span className="sr-only"> messages</span>
          </span>
        )}
        {accountLabel && (
          <span className="row-account" title={accountLabel}>
            {accountAppearance && <AccountDot appearance={accountAppearance} />}
            <span className="sr-only">Account </span>
            {accountLabel}
          </span>
        )}
        {due ? <ReminderDue due={due} /> : <MessageListTime receivedAt={item.receivedAt} />}
      </div>
      <div className="row-subject">
        {item.subject}
        {/* A colored star shows even if the provider did not also mark the message starred. */}
        {(item.starred || starColor) && (
          <>
            <Star
              size={12}
              fill="currentColor"
              aria-hidden="true"
              className={starColor ? "star-colored" : undefined}
              data-star-color={starColor}
            />
            <span className="sr-only">{starColor ? `, starred ${starColor}` : ", starred"}</span>
          </>
        )}
      </div>
      <p>{item.snippet}</p>
    </div>
  );
}

function ReminderDue({ due }: { due: Date }) {
  const now = new Date();
  return (
    <time className="row-due" dateTime={due.toISOString()} data-urgency={reminderUrgency(due, now)}>
      {formatReminderTime(due, now)}
    </time>
  );
}

function MessageListTime({ receivedAt }: { receivedAt: string }) {
  const time = messageTime(receivedAt, "short");
  return time ? <time dateTime={time.dateTime}>{time.label}</time> : null;
}

type EmptyListContext = {
  searchText: string | undefined;
  unreadOnly: boolean;
  title: string;
  /** Some of the account's mail is not downloaded yet. */
  downloadIncomplete: boolean;
};

/** What to tell the person when the list holds nothing, and why that may be. */
function describeEmptyList({
  searchText,
  unreadOnly,
  title,
  downloadIncomplete,
}: EmptyListContext): string {
  if (searchText !== undefined) {
    const scope = unreadOnly ? "unread messages" : "downloaded messages";
    return `Nothing in your ${scope} matches \u201c${searchText}\u201d.`;
  }
  if (unreadOnly) {
    return `No unread messages in ${title}.`;
  }
  if (downloadIncomplete) {
    return "Downloaded messages will appear here.";
  }
  return `Nothing in ${title} yet.`;
}
