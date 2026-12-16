# W3: conflict rules, notification channels and suspension

Date: 2026-11-19

Implements W3 of the engine completion plan. Verified with
fakes and the paused clock, not against a provider.

- **Conflict rules are pure functions in `crates/engine/src/conflict/`.** `merge` replays
  pending deltas over the confirmed state (last writer wins per field; a folder provider
  keeps only the latest destination and ignores removals of the old folder), builds the
  single batch change for several operations on one target, and computes undo
  compensation that never overrides a newer decision. `ordering` picks the next push
  batch strictly in order per target: an earlier queued, failed or uncertain operation
  blocks its target and no other; attempted work is replayed first. `vanished` decides
  what a vanished last copy means (keep the message and mark its operations `obsolete`
  when the person's operations refer to it, otherwise delete it), maps a provider's
  "message missing" to `obsolete` and a refusal to a failed operation, and settles a
  folder move whose source vanished (already at the destination is `synced`, gone is
  `obsolete`). Storage loads the facts and applies the answer. Behaviour is unchanged:
  the existing suite passed without edits, and no SQL macro query changed.
- **Ordering now reads every unresolved operation to choose a batch.** The previous
  query chose in SQL. The outbox is small and bounded by what the person queued, and
  the rule is the part worth testing, so it moved. Revisit only if a measurement shows
  an outbox in the thousands.
- **The folder-move rule is exported (`conflict::resolve_moved_source`)** but nothing calls
  it yet: no folder-provider adapter exists. It is the IMAP adapter's to use.
- **The notification contract is provider-agnostic** (`notification`): a channel gives
  hints (no payload, "something changed"), heartbeats and a close, and promises a
  heartbeat interval. `MailProvider::open_notification_channel` returns one or `None`
  (the default). Hints never carry mail data and only wake an incremental check.
- **The engine owns channel health** (`sync/monitor.rs`). A channel is demoted when it
  closes, fails to open or stays silent for three heartbeat intervals, which also
  catches a channel that fails without saying so. Demotion runs an incremental check at
  once and restores the normal poll interval; the monitor then asks for a new channel
  with the worker's backoff. A channel that worked before failing restarts the backoff.
- **Polling never stops.** With a healthy channel the incremental lane waits
  `safety_poll_interval` (new setting, default 10 minutes, never below `poll_interval`)
  instead of `poll_interval`. A hint during an incremental pass schedules another pass
  instead of interrupting it. `Engine::notification_mode` reports `Notified` or
  `Polling`; the desktop does not show it yet, since no adapter provides a channel.
- **Not detected:** a channel that keeps heartbeating but never reports a hint while mail
  arrives. The safety poll finds the mail; telling that case apart needs the poll to
  report whether it found changes, and is left for the relay (W9), the first real channel.
- **Suspension.** `Engine::set_sync_suspended(account, bool)` stops the worker starting
  anything and drops running incremental or history work (transactional, resumed from
  checkpoints). A foreground round already running finishes. The person's changes are
  still saved and acknowledged and wait in the durable outbox; resuming checks everything
  at once. It is a runtime flag, not a restart, so the outbox, drafts and checkpoints are
  untouched either way. While suspended the account reports `WaitingForNextCheck`: a new
  activity would change the generated IPC and the desktop for no gain yet.
- **Desktop path verified, not extended.** Startup and connect call `start_sync`, disconnect
  and removal call `stop_sync`, a rejected credential ends the worker and marks the
  account for reconnect, and focus calls `sync_active_accounts`. Engine tests cover a
  stopped worker leaving queued changes for the next one and a suspended worker pushing
  them on resume. Wiring system sleep or network loss to suspension is a desktop change
  for when those events exist.
- **Tests.** Table-driven unit tests for each rule; paused-clock tests for the monitor
  (silent failure, close, replacement after backoff, no channel, failing open); real-time
  worker tests for a hint beating the poll, a silent channel replaced by polling and the
  suspend, resume and restart cases (SQLite runs on its own threads, so these cannot use
  a paused clock). No dependency was added.
