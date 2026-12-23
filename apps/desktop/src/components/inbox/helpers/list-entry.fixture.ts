import { type ListEntry, threadKey } from "../../../lib/conversations";

/** A read conversation of one message, for tests. Its message is ten times its thread. */
export function entryOf(threadId: number, accountId = 1): ListEntry {
  return {
    key: threadKey(accountId, threadId),
    accountId,
    messageCount: 1,
    unreadCount: 0,
    message: {
      id: threadId * 10,
      threadId,
      sender: { name: "Ada", address: "ada@example.com" },
      subject: `Subject ${threadId}`,
      snippet: "",
      bodyComplete: true,
      receivedAt: "0",
      unread: false,
      starred: false,
      mailboxIds: [1],
    },
  };
}
