-- no-transaction
--
-- Adds the `starred` mailbox role. SQLite cannot change a CHECK constraint in
-- place, so `mailboxes` is rebuilt with the wider list (SQLite's documented
-- table-rebuild procedure). Other tables reference `mailboxes`, and a rebuild is
-- impossible while foreign keys are enforced, so this migration runs outside
-- SQLx's transaction, turns enforcement off around its own transaction, and turns
-- it back on. The transaction keeps the rebuild atomic; repeating it after an
-- interruption copies the same rows again.
PRAGMA foreign_keys = OFF;
BEGIN;

CREATE TABLE mailboxes_widened (
    mailbox_id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT UNIQUE
        CHECK (role IN ('inbox', 'sent', 'drafts', 'trash', 'spam', 'archive', 'all', 'starred')),
    provider_ref TEXT UNIQUE
) STRICT;

INSERT INTO mailboxes_widened (mailbox_id, name, role, provider_ref)
SELECT mailbox_id, name, role, provider_ref FROM mailboxes;

DROP TABLE mailboxes;
ALTER TABLE mailboxes_widened RENAME TO mailboxes;

COMMIT;
PRAGMA foreign_keys = ON;
