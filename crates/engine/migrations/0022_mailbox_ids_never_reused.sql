-- no-transaction
--
-- A deleted folder's ID must never be given to a new mailbox: a push already with the
-- provider still names the deleted folder by its ID, and its deletion receipt is keyed by
-- it. Without AUTOINCREMENT SQLite reuses the highest deleted ID, so `mailboxes` is
-- rebuilt with it, following the table-rebuild procedure of migration 0008: foreign keys
-- are off around this migration's own transaction, which keeps the rebuild atomic.
-- Copying the rows with their IDs starts the sequence at the highest ID in use.
PRAGMA foreign_keys = OFF;
BEGIN;

CREATE TABLE mailboxes_never_reused (
    mailbox_id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    role TEXT UNIQUE
        CHECK (role IN ('inbox', 'sent', 'drafts', 'trash', 'spam', 'archive', 'all', 'starred')),
    provider_ref TEXT UNIQUE,
    kind TEXT,
    color TEXT
) STRICT;

INSERT INTO mailboxes_never_reused (mailbox_id, name, role, provider_ref, kind, color)
SELECT mailbox_id, name, role, provider_ref, kind, color FROM mailboxes;

DROP TABLE mailboxes;
ALTER TABLE mailboxes_never_reused RENAME TO mailboxes;

COMMIT;
PRAGMA foreign_keys = ON;
