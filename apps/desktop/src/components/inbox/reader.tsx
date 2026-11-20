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
  SpamIcon as Spam,
  StarIcon as Star,
  TrashIcon as Trash2,
} from "@hotkey/ui/icons";
import { useEffect, useState } from "react";
import type { CommandId } from "../../lib/shortcuts/core";
import type {
  Mailbox_Serialize,
  MailboxStarColor,
  Message,
  ReplyMode,
} from "../../lib/tauri/generated/bindings";
import { useShortcuts } from "../shortcuts/provider";
import { LabelPicker } from "./label-picker";
import { ThreadView } from "./thread";

/** Describes the disabled actions in text, so the reason is not only a tooltip. */
const ACTION_NOTE_ID = "reader-action-note";

type ReaderProps = {
  /** The conversation's newest message in the list. The reader shows the whole thread. */
  message: Message | undefined;
  /** Some message of the conversation is unread. */
  unread: boolean;
  /** The account the conversation belongs to. */
  accountId: number;
  /** The account's name, shown when the list merges several accounts. */
  accountLabel?: string;
  /** What the reader says when no message is open. */
  emptyMessage: string;
  /** Why archive, trash and read changes are disabled, if they are. */
  organizeUnavailable: string | undefined;
  /** Why starring and labelling are disabled, if they are. */
  labelsUnavailable: string | undefined;
  /** The account's own labels, for the label picker. */
  labels: Mailbox_Serialize[];
  /** The color of the message's star, when it carries a colored star. */
  starColor?: MailboxStarColor;
  /** A change to the selected message is being recorded. */
  organizing: boolean;
  archive: () => void;
  trash: () => void;
  /** Reports the message as spam, or marks it as not spam when it is in Spam. */
  reportSpam: () => void;
  inSpam: boolean;
  /** Why reporting spam is disabled, if it is. */
  spamUnavailable: string | undefined;
  /** Creates a label, resolving to an error message or null once it is created and applied. */
  createLabel: (name: string) => Promise<string | null>;
  toggleRead: () => void;
  toggleStar: () => void;
  toggleLabel: (label: Mailbox_Serialize, apply: boolean) => void;
  /** Puts the conversation in the label and takes it out of the Inbox. */
  moveToLabel: (label: Mailbox_Serialize) => void;
  reply: (mode: ReplyMode) => void;
  openCommands: () => void;
};
export function MessageReader({
  message,
  unread,
  accountId,
  accountLabel,
  emptyMessage,
  organizeUnavailable,
  labelsUnavailable,
  labels,
  starColor,
  organizing,
  archive,
  trash,
  reportSpam,
  inSpam,
  spamUnavailable,
  createLabel,
  toggleRead,
  toggleStar,
  toggleLabel,
  moveToLabel,
  reply,
  openCommands,
}: ReaderProps) {
  const shortcuts = useShortcuts();
  const [labelsOpen, setLabelsOpen] = useState(false);
  const starred = message?.starred ?? false;
  const appliedLabelIds = new Set(message?.mailboxIds ?? []);
  // Names the action with the first of its commands that has a key bound.
  function titleWithShortcut(action: string, ...commandIds: CommandId[]): string {
    const keys = commandIds.map((id) => shortcuts.label(id)).find((label) => label !== "");
    return keys ? `${action} · ${keys}` : action;
  }
  const readToggleTitle = unread
    ? titleWithShortcut("Mark as read", "markRead", "toggleRead")
    : titleWithShortcut("Mark as unread", "markUnread", "toggleRead");
  // An account with no labels yet can still open the picker to create one.
  const labelPickerUnavailable = labelsUnavailable;
  const spamActionName = inSpam ? "Not spam" : "Report spam";
  // With no message open the empty state already explains why nothing can be done.
  const actionNote = message
    ? describeUnavailableActions(organizeUnavailable, spamUnavailable, labelPickerUnavailable)
    : "";
  const describedBy = (reason: string | undefined) => (reason ? ACTION_NOTE_ID : undefined);
  useEffect(() =>
    shortcuts.register("openLabels", {
      run: () => setLabelsOpen(true),
      unavailable: message ? labelPickerUnavailable : "No message is selected.",
    }),
  );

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
            aria-describedby={describedBy(organizeUnavailable)}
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
            aria-describedby={describedBy(organizeUnavailable)}
            onClick={trash}
          >
            <Trash2 />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={spamUnavailable !== undefined}
            title={spamUnavailable ?? titleWithShortcut(spamActionName, "spam")}
            aria-label={spamActionName}
            aria-describedby={describedBy(spamUnavailable)}
            onClick={reportSpam}
          >
            <Spam />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={organizeUnavailable !== undefined}
            title={organizeUnavailable ?? readToggleTitle}
            aria-label={unread ? "Mark as read" : "Mark as unread"}
            aria-describedby={describedBy(organizeUnavailable)}
            onClick={toggleRead}
          >
            <CircleIcon style={{ opacity: unread ? 1 : 0.45 }} />
          </Button>
          <span className="toolbar-divider" />
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={!message || labelsUnavailable !== undefined}
            title={labelsUnavailable ?? titleWithShortcut(starred ? "Remove star" : "Star", "star")}
            aria-label={starred ? "Remove star" : "Star"}
            aria-pressed={starred}
            aria-describedby={describedBy(labelsUnavailable)}
            onClick={toggleStar}
          >
            <Star
              style={{ opacity: starred ? 1 : 0.45 }}
              data-star-color={starred ? starColor : undefined}
            />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={!message || labelPickerUnavailable !== undefined}
            title={labelPickerUnavailable ?? "Labels"}
            aria-label="Labels"
            aria-describedby={describedBy(labelPickerUnavailable)}
            onClick={() => setLabelsOpen(true)}
          >
            <FolderIcon />
          </Button>
        </div>
        <Button
          className="reader-menu-button"
          variant="ghost"
          size="icon-sm"
          aria-label="Open command menu"
          onClick={() => openCommands()}
        >
          <MoreHorizontal />
        </Button>
      </header>
      {actionNote && (
        <p id={ACTION_NOTE_ID} className="reader-note">
          {actionNote}
        </p>
      )}
      {message ? (
        <>
          <div className="reader-scroll">
            {accountLabel && <p className="reader-account">{`In ${accountLabel}`}</p>}
            <ThreadView
              key={`${accountId}:${message.threadId}`}
              accountId={accountId}
              threadId={message.threadId}
              subject={message.subject}
            />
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
          </footer>
        </>
      ) : (
        <div className="reader-welcome">
          <span className="welcome-mark">
            <InboxIcon />
          </span>
          <h2>No message open</h2>
          <p>{emptyMessage}</p>
        </div>
      )}
      {labelsOpen && message && (
        <LabelPicker
          labels={labels}
          appliedLabelIds={appliedLabelIds}
          busy={organizing}
          onToggle={toggleLabel}
          onMove={moveToLabel}
          onCreate={createLabel}
          onClose={() => setLabelsOpen(false)}
        />
      )}
    </section>
  );
}

/** The distinct reasons some actions are disabled, as one sentence per reason. */
function describeUnavailableActions(...reasons: (string | undefined)[]): string {
  const distinct = new Set(reasons.filter((reason) => reason !== undefined));
  return [...distinct].join(" ");
}
