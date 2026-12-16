# Sending, real stars and mailbox navigation in the desktop

Date: 2026-11-19

The desktop now uses engine step 6 (Gmail actions, sending with undo, uncertain-send
recovery) in place of the session previews.

- **Stars** are the engine's `SetStarred` change with an undo receipt, sent through
  `organize_message` like every other organizing change. The session-only star
  preview (`toggle_star`, `SessionPreview.stars`) is removed from the engine and IPC.
  Starring and labelling are refused, and their controls disabled with a reason, on
  accounts without `multi_membership`.
- **Sending:** the composer's Send queues the draft with `send_message` behind the
  engine's default undo window (the IPC also accepts a window in seconds; the engine
  caps it). The undo notice counts down to the engine's `send_after` and calls
  `undo_send`, which returns the draft into the composer. Outgoing state (queued,
  sending, sent, failed, uncertain) comes from `outgoing_messages` and is shown next
  to the organizing changes in Settings → Accounts → Mail changes with Undo, Send
  again, Mark as sent and Discard. An uncertain message says it may or may not have
  been sent and that sending again may duplicate it. A transport failure during any
  outgoing command never invites repeating it; the person is sent to Mail changes.
- **Replies** come from the engine's `draft_reply` (recipients, subject and threading).
  `prepare_reply` is removed from IPC.
- **Composer buffer moved from the Rust session preview to React.** The engine's
  `DraftPreview` has no Cc, Bcc or reply target, so a reply could not survive closing
  and reopening the dialog there. The composer's full buffer now lives in a React
  provider as an unacknowledged editing buffer: it survives closing the dialog but not
  quitting. Starting a reply, or taking back a message from the queue, never overwrites
  work in progress; the action is refused with a plain message first. An untouched
  prefilled reply can be replaced. The Rust `session`, `update_draft` and `discard_draft`
  commands remain registered but nothing in the frontend uses them; durable drafts
  (M1) are to replace both. **Needs a product/architecture decision:** this departs
  from the earlier plan to keep the temporary composer in Rust. (Superseded: the
  session commands are removed and drafts are durable; see
  [Durable drafts in the desktop](0043-durable-drafts-in-the-desktop.md).)
- **Body format:** the Markdown source is sent as the plain-text body. The
  `multipart/alternative` rendering recorded in the Markdown composer decision is still
  to be built.
- **Mailbox navigation** replaces the `starred` search parameter with `mailbox` (a
  positive mailbox ID, validated; Rust rejects an ID the account lacks). The sidebar
  lists Inbox, then the account's Starred, Sent, Drafts, Archive, All Mail and Trash
  mailboxes when they exist, then its own labels (folders on folder providers). Any
  mailbox pages with the same keyset paging as the Inbox (`mailbox_page`). A label
  picker in the reader applies or removes labels.
- Not done: a keyboard command for labels, choosing the sending account in the
  composer, Spam as a navigation entry, unified multi-account views, and manual
  keyboard, VoiceOver and native checks of the new controls.
