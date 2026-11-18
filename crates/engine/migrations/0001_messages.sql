-- Per-account mail database: every known message with its local state, and the
-- changes to it that the provider has not yet confirmed.
CREATE TABLE messages (
    -- The application-owned, account-scoped message ID. Provider identifiers never
    -- appear here.
    message_id INTEGER PRIMARY KEY,
    sender TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    folder TEXT NOT NULL CHECK (folder IN ('inbox', 'archive', 'trash')),
    unread INTEGER NOT NULL CHECK (unread IN (0, 1))
) STRICT;

-- Serves inbox pages in message ID order without scanning other folders.
CREATE INDEX messages_by_folder ON messages (folder, message_id);

-- Changes awaiting synchronization, in the order they were made. Each row stores
-- the value the change sets (exactly one of `folder` or `unread`), never a toggle,
-- so replaying a row after an interruption is safe.
CREATE TABLE pending_changes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    message_id INTEGER NOT NULL REFERENCES messages (message_id),
    folder TEXT CHECK (folder IN ('inbox', 'archive', 'trash')),
    unread INTEGER CHECK (unread IN (0, 1)),
    CHECK ((folder IS NULL) <> (unread IS NULL))
) STRICT;
