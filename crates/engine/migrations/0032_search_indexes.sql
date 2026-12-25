-- Narrow covering indexes for local conversation search and thread counts.
--
-- `messages` stores multi-kilobyte `body` text inline, so probing `messages` by
-- primary key for tens of thousands of FTS5 hits drags hundreds of megabytes of
-- table pages through the reader cache. These narrow integer-only indexes let
-- FTS candidate ranking, arrival-order walks, cursor boundary checks and whole-
-- thread counts stay inside the reader cache and hydrate wide `messages` rows
-- only for the returned page.

-- Narrow message_id -> (thread_id, received_at, unread) lookup for FTS5 hits.
CREATE INDEX messages_search_meta
    ON messages (message_id, thread_id, received_at, unread);

-- Covering index for `from:`/`to:` address-filtered search so FTS hits and
-- selective filter walks stay index-only without hydrating wide `messages` body pages.
CREATE INDEX messages_search_addresses
    ON messages (message_id, thread_id, received_at, unread, sender, to_recipients, cc_recipients);

-- Widen the arrival-order index to cover thread_id and unread so arrival walks
-- and unread-filtered pages avoid wide `messages` table lookups.
DROP INDEX messages_by_arrival;
CREATE INDEX messages_by_arrival
    ON messages (received_at, message_id, thread_id, unread);

-- Widen the thread index to cover arrival order and unread so thread listings,
-- cursor-spanning checks and whole-conversation unread counts stay index-only.
DROP INDEX messages_by_thread;
CREATE INDEX messages_by_thread
    ON messages (thread_id, received_at, message_id, unread);

-- Partial index for `has:attachment` filtering over non-inline attachments.
CREATE INDEX message_attachments_non_inline
    ON message_attachments (message_id)
    WHERE inline = 0;
