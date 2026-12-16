# Conversations, unread counts and the unified Inbox

Date: 2026-11-19

Accepted. Wires plan item 9, the per-account and unified parts of item 7, and the
unified-view part of item 12 (`docs/ui-wiring-plan.md`).

- **Conversation lists in the engine:** `Engine::conversation_page` lists a mailbox one
  row per thread. The row is the thread's newest message *in that mailbox* (a thread
  whose newest message is in Sent still shows in the Inbox while an earlier message is
  there), with the thread's total message count and unread count. The same call lists
  `ConversationScope::UnifiedInbox`: every readable account's Inbox merged in the one
  keyset order `(arrival time, account, message ID)`. Each account is walked with a
  bound adjusted for ties against another account's cursor, then the rows are merged,
  so paging neither skips nor repeats conversations that arrived at the same instant
  (tested). A unified page leaves out an account whose store failed to open or that
  cannot read mail; a single-account page reports the failure instead. Going back past
  the start shows a full first page, like message pages.
- **Not measured:** the conversation walk goes through `messages_by_arrival` and is
  meant for the Inbox and other large mailboxes; a sparse mailbox walks past most mail,
  and the "newest in the mailbox" test adds a lookup per candidate row. It has not been
  run against the 100,000-message storage-gate database. The unread filter keeps
  conversations with an unread message in the listed mailbox.
- **Threads in the reader:** `Engine::thread` returns every message of a thread, in any
  mailbox, oldest first, with text; the reader shows them all. The newest message and
  every unread one start open, older read ones collapse to a sender, time and one-line
  preview, and any can be opened or closed. The choice is decided once per message, so
  the automatic mark-read does not collapse a message under the reader.
- **Thread actions without a grouped operation:** the engine records one undoable
  operation per message, and there is no grouped operation. `Engine::execute_thread`
  applies a change as those ordinary operations: moves, labels and marking *read* reach
  every message of the thread (a half-archived thread would come back); marking
  *unread* and starring reach the newest message only, which is the message the row
  shows. If one message fails, the operations already recorded are undone before the
  error is returned, best effort. `organize_thread` returns one undo request per
  recorded operation, the notice offers a single Undo, and undoing sends them in turn;
  if one is refused the rest stay available. A truly atomic multi-message undo would need
  a grouped operation in the outbox and is not built.
- **Search rows:** search still returns messages. A result row acts on its message's
  whole thread (the same `organize_thread`) and opens the whole thread in the reader;
  it shows no message count because search does not know it. List `Message` rows now
  carry `threadId`.
- **Unread counts:** `Engine::unread_counts` returns, for each mailbox, how many
  *conversations* have an unread message in it (Gmail's convention for the Inbox). The
  sidebar shows it for the Inbox, Starred, Spam and the account's own labels, not for
  Sent, Drafts, Trash, Archive or All Mail. It sits under the account's query key, so
  `MailChanged` refreshes it with everything else.
- **Unified view and the last viewed account:** `?unified=true` (validated search
  parameter on the shell route) shows every Inbox together, with an "All inboxes"
  sidebar entry from the second account on (its count is the unified unread total).
  Rows name their account; every action, label list and reply uses the row's own
  account. A `mailbox` beside it means the person asked for that mailbox, so it wins.
  Search is per account in the engine, so the unified view disables the search box and
  says so instead of searching one account silently. There is no default-account
  preference: opening the Inbox without an account returns to the account viewed last,
  held in the query cache for the session (it is not persisted across launches), then
  the first. Replies and drafts already took their account from the message, so the
  composer's sending-account choice (plan item 12) is unchanged and still open.
- Not done: conversation-level search, grouped undo, persisting the last viewed account,
  per-mailbox conversation views other than keyset pages, and manual keyboard,
  VoiceOver or live Gmail checks of any of this.
