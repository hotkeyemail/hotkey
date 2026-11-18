-- Synchronization state per sync scope (the account for Gmail, a folder for
-- IMAP), and each message's Message-ID header.

CREATE TABLE sync_scopes (
    -- The provider's opaque scope reference.
    scope TEXT PRIMARY KEY,
    -- The provider's opaque change cursor; NULL until the first sync stored one.
    cursor TEXT,
    -- Where history backfill continues; NULL when it has not started or is done.
    backfill_page TEXT,
    backfill_complete INTEGER NOT NULL DEFAULT 0 CHECK (backfill_complete IN (0, 1))
) STRICT;

-- Without angle brackets. Used to find a message again after an uncertain send or
-- on another server copy, so it is indexed but not unique: copies share it.
ALTER TABLE messages ADD COLUMN rfc_message_id TEXT;
CREATE INDEX messages_by_rfc_message_id ON messages (rfc_message_id);
