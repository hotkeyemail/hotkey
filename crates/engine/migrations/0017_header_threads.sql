-- Placeholders connect replies even when the parent has not downloaded yet.
-- Provider-supplied threads remain authoritative and never use this table.
CREATE TABLE header_threads (
    identifier TEXT PRIMARY KEY,
    thread_id INTEGER NOT NULL REFERENCES threads(thread_id)
) STRICT;
CREATE INDEX header_threads_by_thread ON header_threads(thread_id);
INSERT OR IGNORE INTO header_threads (identifier, thread_id)
SELECT rfc_message_id, messages.thread_id FROM messages
JOIN threads ON threads.thread_id = messages.thread_id
WHERE rfc_message_id IS NOT NULL AND threads.provider_ref IS NULL
ORDER BY messages.message_id;
