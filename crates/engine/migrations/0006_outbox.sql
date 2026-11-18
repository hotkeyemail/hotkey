ALTER TABLE pending_operations ADD COLUMN status TEXT NOT NULL DEFAULT 'queued'
    CHECK (status IN ('queued', 'synced', 'failed', 'uncertain', 'obsolete'));
ALTER TABLE pending_operations ADD COLUMN attempted INTEGER NOT NULL DEFAULT 0
    CHECK (attempted IN (0, 1));
ALTER TABLE pending_operations ADD COLUMN undoable INTEGER NOT NULL DEFAULT 1
    CHECK (undoable IN (0, 1));

CREATE INDEX outbox_by_message ON pending_operations (message_id, operation_id);
CREATE INDEX outbox_by_status ON pending_operations (status, operation_id);

CREATE TABLE outbox_base (
    message_id INTEGER PRIMARY KEY REFERENCES messages (message_id) ON DELETE CASCADE,
    unread INTEGER NOT NULL CHECK (unread IN (0, 1))
) STRICT;

CREATE TABLE outbox_base_mailboxes (
    message_id INTEGER NOT NULL REFERENCES outbox_base (message_id) ON DELETE CASCADE,
    mailbox_id INTEGER NOT NULL REFERENCES mailboxes (mailbox_id),
    PRIMARY KEY (message_id, mailbox_id)
) STRICT, WITHOUT ROWID;

-- Previously queued work is already projected into messages. The first delta
-- on a field also tells us its old value because commands only recorded changes.
INSERT INTO outbox_base (message_id, unread)
SELECT m.message_id, COALESCE(
    (SELECT 1 - d.unread FROM pending_deltas d
     JOIN pending_operations o USING (operation_id)
     WHERE o.message_id = m.message_id AND d.kind = 'set_unread' ORDER BY d.delta_id LIMIT 1),
    m.unread)
FROM messages m WHERE EXISTS (SELECT 1 FROM pending_operations o WHERE o.message_id = m.message_id);

WITH first_delta AS (
    SELECT o.message_id, d.mailbox_id, d.kind,
           ROW_NUMBER() OVER (PARTITION BY o.message_id, d.mailbox_id ORDER BY d.delta_id) AS position
    FROM pending_deltas d JOIN pending_operations o USING (operation_id)
    WHERE d.mailbox_id IS NOT NULL
)
INSERT INTO outbox_base_mailboxes (message_id, mailbox_id)
SELECT m.message_id, m.mailbox_id FROM message_mailboxes m JOIN outbox_base USING (message_id)
WHERE NOT EXISTS (
    SELECT 1 FROM first_delta d WHERE d.message_id = m.message_id AND d.mailbox_id = m.mailbox_id
)
UNION ALL
SELECT message_id, mailbox_id FROM first_delta WHERE position = 1 AND kind = 'remove_mailbox';
