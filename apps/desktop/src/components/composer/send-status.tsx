import { Button, ToastBody, ToastTitle } from "@hotkey/ui";
import { CheckIcon, ErrorIcon, SentIcon } from "@hotkey/ui/icons";
import { useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";
import { outgoingQuery, secondsUntilSend, sendNoticeMilliseconds } from "../../lib/outgoing";
import type { OutgoingMessage } from "../../lib/tauri/generated/bindings";
import { appToasts } from "../../lib/toasts";
import { useComposerControls } from "./hooks/use-composer-controls";
import { useNow } from "./hooks/use-now";

/** How long "Message sent" stays before it goes away on its own. */
const SENT_NOTICE_MILLISECONDS = 4000;

/**
 * Follows the message the person just sent: a countdown with Undo while Rust still holds
 * it back, then what Rust reports about its delivery. The status comes from Rust's outgoing
 * queue; nothing here decides whether a message was delivered.
 */
export function SendToast({
  toastId,
  accountId,
  queued,
}: {
  toastId: string;
  accountId: number;
  queued: OutgoingMessage;
}) {
  const controls = useComposerControls();
  const queue = useQuery({ ...outgoingQuery(accountId), refetchInterval: 1000 });
  const [undoError, setUndoError] = useState("");
  const [undoing, setUndoing] = useState(false);
  const close = useCallback(() => appToasts.close(toastId), [toastId]);

  // While the queue is being read, a cached list may predate this message, so the answer
  // Rust gave to the send is the best state until a fresh list says otherwise.
  const listed = queue.data?.find((item) => item.id === queued.id);
  const listMayBeOutdated = queue.data === undefined || queue.isFetching;
  const entry = listed ?? (listMayBeOutdated ? queued : undefined);
  const countingDown = entry?.state === "scheduled";
  const now = useNow(countingDown);

  const gone = entry === undefined;
  const sent = entry?.state === "sent";
  const [noticeDeadline, setNoticeDeadline] = useState(() => ({
    sendAfter: queued.sendAfter,
    at: Date.now() + sendNoticeMilliseconds(queued.sendAfter, Date.now()),
  }));
  if (noticeDeadline.sendAfter !== queued.sendAfter) {
    const now = Date.now();
    setNoticeDeadline({
      sendAfter: queued.sendAfter,
      at: now + sendNoticeMilliseconds(queued.sendAfter, now),
    });
  }
  useEffect(() => {
    if (gone) {
      close();
      return;
    }
    const remaining = Math.max(0, noticeDeadline.at - Date.now());
    const delay = sent ? Math.min(remaining, SENT_NOTICE_MILLISECONDS) : remaining;
    const timer = setTimeout(close, delay);
    return () => clearTimeout(timer);
  }, [gone, sent, close, noticeDeadline]);

  if (!entry) {
    return null;
  }

  async function undo() {
    setUndoing(true);
    setUndoError("");
    const failure = await controls.takeBack(accountId, queued.id, "undo");
    setUndoing(false);
    if (failure) {
      setUndoError(failure);
    }
  }

  const seconds = secondsUntilSend(entry.sendAfter, now);
  return (
    <>
      <ToastBody icon={<StateIcon state={entry.state} />}>
        <ToastTitle className="font-semibold" render={<div />}>
          <StatusText entry={entry} secondsLeft={seconds} />
        </ToastTitle>
        {undoError && <p role="alert">{undoError}</p>}
      </ToastBody>
      {entry.canUndo && (
        <Button variant="secondary" disabled={undoing} onClick={() => void undo()}>
          Undo
        </Button>
      )}
    </>
  );
}

function StateIcon({ state }: { state: OutgoingMessage["state"] }) {
  if (state === "failed" || state === "uncertain") {
    return <ErrorIcon />;
  }
  if (state === "sent") {
    return <CheckIcon />;
  }
  return <SentIcon />;
}

function StatusText({ entry, secondsLeft }: { entry: OutgoingMessage; secondsLeft: number }) {
  switch (entry.state) {
    case "scheduled":
      return secondsLeft > 0 ? <p>Sending in {secondsLeft}s</p> : <p>Sending…</p>;
    case "sending":
      return <p>Sending…</p>;
    case "sent":
      return <p>Message sent.</p>;
    case "failed":
      return <p>The provider refused this message. Nothing was sent.</p>;
    case "uncertain":
      return <p>This message may or may not have been sent.</p>;
  }
}
