/**
 * How long a conversation stays selected before it counts as opened. Moving through the
 * list with the keyboard selects every conversation in passing; without a delay each one
 * would be marked read.
 */
const OPEN_DELAY_MS = 1000;

/** Runs a callback after a delay in milliseconds. Returns the way to cancel it. */
type Schedule = (delay: number, callback: () => void) => () => void;

/** Which opened conversations to mark read, each at most once. */
export type ReadOnOpen = {
  /** Calls `markRead` once the conversation has stayed open. Returns the way to say it closed. */
  open: (key: string, markRead: () => void) => () => void;
  /** Keeps a conversation the person marked unread that way, even while it is open. */
  keepUnread: (key: string) => void;
};

export function createReadOnOpen(schedule: Schedule): ReadOnOpen {
  const settled = new Set<string>();
  return {
    open: (key, markRead) =>
      schedule(OPEN_DELAY_MS, () => {
        if (!settled.has(key)) {
          settled.add(key);
          markRead();
        }
      }),
    keepUnread: (key) => {
      settled.add(key);
    },
  };
}
