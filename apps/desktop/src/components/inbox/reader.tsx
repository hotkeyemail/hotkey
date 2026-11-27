import { Button, Kbd } from "@hotkey/ui";
import {
  ForwardIcon as Forward,
  InboxIcon,
  ReplyIcon as Reply,
  ReplyAllIcon as ReplyAll,
} from "@hotkey/ui/icons";
import { useCallback, useMemo, useRef } from "react";
import { createAndMoveFolder, type FolderChoice } from "../../lib/folder-actions";
import { type ReaderTarget, readerTarget } from "../../lib/reader-swap";
import type { Message, ReplyMode } from "../../lib/tauri/generated/bindings";
import type { ReplyTarget } from "../composer/context";
import { useUiPreferences } from "../preferences/hooks/use-ui-preferences";
import { useShortcutActions } from "../shortcuts/hooks/use-shortcut-actions";
import { useShortcuts } from "../shortcuts/hooks/use-shortcuts";
import { useReaderLayers } from "./hooks/use-reader-layers";
import { useSubjectScrolledAway } from "./hooks/use-subject-scrolled-away";
import { ReaderHeader } from "./reader-header";
import { ReaderHeaderLogo } from "./reader-header-logo";
import { ReaderLayer } from "./reader-layer";
import { ReaderPreview } from "./reader-preview";

type ReaderProps = {
  /** The conversation's newest message in the list. The reader shows the whole thread. */
  message: Message | undefined;
  pinnedReply: ReplyTarget | undefined;
  /** The account the conversation belongs to. */
  accountId: number;
  /** What the reader says when no message is open. */
  emptyMessage: string;
  /** Why moving the conversation is disabled, if it is. */
  organizeUnavailable: string | undefined;
  /** A change to the selected message is being recorded. */
  organizing: boolean;
  createFolder: (name: string) => Promise<number>;
  /** Moves the conversation into the folder. */
  moveToFolder: (folder: FolderChoice) => Promise<boolean>;
  reply: (mode: ReplyMode) => void;
  /** Conversations near the selected one, built out of sight so they open already rendered. */
  neighbours: readonly ReaderTarget[];
  /** The selection was reached by stepping through the list, so it may be one of a run. */
  stepping: boolean;
};
export function MessageReader({
  message,
  pinnedReply,
  accountId,
  emptyMessage,
  organizeUnavailable,
  organizing,
  createFolder,
  moveToFolder,
  reply,
  neighbours,
  stepping,
}: ReaderProps) {
  const shortcuts = useShortcuts();
  const { openPalettePage } = useUiPreferences();
  const threadId = pinnedReply?.threadId ?? message?.threadId;
  const subject = pinnedReply?.subject ?? message?.subject;
  const readerAccountId = pinnedReply?.accountId ?? accountId;
  const selected = useMemo(
    () =>
      threadId === undefined || subject === undefined
        ? null
        : readerTarget(readerAccountId, threadId, subject),
    [readerAccountId, threadId, subject],
  );
  const { layers, held, ready, previewing } = useReaderLayers(selected, neighbours, stepping);
  const [scrollRef, subjectHidden] = useSubjectScrolledAway(layers.committed?.key ?? null);
  // The reply buttons act on the selection, so they wait until the conversation they act on is
  // the one on screen.
  const swapping = (layers.committed?.key ?? null) !== (selected?.key ?? null);
  const selectionKey = message ? selected?.key : undefined;
  const moveSelection = useRef<symbol | null>(null);
  const attachReader = useCallback(
    (reader: HTMLElement | null) => {
      moveSelection.current = reader && selectionKey ? Symbol(selectionKey) : null;
    },
    [selectionKey],
  );

  function openMovePalette() {
    const origin = moveSelection.current;
    if (!origin) {
      return;
    }
    const isCurrent = () => moveSelection.current === origin;
    openPalettePage(
      {
        kind: "folderMove",
        request: {
          accountId,
          isCurrent,
          onCreate: (name) => createAndMoveFolder(name, createFolder, moveToFolder, isCurrent),
          onMove: moveToFolder,
        },
      },
      true,
    );
  }

  useShortcutActions([
    [
      "moveToFolder",
      {
        run: openMovePalette,
        unavailable: !message
          ? "No message is selected."
          : organizing
            ? "A message change is in progress."
            : organizeUnavailable,
      },
    ],
  ]);

  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: The reader is a programmatic keyboard focus destination for the reader shortcut.
    <section ref={attachReader} className="reader" aria-label="Message reader" tabIndex={0}>
      <div className="reader-drag-region" data-tauri-drag-region aria-hidden="true" />
      {layers.committed && (
        <ReaderHeader
          key={layers.committed.key}
          subject={layers.committed.subject}
          visible={subjectHidden && !swapping}
          logo={
            <ReaderHeaderLogo
              accountId={layers.committed.accountId}
              threadId={layers.committed.threadId}
            />
          }
        />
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
              disabled={swapping}
              title={shortcuts.label("reply")}
              onClick={() => reply("reply")}
            >
              <Reply />
              Reply
              {shortcuts.label("reply") && (
                <Kbd
                  aria-hidden
                  className="border-0 shrink-0 bg-current/15 whitespace-nowrap text-inherit"
                >
                  {shortcuts.label("reply")}
                </Kbd>
              )}
            </Button>
            <Button
              variant="outline"
              disabled={swapping}
              title={shortcuts.label("replyAll")}
              onClick={() => reply("all")}
            >
              <ReplyAll />
              Reply all
              {shortcuts.label("replyAll") && (
                <Kbd
                  aria-hidden
                  className="border-0 shrink-0 bg-current/15 whitespace-nowrap text-inherit"
                >
                  {shortcuts.label("replyAll")}
                </Kbd>
              )}
            </Button>
            <Button
              variant="outline"
              disabled={swapping}
              title={shortcuts.label("forward")}
              onClick={() => reply("forward")}
            >
              <Forward />
              Forward
              {shortcuts.label("forward") && (
                <Kbd
                  aria-hidden
                  className="border-0 shrink-0 bg-current/15 whitespace-nowrap text-inherit"
                >
                  {shortcuts.label("forward")}
                </Kbd>
              )}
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
    </section>
  );
}
