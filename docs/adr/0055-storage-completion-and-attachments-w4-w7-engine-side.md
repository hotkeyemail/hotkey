# Storage completion and attachments (W4, W7 engine side)

Date: 2026-11-19

Implements steps 4 of the remaining engine plan: workstream
W4 and the engine side of W7, with the desktop transport and a minimal interface. It
refines the plan in these ways:

- **Raw MIME is a table, `raw_partial` a flag.** `message_raw` (migration 0015) holds the
  zlib-compressed message and its uncompressed size. `messages.raw_partial` is 1 when no
  complete copy is stored: a message over 2 MiB, one stored with headers only, and every
  message that existed before the migration. Expanding is bounded by the recorded size
  (and by 64 MiB), so a damaged row cannot make the engine allocate without bound. The
  level (6) and threshold come from the measurement in
  [engine/storage.md](../engine/storage.md#raw-mime-and-attachment-files--2026-11-19).
  `Engine::raw_message` is the export and reparse path; it reports `RawCopyUnavailable`
  for a partial message.
- **Attachment bytes come from the raw copy when there is one.** A message that kept its
  raw copy serves its attachments from it, with no provider request. Only a `raw_partial`
  message asks the provider, as a foreground-lane request (`MailProvider::attachment`;
  the default reads the raw message, the Gmail adapter does better). Keeping an
  attachment offline completes the raw copy of a partial message, when its attachments
  total under 32 MiB.
- **Pinning is derived, not stored.** A file is protected from eviction while a received
  attachment marked `keep_offline`, a draft attachment or an unsent outgoing message
  refers to it. Nothing needs to be unpinned when a message or draft goes away, and
  eviction removes unreferenced files regardless of the budget.
- **Draft files move with the draft.** Queuing a draft copies its rows to
  `outgoing_attachments` in the same transaction that deletes the draft; undo and discard
  copy them back; sent mail releases them. Sending composes the message from the stored
  files and stops if one cannot be read. A draft edited elsewhere, or created in another
  client, has its files imported without counting as a local edit.
- **Publication order is temp, fsync, rename, directory fsync, then the row.** The file
  and its first reference commit in one transaction under a per-account gate shared with
  eviction and the startup sweep, so a file is never deleted between being written and
  being recorded. The sweep runs when an account opens: it removes `tmp/` leftovers and
  files no row names, forgets received downloads whose file is missing or the wrong size,
  and keeps draft and unsent files (a send then fails instead of dropping a file).
- **Search index rebuild is one transaction in chunks.** Progress is reported after each
  2,000 messages; readers keep the old index until commit; a failure leaves it intact.
  The earlier single `rebuild` statement could not report progress.
- **Storage events are a broadcast channel, plus pollable state.** `StorageEvent`
  carries rebuild progress and an account that could not be opened; a failed migration is
  told apart from other failures and says whether the pre-migration copy exists.
  `Engine::storage_problem` serves observers that were not subscribed yet, and the desktop
  account list carries it.
- **No native file picker.** No dialog plugin is approved, so the composer uses an HTML
  file input and the file crosses IPC as base64, limited to 10 MiB. The engine accepts
  up to 25 MiB per file and draft and 20 files, and also a path (`AttachmentSource::Path`,
  streamed in chunks) for a future picker.
- **Opening an attachment copies it under its own name** (the store names files by hash)
  into the cache directory, emptied at launch, and hands it to the system. Applications
  and scripts are refused.
- **Dependencies.** `sha2 =0.11.1` and `flate2 =1.1.11` (pure-Rust backend), as approved
  2026-11-19, and nothing else. The lockfile gained only the two dependency edges; every
  crate they need was already locked for the desktop.

Not done, recorded as limitations:

- Gmail's JSON `drafts` and `send` endpoints take the raw message in the request body.
  The adapter does not use the media-upload endpoints, so a message with attachments over
  a few megabytes may be refused by Gmail. A refusal is a normal failed send or a draft
  that stays local; nothing is lost. Live behavior is unmeasured.
- A draft's files do not follow it to another account: the composer blocks changing the
  sender while files are attached.
- Eviction runs after each download, when an account opens and when a draft file is
  removed. A sent message's files wait for the next of those, not for the send.
- The rebuild button has no interface yet (the command and events exist); migration
  failure is carried in the account list but has no screen of its own.
- Inline images are listed as attachments; the reader is plain text and does not embed them.
- The 100,000-message gate was not re-run with raw copies and attachments. Each kept
  message adds its compressed size to the database, 20 to 40 percent of its raw size in
  the synthetic measurement, so the 523 MiB figure for 100,000 messages will grow.
