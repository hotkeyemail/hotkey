-- Per-mailbox conversation summary projection: one row per (mailbox, thread) pair
-- that holds at least one message in that mailbox. Serves conversation paging,
-- mailbox totals, sparse labels and per-mailbox unread conversation counts without
-- scanning `messages` or `message_mailboxes`.
CREATE TABLE mailbox_conversations (
    mailbox_id INTEGER NOT NULL REFERENCES mailboxes (mailbox_id),
    thread_id INTEGER NOT NULL REFERENCES threads (thread_id),
    latest_received_at INTEGER NOT NULL,
    latest_message_id INTEGER NOT NULL REFERENCES messages (message_id),
    message_count INTEGER NOT NULL CHECK (message_count > 0),
    unread_count INTEGER NOT NULL CHECK (unread_count >= 0 AND unread_count <= message_count),
    PRIMARY KEY (mailbox_id, thread_id)
) STRICT, WITHOUT ROWID;

-- Covering order index for newest-first and oldest-first conversation paging per mailbox.
-- `thread_id` is already carried by the WITHOUT ROWID primary key.
CREATE INDEX mailbox_conversations_by_arrival
    ON mailbox_conversations (mailbox_id, latest_received_at, latest_message_id);

-- Partial covering index for unread-only paging and per-mailbox unread conversation counts.
-- Including `unread_count` lets SQLite satisfy `WHERE unread_count > 0` without table lookups.
CREATE INDEX mailbox_conversations_unread_by_arrival
    ON mailbox_conversations (mailbox_id, latest_received_at, latest_message_id, unread_count)
    WHERE unread_count > 0;

-- Backfill existing mail in one pass.
INSERT INTO mailbox_conversations (
    mailbox_id, thread_id, latest_received_at, latest_message_id, message_count, unread_count
)
SELECT mailbox_id, thread_id, received_at, message_id, message_count, unread_count
FROM (
    SELECT
        mm.mailbox_id,
        m.thread_id,
        m.received_at,
        m.message_id,
        COUNT(*) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS message_count,
        SUM(m.unread) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS unread_count,
        ROW_NUMBER() OVER (
            PARTITION BY mm.mailbox_id, m.thread_id
            ORDER BY m.received_at DESC, m.message_id DESC
        ) AS rn
    FROM message_mailboxes AS mm
    JOIN messages AS m ON m.message_id = mm.message_id
)
WHERE rn = 1;

-- Hot path: O(1) upsert per added membership using a primary-key lookup on `messages`.
CREATE TRIGGER mailbox_conversations_membership_insert
AFTER INSERT ON message_mailboxes
BEGIN
    INSERT INTO mailbox_conversations (
        mailbox_id, thread_id, latest_received_at, latest_message_id, message_count, unread_count
    )
    SELECT
        NEW.mailbox_id,
        m.thread_id,
        m.received_at,
        m.message_id,
        1,
        m.unread
    FROM messages AS m
    WHERE m.message_id = NEW.message_id
    ON CONFLICT (mailbox_id, thread_id) DO UPDATE SET
        latest_received_at = CASE
            WHEN (excluded.latest_received_at, excluded.latest_message_id)
               > (mailbox_conversations.latest_received_at, mailbox_conversations.latest_message_id)
            THEN excluded.latest_received_at
            ELSE mailbox_conversations.latest_received_at
        END,
        latest_message_id = CASE
            WHEN (excluded.latest_received_at, excluded.latest_message_id)
               > (mailbox_conversations.latest_received_at, mailbox_conversations.latest_message_id)
            THEN excluded.latest_message_id
            ELSE mailbox_conversations.latest_message_id
        END,
        message_count = mailbox_conversations.message_count + 1,
        unread_count = mailbox_conversations.unread_count + excluded.unread_count;
END;

-- Three mutually exclusive cases on membership removal:
-- 1) Last message of the thread in this mailbox -> delete the projection row.
-- 2) Non-latest message removed -> decrement counts in O(1).
-- 3) Latest message removed while siblings remain -> decrement counts and pick the next
--    newest sibling via `messages_by_thread`.
-- Statement 2 must precede statement 3 so changing `latest_message_id` never triggers both.
CREATE TRIGGER mailbox_conversations_membership_delete
AFTER DELETE ON message_mailboxes
BEGIN
    DELETE FROM mailbox_conversations
    WHERE mailbox_id = OLD.mailbox_id
      AND thread_id = (SELECT thread_id FROM messages WHERE message_id = OLD.message_id)
      AND message_count <= 1;

    UPDATE mailbox_conversations
    SET message_count = message_count - 1,
        unread_count = unread_count - (SELECT unread FROM messages WHERE message_id = OLD.message_id)
    WHERE mailbox_id = OLD.mailbox_id
      AND thread_id = (SELECT thread_id FROM messages WHERE message_id = OLD.message_id)
      AND latest_message_id <> OLD.message_id;

    UPDATE mailbox_conversations
    SET message_count = message_count - 1,
        unread_count = unread_count - (SELECT unread FROM messages WHERE message_id = OLD.message_id),
        (latest_received_at, latest_message_id) = (
            SELECT s.received_at, s.message_id
            FROM messages AS s
            JOIN message_mailboxes AS mm ON mm.message_id = s.message_id
            WHERE s.thread_id = mailbox_conversations.thread_id
              AND mm.mailbox_id = OLD.mailbox_id
            ORDER BY s.received_at DESC, s.message_id DESC
            LIMIT 1
        )
    WHERE mailbox_id = OLD.mailbox_id
      AND thread_id = (SELECT thread_id FROM messages WHERE message_id = OLD.message_id)
      AND latest_message_id = OLD.message_id;
END;

-- Recompute both affected (mailbox, thread) pairs if a membership row is updated in place.
CREATE TRIGGER mailbox_conversations_membership_update
AFTER UPDATE OF message_id, mailbox_id ON message_mailboxes
WHEN OLD.message_id <> NEW.message_id OR OLD.mailbox_id <> NEW.mailbox_id
BEGIN
    DELETE FROM mailbox_conversations
    WHERE (mailbox_id = OLD.mailbox_id
           AND thread_id = (SELECT thread_id FROM messages WHERE message_id = OLD.message_id))
       OR (mailbox_id = NEW.mailbox_id
           AND thread_id = (SELECT thread_id FROM messages WHERE message_id = NEW.message_id));

    INSERT INTO mailbox_conversations (
        mailbox_id, thread_id, latest_received_at, latest_message_id, message_count, unread_count
    )
    SELECT mailbox_id, thread_id, received_at, message_id, message_count, unread_count
    FROM (
        SELECT
            mm.mailbox_id,
            m.thread_id,
            m.received_at,
            m.message_id,
            COUNT(*) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS message_count,
            SUM(m.unread) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS unread_count,
            ROW_NUMBER() OVER (
                PARTITION BY mm.mailbox_id, m.thread_id
                ORDER BY m.received_at DESC, m.message_id DESC
            ) AS rn
        FROM messages AS m
        JOIN message_mailboxes AS mm ON mm.message_id = m.message_id
        WHERE (mm.mailbox_id = OLD.mailbox_id
               AND m.thread_id = (SELECT thread_id FROM messages WHERE message_id = OLD.message_id))
           OR (mm.mailbox_id = NEW.mailbox_id
               AND m.thread_id = (SELECT thread_id FROM messages WHERE message_id = NEW.message_id))
    )
    WHERE rn = 1;
END;

-- Hot path: read/unread toggles adjust `unread_count` directly for the message's mailboxes.
CREATE TRIGGER mailbox_conversations_message_unread_update
AFTER UPDATE OF unread ON messages
WHEN OLD.unread <> NEW.unread
 AND OLD.thread_id = NEW.thread_id
 AND OLD.received_at = NEW.received_at
BEGIN
    UPDATE mailbox_conversations
    SET unread_count = unread_count + (NEW.unread - OLD.unread)
    WHERE thread_id = NEW.thread_id
      AND mailbox_id IN (
          SELECT mailbox_id FROM message_mailboxes WHERE message_id = NEW.message_id
      );
END;

-- Thread merges and arrival-time edits recompute only the affected (mailbox, thread) pairs.
-- Also absorbs simultaneous `unread` changes when `thread_id` or `received_at` changes.
CREATE TRIGGER mailbox_conversations_message_thread_or_arrival_update
AFTER UPDATE OF thread_id, received_at ON messages
WHEN OLD.thread_id <> NEW.thread_id OR OLD.received_at <> NEW.received_at
BEGIN
    DELETE FROM mailbox_conversations
    WHERE thread_id IN (OLD.thread_id, NEW.thread_id)
      AND mailbox_id IN (
          SELECT mailbox_id FROM message_mailboxes WHERE message_id = NEW.message_id
      );

    INSERT INTO mailbox_conversations (
        mailbox_id, thread_id, latest_received_at, latest_message_id, message_count, unread_count
    )
    SELECT mailbox_id, thread_id, received_at, message_id, message_count, unread_count
    FROM (
        SELECT
            mm.mailbox_id,
            m.thread_id,
            m.received_at,
            m.message_id,
            COUNT(*) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS message_count,
            SUM(m.unread) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS unread_count,
            ROW_NUMBER() OVER (
                PARTITION BY mm.mailbox_id, m.thread_id
                ORDER BY m.received_at DESC, m.message_id DESC
            ) AS rn
        FROM messages AS m
        JOIN message_mailboxes AS mm ON mm.message_id = m.message_id
        WHERE m.thread_id IN (OLD.thread_id, NEW.thread_id)
          AND mm.mailbox_id IN (
              SELECT mailbox_id FROM message_mailboxes WHERE message_id = NEW.message_id
          )
    )
    WHERE rn = 1;
END;
