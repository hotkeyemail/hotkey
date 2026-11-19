-- Drafts: what the person is writing, saved locally before the interface is told
-- it is saved, and kept in step with the provider's drafts
-- (docs/email-engine-design.md, "Drafts").
CREATE TABLE drafts (
    draft_id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Without angle brackets. Stable across edits, so a draft the provider stored
    -- before a crash can be recognized and linked instead of duplicated.
    rfc_message_id TEXT NOT NULL UNIQUE,
    to_text TEXT NOT NULL,
    cc_text TEXT NOT NULL,
    bcc_text TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    -- The message replied to, if any, as a hint for the interface.
    reply_to_message INTEGER,
    -- Threading headers (Message-IDs without brackets; references separated by
    -- spaces, oldest first) and the provider's thread to file the draft in.
    in_reply_to_id TEXT,
    references_text TEXT NOT NULL DEFAULT '',
    thread_ref TEXT,
    created_at INTEGER NOT NULL,
    -- Milliseconds since the Unix epoch of the last edit.
    updated_at INTEGER NOT NULL,
    -- Counts local edits. The draft is on the provider as written when
    -- pushed_version = version; an edit made while a push is in flight leaves it
    -- behind, so that edit is pushed next.
    version INTEGER NOT NULL DEFAULT 1,
    pushed_version INTEGER NOT NULL DEFAULT 0,
    -- The provider's copy and the revision last seen there. A different revision
    -- later means the draft was edited elsewhere.
    remote_ref TEXT,
    remote_revision TEXT
) STRICT;

CREATE UNIQUE INDEX drafts_by_remote_ref ON drafts (remote_ref) WHERE remote_ref IS NOT NULL;
CREATE INDEX drafts_by_update ON drafts (updated_at);

-- Provider drafts to delete: the draft was discarded, or it was sent. Kept until
-- the provider confirms, and meanwhile blocks the copy from being imported back.
CREATE TABLE draft_deletions (
    remote_ref TEXT PRIMARY KEY
) STRICT;

-- What an undo or a discard needs to put the draft back exactly as it was: the
-- same Message-ID and provider copy, so nothing is duplicated.
ALTER TABLE outgoing_messages ADD COLUMN draft_message_id TEXT;
ALTER TABLE outgoing_messages ADD COLUMN draft_remote_ref TEXT;
ALTER TABLE outgoing_messages ADD COLUMN draft_remote_revision TEXT;
-- 1 when the provider's copy matched the draft at the moment it was sent.
ALTER TABLE outgoing_messages ADD COLUMN draft_pushed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE outgoing_messages ADD COLUMN in_reply_to_id TEXT;
ALTER TABLE outgoing_messages ADD COLUMN references_text TEXT NOT NULL DEFAULT '';
-- Messages queued before this migration become drafts under their own Message-ID.
UPDATE outgoing_messages SET draft_message_id = rfc_message_id;
