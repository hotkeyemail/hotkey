import { Button } from "@hotkey/ui";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { outgoingQuery, secondsUntilSend, sendNoticeMilliseconds } from "../../lib/outgoing";
import type { OutgoingMessage } from "../../lib/tauri/generated/bindings";
import { useComposerControls, useComposerState } from "./provider";

/** How long "Message sent" stays before it goes away on its own. */
const SENT_NOTICE_MILLISECONDS = 4000;

/** The countdown redraws a few times a second so it never lags the engine's deadline. */
const COUNTDOWN_TICK_MILLISECONDS = 250;

/**
 * Follows the message the person just sent: a countdown with Undo while Rust still holds
 * it back, then what Rust reports about its delivery. The status comes from Rust's outgoing
 * queue; nothing here decides whether a message was delivered.
 */
export function SendStatus() {
  const { tracked } = useComposerState();
  if (!tracked) {
    return null;
  }
  // A new message restarts the countdown state instead of inheriting the old one.
  return <FollowedMessage key={tracked.queued.id} {...tracked} />;
}

function FollowedMessage({ accountId, queued }: { accountId: number; queued: OutgoingMessage }) {
  const controls = useComposerControls();
  const queue = useQuery({ ...outgoingQuery(accountId), refetchInterval: 1000 });
  const [undoError, setUndoError] = useState("");
  const [undoing, setUndoing] = useState(false);

  // While the queue is being read, a cached list may predate this message, so the answer
  // Rust gave to the send is the best state until a fresh list says otherwise.
  const listed = queue.data?.find((item) => item.id === queued.id);
  const listMayBeOutdated = queue.data === undefined || queue.isFetching;
  const entry = listed ?? (listMayBeOutdated ? queued : undefined);
  const countingDown = entry?.state === "scheduled";
  const now = useNow(countingDown);

  // A message that left the queue was undone elsewhere or has aged out of the list.
  const { stopTracking } = controls;
  // The notice is transient even if delivery waits offline. Rust's queue and the
  // shell's attention indicator retain failures after this reminder disappears.
  useEffect(() => {
    const timer = setTimeout(stopTracking, sendNoticeMilliseconds(queued.sendAfter, Date.now()));
    return () => clearTimeout(timer);
  }, [queued.sendAfter, stopTracking]);
  const gone = entry === undefined;
  const sent = entry?.state === "sent";
  useEffect(() => {
    if (gone) {
      stopTracking();
      return;
    }
    if (sent) {
      const timer = setTimeout(stopTracking, SENT_NOTICE_MILLISECONDS);
      return () => clearTimeout(timer);
    }
  }, [gone, sent, stopTracking]);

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
    <div role="status" className="shortcut-status send-status">
      <StatusText entry={entry} secondsLeft={seconds} />
      {undoError && <span role="alert">{undoError}</span>}
      {entry.canUndo && (
        <Button variant="ghost" size="sm" disabled={undoing} onClick={() => void undo()}>
          Undo
        </Button>
      )}
      {(entry.state === "failed" || entry.state === "uncertain") && (
        <Link
          className="send-status-link"
          to="/settings"
          search={{ section: "mailChanges", account: accountId }}
        >
          Review in Mail changes
        </Link>
      )}
      <Button variant="ghost" size="sm" onClick={controls.stopTracking}>
        Dismiss
      </Button>
    </div>
  );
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

/** The current time in milliseconds, redrawn while `active` so a countdown can follow it. */
function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) {
      return;
    }
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), COUNTDOWN_TICK_MILLISECONDS);
    return () => clearInterval(timer);
  }, [active]);
  return now;
}
