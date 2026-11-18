-- The provider-neutral mail model (docs/email-engine-design.md, "Domain model"):
-- a message belongs to a set of mailboxes, some of which carry a fixed role; it
-- belongs to one thread; it may have server locations; and pending changes are
-- recorded as deltas that merge with remote changes.

-- The single-folder tables move aside so the new ones take their names; they are
-- dropped once their rows are carried over.
ALTER TABLE pending_changes RENAME TO legacy_pending_changes;
ALTER TABLE messages RENAME TO legacy_messages;
DROP INDEX messages_by_folder;

-- Provider references are opaque strings owned by the provider adapter. They
-- never leave the engine's storage and the adapter.
CREATE TABLE mailboxes (
    mailbox_id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT UNIQUE
        CHECK (role IN ('inbox', 'sent', 'drafts', 'trash', 'spam', 'archive', 'all')),
    provider_ref TEXT UNIQUE
) STRICT;

CREATE TABLE threads (
    thread_id INTEGER PRIMARY KEY,
    -- The provider's thread identity, when the provider has one.
    provider_ref TEXT UNIQUE
) STRICT;

CREATE TABLE messages (
    message_id INTEGER PRIMARY KEY,
    thread_id INTEGER NOT NULL REFERENCES threads (thread_id),
    -- When the message arrived, in milliseconds since the Unix epoch.
    received_at INTEGER NOT NULL,
    sender TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    unread INTEGER NOT NULL CHECK (unread IN (0, 1))
) STRICT;

-- Serves pages in newest-first order.
CREATE INDEX messages_by_arrival ON messages (received_at, message_id);
CREATE INDEX messages_by_thread ON messages (thread_id);

CREATE TABLE message_mailboxes (
    message_id INTEGER NOT NULL REFERENCES messages (message_id),
    mailbox_id INTEGER NOT NULL REFERENCES mailboxes (mailbox_id),
    PRIMARY KEY (message_id, mailbox_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX message_mailboxes_by_mailbox ON message_mailboxes (mailbox_id, message_id);

-- Where a message lives on the server: one row per copy. `scope` is the sync scope
-- (the account for Gmail, a folder for IMAP) and `reference` the copy within it.
CREATE TABLE message_locations (
    message_id INTEGER NOT NULL REFERENCES messages (message_id),
    scope TEXT NOT NULL,
    reference TEXT NOT NULL,
    PRIMARY KEY (scope, reference)
) STRICT;

CREATE INDEX message_locations_by_message ON message_locations (message_id);

-- One user action awaiting synchronization, made of one or more deltas.
CREATE TABLE pending_operations (
    operation_id INTEGER PRIMARY KEY AUTOINCREMENT,
    message_id INTEGER NOT NULL REFERENCES messages (message_id)
) STRICT;

-- Each delta sets one fact ("add mailbox 3", "set unread to 0"), never a toggle,
-- so replaying it after an interruption is safe.
CREATE TABLE pending_deltas (
    delta_id INTEGER PRIMARY KEY AUTOINCREMENT,
    operation_id INTEGER NOT NULL REFERENCES pending_operations (operation_id),
    kind TEXT NOT NULL CHECK (kind IN ('add_mailbox', 'remove_mailbox', 'set_unread')),
    mailbox_id INTEGER REFERENCES mailboxes (mailbox_id),
    unread INTEGER CHECK (unread IN (0, 1)),
    CHECK ((kind = 'set_unread') = (unread IS NOT NULL)),
    CHECK ((kind = 'set_unread') = (mailbox_id IS NULL))
) STRICT;

CREATE INDEX pending_deltas_by_operation ON pending_deltas (operation_id);

-- Carry over mail from the single-folder model. Role mailboxes are created only
-- when there is mail to place, so an empty account gets its mailboxes from its
-- provider instead.
INSERT INTO mailboxes (name, role)
SELECT name, role
FROM (
    SELECT 'Inbox' AS name, 'inbox' AS role, 1 AS position
    UNION ALL SELECT 'Archive', 'archive', 2
    UNION ALL SELECT 'Trash', 'trash', 3
)
WHERE EXISTS (SELECT 1 FROM legacy_messages)
ORDER BY position;

INSERT INTO threads (thread_id) SELECT message_id FROM legacy_messages;

-- The old model kept no arrival time; message ID order is the best available.
INSERT INTO messages (message_id, thread_id, received_at, sender, subject, body, unread)
SELECT message_id, message_id, message_id, sender, subject, body, unread FROM legacy_messages;

INSERT INTO message_mailboxes (message_id, mailbox_id)
SELECT legacy_messages.message_id, mailboxes.mailbox_id
FROM legacy_messages JOIN mailboxes ON mailboxes.role = legacy_messages.folder;

-- An old folder move becomes the deltas that place the message in that folder only.
INSERT INTO pending_operations (operation_id, message_id)
SELECT id, message_id FROM legacy_pending_changes;

INSERT INTO pending_deltas (operation_id, kind, mailbox_id)
SELECT legacy_pending_changes.id, 'remove_mailbox', mailboxes.mailbox_id
FROM legacy_pending_changes JOIN mailboxes ON mailboxes.role <> legacy_pending_changes.folder
WHERE legacy_pending_changes.folder IS NOT NULL
ORDER BY legacy_pending_changes.id, mailboxes.mailbox_id;

INSERT INTO pending_deltas (operation_id, kind, mailbox_id)
SELECT legacy_pending_changes.id, 'add_mailbox', mailboxes.mailbox_id
FROM legacy_pending_changes JOIN mailboxes ON mailboxes.role = legacy_pending_changes.folder
ORDER BY legacy_pending_changes.id;

INSERT INTO pending_deltas (operation_id, kind, unread)
SELECT id, 'set_unread', unread FROM legacy_pending_changes
WHERE unread IS NOT NULL
ORDER BY id;

-- Children first, so dropping never violates a foreign key.
DROP TABLE legacy_pending_changes;
DROP TABLE legacy_messages;
