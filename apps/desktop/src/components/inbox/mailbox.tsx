import { Button } from "@hotkey/ui";
import {
  ChevronLeftIcon as ChevronLeft,
  ChevronRightIcon as ChevronRight,
  InboxIcon,
  SearchIcon as Search,
  StarIcon as Star,
  CloseIcon as X,
} from "@hotkey/ui/icons";
import { useEffect } from "react";
import {
  describeSearchCoverage,
  MAX_SEARCH_TEXT_LENGTH,
  type MailListing,
  SEARCH_RESULT_LIMIT,
  useSearchDraft,
} from "../../lib/search";
import { preloadIcons } from "../../lib/sender-icon";
import type { Message, PagePosition } from "../../lib/tauri/generated/bindings";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";
import { messageTime, senderName } from "./presentation";

type MailboxProps = {
  /** A page of the mailbox, or search results when `searchText` is set. */
  page: MailListing;
  /** The mailbox's name: "Inbox", "Starred", a label's own name. */
  title: string;
  account: { label: string } | undefined;
  messages: Message[];
  message: Message | undefined;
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
  setUnreadOnly: (value: boolean) => void;
  /** Shows another page, by a position Rust returned with this one. */
  showPage: (position: PagePosition) => void;
  setSelectedId: (id: number) => void;
  searchRef: React.RefObject<HTMLInputElement | null>;
};
export function Mailbox({
  page,
  title,
  account,
  messages,
  message,
  searchText,
  searchFor,
  searching,
  loading,
  loadError,
  retry,
  unreadOnly,
  setUnreadOnly,
  showPage,
  setSelectedId,
  searchRef,
}: MailboxProps) {
  const shortcuts = useShortcuts();
  const { showSenderIcons } = useUiPreferences();

  // Warm the icon cache for this page so the reader's avatar is ready on open.
  // A string key keeps the effect from restarting when `messages` is rebuilt
  // with the same senders.
  const sendersKey = messages.map((item) => item.sender).join("\n");
  useEffect(() => {
    if (!showSenderIcons || sendersKey === "") {
      return;
    }
    const controller = new AbortController();
    preloadIcons(sendersKey.split("\n"), controller.signal);
    return () => controller.abort();
  }, [sendersKey, showSenderIcons]);

  const [draft, setDraft, searchNow] = useSearchDraft(searchText ?? "", searchFor);
  const searchNotice = page.search ? describeSearchCoverage(page.search) : null;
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
      <header className="mailbox-heading" data-tauri-drag-region="deep">
        <div>
          <h1>{title}</h1>
          <span className="mailbox-count">{countLabel}</span>
        </div>
        <p className="sr-only">{account?.label ?? "Your workspace"}</p>
      </header>
      <div className="mailbox-controls">
        <div role="toolbar" className="filter-tabs" aria-label="Message filters">
          <button
            type="button"
            aria-pressed={!unreadOnly}
            className={!unreadOnly ? "active" : ""}
            onClick={() => setUnreadOnly(false)}
          >
            All mail
          </button>
          <button
            type="button"
            aria-pressed={unreadOnly}
            className={unreadOnly ? "active" : ""}
            onClick={() => setUnreadOnly(true)}
          >
            Unread
          </button>
        </div>
      </div>
      <search className="page-filter">
        <Search size={14} />
        <input
          ref={searchRef}
          type="search"
          aria-label="Search mail"
          placeholder="Search mail…"
          maxLength={MAX_SEARCH_TEXT_LENGTH}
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
          {`Showing the newest ${SEARCH_RESULT_LIMIT} matches. Add words to narrow the search.`}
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
      ) : !messages.length ? (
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
        <div className="inbox-list" role="listbox" aria-label="Messages">
          {messages.map((item) => (
            <button
              type="button"
              role="option"
              aria-selected={item.id === message?.id}
              tabIndex={item.id === message?.id ? 0 : -1}
              className={`message-row ${item.unread ? "unread" : ""}`}
              key={item.id}
              data-message={item.id}
              onFocus={() => setSelectedId(item.id)}
              onClick={() => setSelectedId(item.id)}
            >
              <div className="row-sender">
                <span className={`unread-dot ${item.unread ? "visible" : ""}`} />
                <strong>{senderName(item.sender)}</strong>
                <MessageListTime receivedAt={item.receivedAt} />
              </div>
              <div className="row-subject">
                {item.subject}
                {item.starred && <Star size={12} fill="currentColor" />}
              </div>
              <p>{item.body.replace(/\n/g, " ")}</p>
            </button>
          ))}
        </div>
      )}
      <footer className="pagination">
        <span>
          {searchActive
            ? `${page.messages.length} found in downloaded mail`
            : `${page.messages.length} of ${page.total} in local ${title}${unreadOnly ? " · unread" : ""}`}
        </span>
        <div>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="Previous page"
            disabled={!page.newer}
            onClick={() => {
              if (page.newer) {
                showPage({ kind: "newerThan", cursor: page.newer });
              }
            }}
          >
            <ChevronLeft />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="Next page"
            disabled={!page.older}
            onClick={() => {
              if (page.older) {
                showPage({ kind: "olderThan", cursor: page.older });
              }
            }}
          >
            <ChevronRight />
          </Button>
        </div>
      </footer>
    </section>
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
