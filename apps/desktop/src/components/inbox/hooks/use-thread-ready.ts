import { useQueries } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";
import { messageAttachmentsQuery } from "../../../lib/attachments";
import { isThreadReady } from "../../../lib/reader-swap";
import type { MessageDetail } from "../../../lib/tauri/generated/bindings";

type ThreadReadyOptions = {
  accountId: number;
  /** The conversation's messages have loaded. */
  loaded: boolean;
  messages: readonly MessageDetail[];
  /** Whether each message is open, by message id. */
  expansion: ReadonlyMap<number, boolean>;
  onReady: (() => void) | undefined;
};

/**
 * Calls `onReady` while the conversation can be shown without anything arriving later: its
 * messages are loaded, every open message's frame has loaded and been sized, and its
 * attachments are known. Returns what a message's frame calls as it becomes ready or stops
 * being ready.
 */
export function useThreadReady({
  accountId,
  loaded,
  messages,
  expansion,
  onReady,
}: ThreadReadyOptions): (messageId: number, ready: boolean) => void {
  const [readyFrames, setReadyFrames] = useState<ReadonlySet<number>>(new Set());
  const attachments = useQueries({
    queries: messages.map((message) => ({
      ...messageAttachmentsQuery(accountId, message.id),
      enabled: message.bodyComplete,
    })),
  });
  const ready = isThreadReady(
    loaded,
    messages.map((message, index) => ({
      open: expansion.get(message.id) ?? false,
      bodyComplete: message.bodyComplete,
      needsFrame: message.bodyComplete && Boolean(message.html),
      frameReady: readyFrames.has(message.id),
      attachmentsKnown: !attachments[index]?.isPending,
    })),
  );
  useEffect(() => {
    if (ready) {
      onReady?.();
    }
  }, [ready, onReady]);
  return useCallback((messageId, frameReady) => {
    setReadyFrames((previous) => {
      if (previous.has(messageId) === frameReady) {
        return previous;
      }
      const next = new Set(previous);
      if (frameReady) {
        next.add(messageId);
      } else {
        next.delete(messageId);
      }
      return next;
    });
  }, []);
}
