import { Button } from "@hotkey/ui";
import {
  ArchiveIcon as Archive,
  CircleIcon,
  ForwardIcon as Forward,
  InboxIcon,
  MoreHorizontalIcon as MoreHorizontal,
  ReplyIcon as Reply,
  ReplyAllIcon as ReplyAll,
  StarIcon as Star,
  TrashIcon as Trash2,
} from "@hotkey/ui/icons";
import type { CommandId } from "../../lib/shortcuts/core";
import type { Message } from "../../lib/tauri/generated/bindings";
import { PerformanceMetrics } from "../performance-metrics";
import { useShortcuts } from "../shortcuts/provider";
import { initials, senderName, timeLabel } from "./presentation";

type ReaderProps = {
  message: Message | undefined;
  accountId: number | null;
  starred: boolean;
  /** Why archive, trash and read changes are disabled, if they are. */
  organizeUnavailable: string | undefined;
  archive: () => void;
  trash: () => void;
  toggleRead: () => void;
  developerMetrics: boolean;
  toggleStar: () => void;
  reply: (mode: "reply" | "all" | "forward") => void;
  openCommands: () => void;
};
export function MessageReader({
  message,
  accountId,
  starred,
  organizeUnavailable,
  archive,
  trash,
  toggleRead,
  developerMetrics,
  toggleStar,
  reply,
  openCommands,
}: ReaderProps) {
  const shortcuts = useShortcuts();
  // Names the action with the first of its commands that has a key bound.
  function titleWithShortcut(action: string, ...commandIds: CommandId[]): string {
    const keys = commandIds.map((id) => shortcuts.label(id)).find((label) => label !== "");
    return keys ? `${action} · ${keys}` : action;
  }
  const readToggleTitle = message?.unread
    ? titleWithShortcut("Mark as read", "markRead", "toggleRead")
    : titleWithShortcut("Mark as unread", "markUnread", "toggleRead");
  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: The reader is a programmatic keyboard focus destination for the reader shortcut.
    <section className="reader" aria-label="Message reader" tabIndex={0}>
      <header className="reader-toolbar" data-tauri-drag-region>
        <div className="reader-actions">
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={organizeUnavailable !== undefined}
            title={organizeUnavailable ?? titleWithShortcut("Archive", "archive")}
            aria-label="Archive"
            onClick={archive}
          >
            <Archive />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={organizeUnavailable !== undefined}
            title={organizeUnavailable ?? titleWithShortcut("Move to trash", "trash")}
            aria-label="Move to trash"
            onClick={trash}
          >
            <Trash2 />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={organizeUnavailable !== undefined}
            title={organizeUnavailable ?? readToggleTitle}
            aria-label={message?.unread ? "Mark as read" : "Mark as unread"}
            onClick={toggleRead}
          >
            <CircleIcon style={{ opacity: message?.unread ? 1 : 0.45 }} />
          </Button>
          <span className="toolbar-divider" />
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={!message}
            aria-label={
              starred ? "Unstar message for this session" : "Star message for this session"
            }
            onClick={toggleStar}
          >
            <Star style={{ opacity: starred ? 1 : 0.45 }} />
          </Button>
        </div>
        <span className="reader-demo-label">Reading view</span>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Open command menu"
          onClick={() => openCommands()}
        >
          <MoreHorizontal />
        </Button>
      </header>
      {message ? (
        <>
          <div className="reader-scroll">
            <article className="message-content" key={`${accountId}:${message.id}`}>
              <div className="message-category">
                <span className="category-dot" />
                Personal correspondence<span className="demo-pill">Sample</span>
              </div>
              <h1 data-selectable>{message.subject}</h1>
              <div className="sender-details" data-selectable>
                <span className="sender-avatar">{initials(message.sender)}</span>
                <div>
                  <strong>{senderName(message.sender)}</strong>
                  <p>
                    to you <span>· Synthetic sender</span>
                  </p>
                </div>
                <time>{timeLabel(message.id)}</time>
              </div>
              <div className="email-body" data-selectable>
                {message.body.split("\n\n").map((paragraph, index) => (
                  // biome-ignore lint/suspicious/noArrayIndexKey: This synthetic preview list has no per-item component state or editable child controls.
                  <p key={index}>{paragraph}</p>
                ))}
              </div>
              <div className="reply-preview">
                <span className="your-avatar">Y</span>
                <button type="button" onClick={() => reply("reply")}>
                  Click here to reply…
                </button>
                <kbd>Compose preview</kbd>
              </div>
            </article>
          </div>
          <footer className="reader-footer">
            <Button
              variant="outline"
              title={shortcuts.label("reply")}
              onClick={() => reply("reply")}
            >
              <Reply />
              Reply
            </Button>
            <Button
              variant="ghost"
              title={shortcuts.label("replyAll")}
              onClick={() => reply("all")}
            >
              <ReplyAll />
              Reply all
            </Button>
            <Button
              variant="ghost"
              title={shortcuts.label("forward")}
              onClick={() => reply("forward")}
            >
              <Forward />
              Forward
            </Button>
            {developerMetrics && <PerformanceMetrics />}
          </footer>
        </>
      ) : (
        <div className="reader-welcome">
          <span className="welcome-mark">
            <InboxIcon />
          </span>
          <h2>A little room to think.</h2>
          <p>Select a conversation to settle in.</p>
          <span className="demo-pill">Your mail stays yours</span>
        </div>
      )}
    </section>
  );
}
