-- Local full-text search over sender, subject and body.
--
-- An external-content index: the text lives once, in `messages`, and the index
-- holds only the search structure. It is disposable; `rebuild` recreates it from
-- `messages` (see Engine::rebuild_search_index).
CREATE VIRTUAL TABLE mail_search USING fts5(
    sender, subject, body,
    content = 'messages', content_rowid = 'message_id',
    -- Words are letters and digits, with accents ignored, so "cafe" finds "café".
    -- An address or identifier such as ana@example.test or account_id is several
    -- words, found as the phrase they form.
    tokenize = 'unicode61 remove_diacritics 2'
);

-- Index the mail that already exists.
INSERT INTO mail_search (mail_search) VALUES ('rebuild');

CREATE TRIGGER mail_search_insert AFTER INSERT ON messages BEGIN
    INSERT INTO mail_search (rowid, sender, subject, body)
    VALUES (new.message_id, new.sender, new.subject, new.body);
END;

CREATE TRIGGER mail_search_delete AFTER DELETE ON messages BEGIN
    INSERT INTO mail_search (mail_search, rowid, sender, subject, body)
    VALUES ('delete', old.message_id, old.sender, old.subject, old.body);
END;

-- Only when searchable text changes. Read, unread and mailbox changes are by far
-- the most common updates and must not cost index maintenance.
CREATE TRIGGER mail_search_update AFTER UPDATE OF sender, subject, body ON messages BEGIN
    INSERT INTO mail_search (mail_search, rowid, sender, subject, body)
    VALUES ('delete', old.message_id, old.sender, old.subject, old.body);
    INSERT INTO mail_search (rowid, sender, subject, body)
    VALUES (new.message_id, new.sender, new.subject, new.body);
END;
