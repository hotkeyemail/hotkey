# Mail model and keyset pages implemented

Date: 2026-11-18

Build step 2 of the [email engine design](../engine/README.md#build-order):

- Migration 0002 replaces the single-folder schema: mailboxes (optional fixed
  role, opaque provider reference), threads (optional provider reference),
  messages with arrival time, set membership, server locations, and pending
  operations made of `add_mailbox` / `remove_mailbox` / `set_unread` deltas. It
  carries existing mail and pending changes over; accounts without mail get no
  invented mailboxes, so their mailboxes come from the provider.
- The `multi_membership` capability selects label rules (archive removes the
  Inbox label, other labels stay) or folder rules (a move replaces the folder).
  Inbox/Archive/Trash remain the derived view the interface organizes by.
- Undo is `RestoreMailboxes` with the exact previous mailboxes rather than a
  folder move, so undoing on a folder provider returns a message to its original
  custom folder. The frontend sends the undo back unchanged.
- A message whose server location is stored is not stored again. Matching copies
  across IMAP folders by Message-ID and content fingerprint waits for MIME parsing.
- Pages are keyset-based, newest first, by (arrival, account, message). Over IPC a
  cursor is an opaque string Rust returned (`<arrival>.<message id>`): it never
  names an account (it belongs to the requested one), the frontend never builds
  or parses it, and it avoids 64-bit integers, which the bindings cannot carry.
  Going back past the start shows the full newest page. The inbox footer shows
  "n of total"; position ranges are not computed.
