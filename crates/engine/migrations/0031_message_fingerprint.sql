-- Fingerprint for cross-folder deduplication: a hash of message attributes that
-- identifies the same message content across folders. Used with RFC Message-ID
-- to match copies of the same message in different scopes.
ALTER TABLE messages ADD COLUMN fingerprint TEXT;

-- Index for efficient lookup by RFC Message-ID + fingerprint
CREATE INDEX messages_by_rfc_message_id_fingerprint ON messages (rfc_message_id, fingerprint);
