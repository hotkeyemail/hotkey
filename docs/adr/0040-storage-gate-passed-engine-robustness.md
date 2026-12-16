# Storage gate passed; engine robustness

Date: 2026-11-18

The [storage gate](../engine/storage.md#storage-gate-results--2026-11-18) ran against
the real schema and **passes at 100,000 messages** for the engine, with recorded
limits. Gmail dogfooding (M2) is no longer blocked on it. The desktop UI, power-loss
durability and attachments remain unmeasured.

- **Measurement found three real problems, each fixed and re-measured:** the
  write-ahead log never restarted under constant reading (103 MiB peak), every Inbox
  page cost O(mailbox) (20 ms at 100,000 messages), and search sorted whole message
  bodies. The Inbox query now walks `messages_by_arrival` and checks membership per
  row; keep that form when editing the paging queries.
- **Write-ahead log policy:** each sync pass ends with a best-effort
  `wal_checkpoint(TRUNCATE)` that waits only 100 ms for readers, because the writer
  is held meanwhile. The log can still grow if readers never pause.
- **Pre-migration backups** (`<file>.backup-v<version>`, newest two kept) cover
  every account database and `app.sqlite`. A failed migration leaves the database at
  its previous version. A migration that cannot be backed up does not run.
- **FTS5 search** is in each account's database, kept current by triggers, and
  excluded from update cost for read and archive changes. It is a disposable index
  with `rebuild_search_index`. Filters and the desktop search UI are not built.
- **Shutdown and supervision:** `Engine::shutdown(grace)` aborts workers at the
  deadline and checkpoints; the desktop calls it on exit. A worker panic is reported
  as a failure.
- **Refactors without behavior change:** `sync.rs` became a `sync/` module and
  `store/mod.rs` a set of responsibility modules; a `PageWalk` guard replaced four
  copies of page-loop protection. Bug fix: deleting a message left its thread row
  behind forever.
- **Not done, on purpose:** the outbox's 38 runtime-checked SQL queries were not
  converted to compile-checked macros. Its integration tests exercise every one, so
  schema drift fails CI, but only at test time.
