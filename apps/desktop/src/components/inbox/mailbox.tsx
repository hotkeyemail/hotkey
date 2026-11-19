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
import { preloadIcons } from "../../lib/sender-icon";
import type { Message, Page, PagePosition } from "../../lib/tauri/generated/bindings";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";
import { messageTime, senderName } from "./presentation";

type MailboxProps = {
  page: Page;
  /** The mailbox's name: "Inbox", "Starred", a label's own name. */
  title: string;
  account: { label: string } | undefined;
  messages: Message[];
  message: Message | undefined;
  unreadOnly: boolean;
  setUnreadOnly: (value: boolean) => void;
  filter: string;
  setFilter: (value: string) => void;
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
  unreadOnly,
  setUnreadOnly,
  filter,
  setFilter,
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

  let emptyMessage = unreadOnly ? "No unread messages on this page." : `Nothing in ${title} yet.`;
  if (filter) {
    emptyMessage = "No messages match this page filter.";
  } else if (page.total === 0 && page.coverage !== "complete") {
    emptyMessage = "Downloaded messages will appear here.";
  }
  return (
    <section className="mailbox" aria-label={title}>
      <header className="mailbox-heading" data-tauri-drag-region="deep">
        <div>
          <h1>{title}</h1>
          <span className="mailbox-count">{page.total}</span>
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
      <div className="page-filter">
        <Search size={14} />
        <input
          ref={searchRef}
          aria-label="Filter this page"
          placeholder="Filter this page…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        {filter ? (
          <button type="button" aria-label="Clear filter" onClick={() => setFilter("")}>
            <X size={13} />
          </button>
        ) : (
          <kbd>{shortcuts.label("filter")}</kbd>
        )}
      </div>
      {!messages.length ? (
        <div className="empty-state">
          <InboxIcon />
          <h2>No messages to show</h2>
          <p>{emptyMessage}</p>
          {filter && (
            <Button variant="outline" onClick={() => setFilter("")}>
              Clear filter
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
          {`${page.messages.length} of ${page.total} in local ${title}`}
          {filter ? " · filtered" : ""}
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
