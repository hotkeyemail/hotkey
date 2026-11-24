import { memo, type RefObject, useCallback } from "react";
import { ThreadView } from "./thread";

type ReaderLayerProps = {
  /** Identifies the conversation, see `threadKey`. */
  conversationKey: string;
  accountId: number;
  threadId: number;
  subject: string;
  /** The conversation on screen; every other one is built out of sight. */
  showing: boolean;
  /** Attached to the scroll area of the conversation on screen. */
  scrollRef: RefObject<HTMLDivElement | null>;
  /** Tells the reader the conversation is ready to replace the one on screen. */
  ready: (key: string) => void;
};

/**
 * One conversation the reader holds. It re-renders only when its own props change, so a move
 * of the selection costs the layers that appear or change role, not every layer held.
 */
export const ReaderLayer = memo(function ReaderLayer({
  conversationKey,
  accountId,
  threadId,
  subject,
  showing,
  scrollRef,
  ready,
}: ReaderLayerProps) {
  const onReady = useCallback(() => ready(conversationKey), [ready, conversationKey]);
  return (
    <div
      ref={showing ? scrollRef : undefined}
      className={showing ? "reader-scroll" : "reader-incoming"}
      inert={!showing}
      aria-hidden={!showing}
    >
      <ThreadView
        accountId={accountId}
        threadId={threadId}
        subject={subject}
        onReady={showing ? undefined : onReady}
      />
    </div>
  );
});
