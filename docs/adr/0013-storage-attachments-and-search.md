# Storage, attachments, and search

Date: 2026-11-24

Status: accepted

## Context

The engine needs to store mail locally, retain original messages where practical, and make downloaded mail searchable while accounts are still syncing. Attachment bytes need a separate lifecycle because some can be fetched again and others belong to drafts or pending sends.

## Decision

- Store each account’s mail and FTS5 index in its own SQLite database. Triggers keep the index current without reindexing routine read or archive changes. The index is derived and rebuildable. A rebuild commits as one transaction, so readers retain the previous index until the replacement succeeds.
- End each sync pass with a best-effort WAL truncate checkpoint, waiting at most 100 ms for readers while the writer is held. Back up every database, including the shared application database, before migrating it. Keep the two newest pre-migration backups. Skip a migration if its backup fails, and leave the database at the previous version if migration fails.
- Store complete raw MIME copies with zlib compression and bound decompression by the recorded uncompressed size and a 64 MiB ceiling. Mark header-only messages, messages over the 2 MiB retention threshold, and older rows lacking raw MIME as partial. Export and reparsing require a complete local copy. Serve attachments from that copy when available and fetch them from the provider for partial messages. Keeping an attachment offline can complete the raw copy when the message’s attachments total under 32 MiB.
- Store attachment files by content hash. Publish each file durably before committing its first database reference, coordinating publication with eviction and startup cleanup. Derive eviction protection from references by offline-pinned received attachments, drafts, or unsent outgoing messages. Remove unreferenced files regardless of budget. Transfer draft attachment references atomically when queuing or restoring a draft. A missing required attachment must fail the send.
- Search the entire named account or every readable account in a merged view. Use literal FTS phrases and apply structured filters to a single matching message. Resolve mailbox names separately in each account, returning no matches from an account without the named mailbox. For conversation results, select the newest matching message before applying the cursor. Merge accounts by arrival time, newest first, with account and message identity as tie-breakers. Keep search text out of diagnostics.
- Return coverage per account and warn when downloads are incomplete. Name the affected accounts and distinguish mail that has yet to download, header-only coverage, and older mail still downloading. A merged search is complete only when all participating accounts are fully downloaded.

## Consequences

Continuous readers can prevent WAL truncation. Retaining raw MIME adds to database size, and a partial message can require a provider request for an attachment. Drafts with attached files stay in their sending account because the files do not move between accounts. Storage measurements and retention details live in the [engine storage guide](../engine/storage.md).
