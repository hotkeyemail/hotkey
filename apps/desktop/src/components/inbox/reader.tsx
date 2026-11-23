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
import { type UIEvent, useEffect, useState } from "react";
import type { FolderChoice, FolderCreation } from "../../lib/folder-actions";
import type { CommandId } from "../../lib/shortcuts/core";
import type {
  Mailbox_Serialize,
  MailboxStarColor,
  Message,
  ReplyMode,
} from "../../lib/tauri/generated/bindings";
import { useShortcuts } from "../shortcuts/provider";
import { FolderPicker } from "./folder-picker";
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
  /** Why starring is disabled, if it is. */
  starUnavailable: string | undefined;
  /** The account's own folders, for the folder picker. */
  folders: Mailbox_Serialize[];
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
  /** Creates a folder, resolving to an error message or null once it is created and moved to. */
  createFolder: (name: string) => Promise<FolderCreation>;
  toggleRead: () => void;
  toggleStar: () => void;
  /** Moves the conversation into the folder. */
  moveToFolder: (folder: FolderChoice) => Promise<boolean>;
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
  starUnavailable,
  folders,
  starColor,
  organizing,
  archive,
  trash,
  reportSpam,
  inSpam,
  spamUnavailable,
  createFolder,
  toggleRead,
  toggleStar,
  moveToFolder,
  reply,
  openCommands,
}: ReaderProps) {
  const shortcuts = useShortcuts();
  const [foldersOpen, setFoldersOpen] = useState(false);
  const starred = (message?.starred ?? false) || starColor !== undefined;
  // Names the action with the first of its commands that has a key bound.
  function titleWithShortcut(action: string, ...commandIds: CommandId[]): string {
    const keys = commandIds.map((id) => shortcuts.label(id)).find((label) => label !== "");
    return keys ? `${action} · ${keys}` : action;
  }
  const readToggleTitle = unread
    ? titleWithShortcut("Mark as read", "markRead", "toggleRead")
    : titleWithShortcut("Mark as unread", "markUnread", "toggleRead");
  // An account with no folders yet can still open the picker to create one.
  const folderPickerUnavailable = organizeUnavailable;
  const spamActionName = inSpam ? "Not spam" : "Report spam";
  // With no message open the empty state already explains why nothing can be done.
  const actionNote = message
    ? describeUnavailableActions(organizeUnavailable, spamUnavailable, starUnavailable)
    : "";
  const describedBy = (reason: string | undefined) => (reason ? ACTION_NOTE_ID : undefined);
  // The thread's own subject scrolled out of view, so the toolbar carries it instead.
  const [subjectHidden, setSubjectHidden] = useState(false);
  const threadId = message?.threadId;
  // biome-ignore lint/correctness/useExhaustiveDependencies: A different conversation starts with its subject in view.
  useEffect(() => setSubjectHidden(false), [accountId, threadId]);
  function trackSubject(event: UIEvent<HTMLDivElement>) {
    const subject = event.currentTarget.querySelector("h1");
    if (subject) {
      setSubjectHidden(
        subject.getBoundingClientRect().bottom < event.currentTarget.getBoundingClientRect().top,
      );
    }
  }
  useEffect(() =>
    shortcuts.register("moveToFolder", {
      run: () => setFoldersOpen(true),
      unavailable: message ? folderPickerUnavailable : "No message is selected.",
    }),
  );

  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: The reader is a programmatic keyboard focus destination for the reader shortcut.
    <section className="reader" aria-label="Message reader" tabIndex={0}>
      <header className="reader-toolbar" data-tauri-drag-region>
        <div className="reader-actions" data-hidden={subjectHidden} inert={subjectHidden}>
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
            disabled={!message || starUnavailable !== undefined}
            title={starUnavailable ?? titleWithShortcut(starred ? "Remove star" : "Star", "star")}
            aria-label={starred ? "Remove star" : "Star"}
            aria-pressed={starred}
            aria-describedby={describedBy(starUnavailable)}
            onClick={toggleStar}
          >
            <Star style={{ opacity: starred ? 1 : 0.45 }} data-star-color={starColor} />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={!message || folderPickerUnavailable !== undefined}
            title={folderPickerUnavailable ?? titleWithShortcut("Move to folder", "moveToFolder")}
            aria-label="Move to folder"
            aria-describedby={describedBy(folderPickerUnavailable)}
            onClick={() => setFoldersOpen(true)}
          >
            <FolderIcon />
          </Button>
        </div>
        <p className="reader-subject" data-visible={subjectHidden} aria-hidden="true">
          {message?.subject}
        </p>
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
          <div className="reader-scroll" onScroll={trackSubject}>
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
      {foldersOpen && message && (
        <FolderPicker
          folders={folders}
          busy={organizing}
          onMove={moveToFolder}
          onCreate={createFolder}
          onClose={() => setFoldersOpen(false)}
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
