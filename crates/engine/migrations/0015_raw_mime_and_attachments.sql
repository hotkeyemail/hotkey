-- The raw copy of downloaded messages, and what each message attaches.
--
-- `message_raw` holds the message as the provider delivered it, compressed, so a
-- parser fix can be applied to mail already stored and a message can be exported.
-- A message that is too large to keep, that has only headers, or that was stored
-- before this migration has no row and is `raw_partial`; keeping one of its
-- attachments offline completes the copy. The compression and its size limits are
-- described in docs/storage-design.md.
ALTER TABLE messages ADD COLUMN raw_partial INTEGER NOT NULL DEFAULT 1
    CHECK (raw_partial IN (0, 1));

CREATE TABLE message_raw (
    message_id INTEGER PRIMARY KEY REFERENCES messages (message_id),
    encoding TEXT NOT NULL CHECK (encoding IN ('zlib')),
    -- The size before compression, which bounds how far the blob may expand.
    raw_size INTEGER NOT NULL CHECK (raw_size >= 0),
    data BLOB NOT NULL
) STRICT;

-- The attachments of a message as its structure lists them. The bytes are not here:
-- they are fetched when wanted and kept as files (migration 0016).
CREATE TABLE message_attachments (
    attachment_id INTEGER PRIMARY KEY,
    message_id INTEGER NOT NULL REFERENCES messages (message_id),
    -- The part's number within the message, which finds it again in the raw copy.
    part INTEGER NOT NULL,
    file_name TEXT NOT NULL,
    content_type TEXT NOT NULL,
    -- The decoded size in bytes.
    size INTEGER NOT NULL CHECK (size >= 0),
    content_id TEXT,
    inline INTEGER NOT NULL CHECK (inline IN (0, 1)),
    UNIQUE (message_id, part)
) STRICT;
