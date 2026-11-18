-- Synthetic evaluation schema, not the production mail schema. Tables carry a
-- `probe_` prefix so they never collide with the engine's tables in the shared
-- SQLx scratch database.
CREATE TABLE probe_messages (
    id INTEGER PRIMARY KEY,
    thread_id INTEGER NOT NULL,
    sender TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    original BLOB NOT NULL,
    mailbox TEXT NOT NULL DEFAULT 'inbox'
) STRICT;
CREATE INDEX inbox_page ON probe_messages(mailbox, id DESC);
CREATE VIRTUAL TABLE message_search USING fts5(
    subject, body, sender, content='probe_messages', content_rowid='id'
);
CREATE TRIGGER message_insert AFTER INSERT ON probe_messages BEGIN
    INSERT INTO message_search(rowid, subject, body, sender)
        VALUES (new.id, new.subject, new.body, new.sender);
END;
CREATE TRIGGER message_delete AFTER DELETE ON probe_messages BEGIN
    INSERT INTO message_search(message_search, rowid, subject, body, sender)
        VALUES ('delete', old.id, old.subject, old.body, old.sender);
END;
CREATE TRIGGER message_update AFTER UPDATE ON probe_messages BEGIN
    INSERT INTO message_search(message_search, rowid, subject, body, sender)
        VALUES ('delete', old.id, old.subject, old.body, old.sender);
    INSERT INTO message_search(rowid, subject, body, sender)
        VALUES (new.id, new.subject, new.body, new.sender);
END;
CREATE TABLE probe_drafts (
    id INTEGER PRIMARY KEY,
    body TEXT NOT NULL
) STRICT;
