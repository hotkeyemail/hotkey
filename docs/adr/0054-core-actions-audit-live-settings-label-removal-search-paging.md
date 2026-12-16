# Core actions audit, live settings, label removal, search paging, last account

Date: 2026-11-19

- **Move to an own mailbox is a command.** `Change::MoveToMailbox` takes a mailbox
  without a role. With labels it leaves Inbox, Spam and Trash and keeps other labels;
  with folders it replaces the folder. Undo is the generic restore of the previous
  mailboxes.
- **Sending is refused when a connected provider cannot send.** The engine did not
  check; mail waited for ever. With no provider connected it is still queued, because
  offline composing is a product promise.
- **Permanent delete stays deferred** (not reversible; outside the first release).
- **Per-lane counters.** `RequestMetrics.lanes` (requests, estimated units, budget wait
  per lane) comes from the Gmail adapter and the budget; the IPC and the debug-only
  inspector show it. Budget wait sums the wait of every request, so concurrent requests
  can add up to more than wall-clock time.
- **Backoff is charged once.** The worker records only the part of a lane's backoff
  not already charged for another lane.
- **Settings reach running workers.** `Engine::update_sync_settings` validates, keeps
  the latest value for workers started later (it wins over the settings a caller passes
  to `start_sync`), and sends it to running workers, which switch between steps. A
  shorter poll interval brings the next check forward; a longer one applies after the
  next check. Saving preferences calls it.
- **A label deleted elsewhere is removed locally** when the mailbox sync no longer lists
  its provider reference. Roles and labels without a reference stay; an empty list is
  ignored. Messages lose only that label; queued changes naming it are dropped.
- **Search paging** is by position (arrival time and message ID), not by count, so pages
  stay put during sync. The IPC returns `next`; the interface asks for one more page and
  re-reads the pages it shows on refresh.
- **The last viewed account** is a field of the preference file, written by its own
  command, and never overwritten by saving settings from a stale screen. A file saved
  before the field existed still loads.
- **Open.** Thread mark-unread and star still reach only the newest message; the atomic
  thread undo is still deferred.

- **Not done.** Lane attribution and the budget wait in the inspector (the adapter counts
  them; the IPC is unchanged), a cost model for IMAP, concurrent counts requests, and
  the live acceptance run.
