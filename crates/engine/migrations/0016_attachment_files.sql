-- Attachment bytes live as content-addressed files beside the database (see
-- src/file_store.rs); these tables say which files exist, who refers to them and
-- which may be deleted.
--
-- A file is recorded here only after it is complete and durable on disk. A file on
-- disk that no row names is an orphan and is deleted at startup.
CREATE TABLE attachment_files (
    -- The SHA-256 of the content, 64 lower-case hex digits.
    file_hash TEXT PRIMARY KEY CHECK (length(file_hash) = 64),
    size INTEGER NOT NULL CHECK (size >= 0),
    -- Milliseconds since the Unix epoch. Eviction removes the least recently used.
    last_access INTEGER NOT NULL
) STRICT;

-- A received attachment's downloaded bytes, once downloaded, and whether the person
-- asked to keep them on this device. Eviction never removes a kept file.
ALTER TABLE message_attachments ADD COLUMN file_hash TEXT REFERENCES attachment_files (file_hash);
ALTER TABLE message_attachments ADD COLUMN keep_offline INTEGER NOT NULL DEFAULT 0
    CHECK (keep_offline IN (0, 1));
CREATE INDEX message_attachments_by_file ON message_attachments (file_hash)
    WHERE file_hash IS NOT NULL;

-- Files attached to a draft. They were copied into the file store before the draft
-- was acknowledged, and are never evicted while the draft exists.
CREATE TABLE draft_attachments (
    draft_attachment_id INTEGER PRIMARY KEY AUTOINCREMENT,
    draft_id INTEGER NOT NULL REFERENCES drafts (draft_id) ON DELETE CASCADE,
    file_hash TEXT NOT NULL REFERENCES attachment_files (file_hash),
    file_name TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size >= 0)
) STRICT;
CREATE INDEX draft_attachments_by_draft ON draft_attachments (draft_id, draft_attachment_id);
CREATE INDEX draft_attachments_by_file ON draft_attachments (file_hash);

-- Files of a message that has been queued to send and not yet sent, so that undoing
-- or discarding it puts the same attachments back on the draft, and eviction leaves
-- them alone meanwhile. The rows go when the message is sent. The reference to the
-- message is checked at commit, so a transaction can move rows between a message and
-- a draft in either order.
CREATE TABLE outgoing_attachments (
    outgoing_id INTEGER NOT NULL
        REFERENCES outgoing_messages (outgoing_id) DEFERRABLE INITIALLY DEFERRED,
    position INTEGER NOT NULL,
    file_hash TEXT NOT NULL REFERENCES attachment_files (file_hash),
    file_name TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size >= 0),
    PRIMARY KEY (outgoing_id, position)
) STRICT, WITHOUT ROWID;
CREATE INDEX outgoing_attachments_by_file ON outgoing_attachments (file_hash);
