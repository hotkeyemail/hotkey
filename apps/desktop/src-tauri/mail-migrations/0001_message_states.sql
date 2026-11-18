-- Per-account mail database: the local state of every known message, and the changes
-- to it that the provider has not yet confirmed. Message content is not stored yet.
CREATE TABLE message_states (
    -- The application-owned, account-scoped message ID. Provider identifiers never
    -- appear here.
    message_id INTEGER PRIMARY KEY,
    folder TEXT NOT NULL CHECK (folder IN ('inbox', 'archive', 'trash')),
    unread INTEGER NOT NULL CHECK (unread IN (0, 1))
) STRICT;

-- Serves inbox pages in message ID order without scanning other folders.
CREATE INDEX message_states_by_folder ON message_states (folder, message_id);

-- Changes awaiting synchronization, in the order they were made. Each row stores
-- the value the change sets (exactly one of `folder` or `unread`), never a toggle,
-- so replaying a row after an interruption is safe.
CREATE TABLE pending_changes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    message_id INTEGER NOT NULL REFERENCES message_states (message_id),
    folder TEXT CHECK (folder IN ('inbox', 'archive', 'trash')),
    unread INTEGER CHECK (unread IN (0, 1)),
    CHECK ((folder IS NULL) <> (unread IS NULL))
) STRICT;
