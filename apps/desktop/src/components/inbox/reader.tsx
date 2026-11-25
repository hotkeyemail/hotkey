import { Button } from "@hotkey/ui";
import {
  ArchiveIcon as Archive,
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
import { useEffect, useMemo, useRef, useState } from "react";
import type { FolderChoice, FolderCreation } from "../../lib/folder-actions";
import { type ReaderTarget, readerTarget } from "../../lib/reader-swap";
import type { CommandId } from "../../lib/shortcuts/core";
import type {
  Mailbox_Serialize,
  MailboxStarColor,
  Message,
  ReplyMode,
} from "../../lib/tauri/generated/bindings";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { FolderPicker } from "./folder-picker";
import { useReaderLayers } from "./hooks/use-reader-layers";
import { ReaderLayer } from "./reader-layer";
import { ReaderPreview } from "./reader-preview";

/** Describes the disabled actions in text, so the reason is not only a tooltip. */
const ACTION_NOTE_ID = "reader-action-note";

type ReaderProps = {
  /** The conversation's newest message in the list. The reader shows the whole thread. */
  message: Message | undefined;
  /** The account the conversation belongs to. */
  accountId: number;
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
  toggleStar: () => void;
  /** Moves the conversation into the folder. */
  moveToFolder: (folder: FolderChoice) => Promise<boolean>;
  reply: (mode: ReplyMode) => void;
  openCommands: () => void;
  /** Conversations near the selected one, built out of sight so they open already rendered. */
  neighbours: readonly ReaderTarget[];
  /** The selection was reached by stepping through the list, so it may be one of a run. */
  stepping: boolean;
};
export function MessageReader({
  message,
  accountId,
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
  toggleStar,
  moveToFolder,
  reply,
  openCommands,
  neighbours,
  stepping,
}: ReaderProps) {
  const shortcuts = useShortcuts();
  const threadId = message?.threadId;
  const subject = message?.subject;
  const selected = useMemo(
    () =>
      threadId === undefined || subject === undefined
        ? null
        : readerTarget(accountId, threadId, subject),
    [accountId, threadId, subject],
  );
  const { layers, held, ready, previewing } = useReaderLayers(selected, neighbours, stepping);
  const [scrollRef, subjectHidden] = useSubjectScrolledAway(layers.committed?.key ?? null);
  // The buttons act on the selection, so they wait until the conversation they act on is the one
  // on screen.
  const swapping = (layers.committed?.key ?? null) !== (selected?.key ?? null);
  // The picker belongs to the conversation it was opened on, and closes when another is selected.
  const selectionKey = selected?.key ?? null;
  const [pickerFor, setPickerFor] = useState<string | null>(null);
  const foldersOpen = pickerFor !== null && pickerFor === selectionKey;
  const setFoldersOpen = (open: boolean) => setPickerFor(open ? selectionKey : null);
  const starred = (message?.starred ?? false) || starColor !== undefined;
  // Names the action with the first of its commands that has a key bound.
  function titleWithShortcut(action: string, ...commandIds: CommandId[]): string {
    const keys = commandIds.map((id) => shortcuts.label(id)).find((label) => label !== "");
    return keys ? `${action} · ${keys}` : action;
  }
  const spamActionName = inSpam ? "Not spam" : "Report spam";
  // With no message open the empty state already explains why nothing can be done.
  const actionNote = message
    ? describeUnavailableActions(organizeUnavailable, spamUnavailable, starUnavailable)
    : "";
  const describedBy = (reason: string | undefined) => (reason ? ACTION_NOTE_ID : undefined);
  useEffect(() =>
    shortcuts.register("moveToFolder", {
      run: () => setFoldersOpen(true),
      unavailable: message ? organizeUnavailable : "No message is selected.",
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
            disabled={swapping || organizeUnavailable !== undefined}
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
            disabled={swapping || organizeUnavailable !== undefined}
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
            disabled={swapping || spamUnavailable !== undefined}
            title={spamUnavailable ?? titleWithShortcut(spamActionName, "spam")}
            aria-label={spamActionName}
            aria-describedby={describedBy(spamUnavailable)}
            onClick={reportSpam}
          >
            <Spam />
          </Button>
          <span className="toolbar-divider" />
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={swapping || !message || starUnavailable !== undefined}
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
            disabled={swapping || !message || organizeUnavailable !== undefined}
            title={organizeUnavailable ?? titleWithShortcut("Move to folder", "moveToFolder")}
            aria-label="Move to folder"
            aria-describedby={describedBy(organizeUnavailable)}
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
      {layers.committed ? (
        <>
          {/* The conversation on screen stays until the next one is built behind it. Keyed so
              each opens at its top, and so the incoming one is kept, not rebuilt, when it
              replaces the other. */}
          <div className="reader-body">
            {held.map((layer) => (
              <ReaderLayer
                key={layer.key}
                conversationKey={layer.key}
                accountId={layer.accountId}
                threadId={layer.threadId}
                subject={layer.subject}
                showing={layer.key === layers.committed?.key}
                covered={previewing}
                incoming={layer.key === layers.incoming?.key}
                scrollRef={scrollRef}
                ready={ready}
              />
            ))}
            {previewing && message && <ReaderPreview accountId={accountId} message={message} />}
          </div>
          <footer className="reader-footer">
            <Button
              variant="outline"
              disabled={swapping}
              title={shortcuts.label("reply")}
              onClick={() => reply("reply")}
            >
              <Reply />
              Reply
            </Button>
            <Button
              variant="ghost"
              disabled={swapping}
              title={shortcuts.label("replyAll")}
              onClick={() => reply("all")}
            >
              <ReplyAll />
              Reply all
            </Button>
            <Button
              variant="ghost"
              disabled={swapping}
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

/**
 * Whether the open conversation's subject has scrolled up out of the reader, so the toolbar can
 * carry it instead. An observer on the subject avoids measuring layout on every scroll event.
 */
function useSubjectScrolledAway(threadKey: string | null) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [hidden, setHidden] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: each conversation remounts the scroll area, so its subject is observed afresh.
  useEffect(() => {
    setHidden(false);
    const root = scrollRef.current;
    const subject = root?.querySelector("h1");
    if (!root || !subject) {
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry) {
          setHidden(
            !entry.isIntersecting &&
              entry.boundingClientRect.bottom <= (entry.rootBounds?.top ?? 0),
          );
        }
      },
      { root },
    );
    observer.observe(subject);
    return () => observer.disconnect();
  }, [threadKey]);
  return [scrollRef, hidden] as const;
}

/** The distinct reasons some actions are disabled, as one sentence per reason. */
function describeUnavailableActions(...reasons: (string | undefined)[]): string {
  const distinct = new Set(reasons.filter((reason) => reason !== undefined));
  return [...distinct].join(" ");
}
