import { useQueries } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";
import { messageAttachmentsQuery } from "../../lib/attachments";
import { isThreadReady } from "../../lib/reader-swap";
import type { MessageDetail } from "../../lib/tauri/generated/bindings";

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
 * attachments are known. Returns what a message's frame calls once it is ready.
 */
export function useThreadReady({
  accountId,
  loaded,
  messages,
  expansion,
  onReady,
}: ThreadReadyOptions): (messageId: number) => void {
  const [framed, setFramed] = useState<ReadonlySet<number>>(new Set());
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
      needsFrame: message.bodyComplete && Boolean(message.html),
      frameReady: framed.has(message.id),
      attachmentsKnown: !message.bodyComplete || !attachments[index]?.isPending,
    })),
  );
  useEffect(() => {
    if (ready) {
      onReady?.();
    }
  }, [ready, onReady]);
  return useCallback(
    (messageId) =>
      setFramed((previous) =>
        previous.has(messageId) ? previous : new Set(previous).add(messageId),
      ),
    [],
  );
}
