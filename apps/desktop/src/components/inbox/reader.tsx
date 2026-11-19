import { Button } from "@hotkey/ui";
import {
  ArchiveIcon as Archive,
  CircleIcon,
  FolderIcon,
  ForwardIcon as Forward,
  InboxIcon,
  MoreHorizontalIcon as MoreHorizontal,
  ReplyIcon as Reply,
  ReplyAllIcon as ReplyAll,
  StarIcon as Star,
  TrashIcon as Trash2,
} from "@hotkey/ui/icons";
import { useState } from "react";
import type { CommandId } from "../../lib/shortcuts/core";
import type { Mailbox_Serialize, Message, ReplyMode } from "../../lib/tauri/generated/bindings";
import { PerformanceMetrics } from "../performance-metrics";
import { useShortcuts } from "../shortcuts/provider";
import { useUiPreferences } from "../ui-preferences";
import { LabelPicker } from "./label-picker";
import { messageTime, senderAddress, senderName } from "./presentation";
import { SenderAvatar } from "./sender-avatar";

type ReaderProps = {
  message: Message | undefined;
  accountId: number | null;
  /** Why archive, trash and read changes are disabled, if they are. */
  organizeUnavailable: string | undefined;
  /** Why starring and labelling are disabled, if they are. */
  labelsUnavailable: string | undefined;
  /** The account's own labels, for the label picker. */
  labels: Mailbox_Serialize[];
  /** A change to the selected message is being recorded. */
  organizing: boolean;
  archive: () => void;
  trash: () => void;
  toggleRead: () => void;
  developerMetrics: boolean;
  toggleStar: () => void;
  toggleLabel: (label: Mailbox_Serialize, apply: boolean) => void;
  reply: (mode: ReplyMode) => void;
  openCommands: () => void;
};
export function MessageReader({
  message,
  accountId,
  organizeUnavailable,
  labelsUnavailable,
  labels,
  organizing,
  archive,
  trash,
  toggleRead,
  developerMetrics,
  toggleStar,
  toggleLabel,
  reply,
  openCommands,
}: ReaderProps) {
  const shortcuts = useShortcuts();
  const { showSenderIcons } = useUiPreferences();
  const [labelsOpen, setLabelsOpen] = useState(false);
  const starred = message?.starred ?? false;
  const appliedLabelIds = new Set(message?.mailboxIds ?? []);
  // Names the action with the first of its commands that has a key bound.
  function titleWithShortcut(action: string, ...commandIds: CommandId[]): string {
    const keys = commandIds.map((id) => shortcuts.label(id)).find((label) => label !== "");
    return keys ? `${action} · ${keys}` : action;
  }
  const readToggleTitle = message?.unread
    ? titleWithShortcut("Mark as read", "markRead", "toggleRead")
    : titleWithShortcut("Mark as unread", "markUnread", "toggleRead");
  const received = message ? messageTime(message.receivedAt, "full") : null;
  const address = message ? senderAddress(message.sender) : null;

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
            disabled={!message || labelsUnavailable !== undefined}
            title={labelsUnavailable ?? titleWithShortcut(starred ? "Remove star" : "Star", "star")}
            aria-label={starred ? "Remove star" : "Star"}
            aria-pressed={starred}
            onClick={toggleStar}
          >
            <Star style={{ opacity: starred ? 1 : 0.45 }} />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={!message || labelsUnavailable !== undefined || labels.length === 0}
            title={
              labelsUnavailable ?? (labels.length === 0 ? "This account has no labels." : "Labels")
            }
            aria-label="Labels"
            onClick={() => setLabelsOpen(true)}
          >
            <FolderIcon />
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
              <h1 data-selectable>{message.subject}</h1>
              <div className="sender-details" data-selectable>
                <SenderAvatar sender={message.sender} showIcons={showSenderIcons} />
                <div className="sender-identity">
                  <strong>{senderName(message.sender)}</strong>
                  {address && <span className="sender-address">{address}</span>}
                </div>
                {received && <time dateTime={received.dateTime}>{received.label}</time>}
              </div>
              <div className="email-body" data-selectable>
                {message.bodyComplete ? (
                  message.body.split("\n\n").map((paragraph, index) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: These plain-text paragraphs have no per-item component state or editable controls.
                    <p key={index}>{paragraph}</p>
                  ))
                ) : (
                  <p role="status">Waiting to download the message body…</p>
                )}
              </div>
              <div className="reply-preview">
                <span className="your-avatar">Y</span>
                <button type="button" onClick={() => reply("reply")}>
                  Click here to reply…
                </button>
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
      {labelsOpen && message && (
        <LabelPicker
          labels={labels}
          appliedLabelIds={appliedLabelIds}
          busy={organizing}
          onToggle={toggleLabel}
          onClose={() => setLabelsOpen(false)}
        />
      )}
    </section>
  );
}
